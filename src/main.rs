mod actions;
mod model;
mod runner;

use actions::{Check, Inputs, Target};
use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand};
use runner::Observation;
use serde::Serialize;
use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Parser)]
#[command(version, about = "Offline diagnostics for Windows, WSL, and Linux")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Let the bundled Qwen3 model choose diagnostic commands.
    Diagnose {
        /// Describe the problem in plain language.
        problem: String,
        #[command(flatten)]
        common: Common,
        /// Folder containing the pinned GGUF model and tokenizer.
        #[arg(long)]
        model_dir: Option<PathBuf>,
        /// Maximum number of model-selected commands.
        #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u8).range(1..=8))]
        steps: u8,
        /// CPU worker threads for inference.
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u8).range(1..=32))]
        threads: u8,
        /// Also generate an experimental, unverified model assessment.
        #[arg(long)]
        assessment: bool,
    },
    /// Run named checks without loading a model or contacting a provider.
    Collect {
        #[command(flatten)]
        common: Common,
        /// Checks to run, separated by commas.
        #[arg(
            long,
            value_enum,
            value_delimiter = ',',
            default_value = "system,memory,processes,disk"
        )]
        checks: Vec<Check>,
    },
    /// List available diagnostic commands without executing them.
    Actions {
        #[command(flatten)]
        common: Common,
    },
    /// Check the bundled model and tokenizer against pinned SHA-256 hashes.
    Verify {
        #[arg(long)]
        model_dir: Option<PathBuf>,
    },
    /// Evaluate model action choices on built-in fixtures. No diagnostic commands run.
    Evaluate {
        #[arg(long)]
        model_dir: Option<PathBuf>,
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u8).range(1..=32))]
        threads: u8,
    },
}

#[derive(Args)]
struct Common {
    /// auto, windows, linux, wsl, or wsl:DISTRIBUTION.
    #[arg(long, default_value = "auto")]
    target: Target,
    /// Hostname or IP address for DNS checks.
    #[arg(long)]
    host: Option<String>,
    /// Service to inspect. Otherwise report failed or stopped automatic services.
    #[arg(long)]
    service: Option<String>,
    /// Maximum seconds per diagnostic command.
    #[arg(long, default_value_t = 15, value_parser = clap::value_parser!(u64).range(2..=120))]
    timeout: u64,
    /// Write the complete report as JSON to stdout.
    #[arg(long)]
    json: bool,
    /// Also save the JSON report to a new file. Existing files are preserved.
    #[arg(long)]
    report: Option<PathBuf>,
}

impl Common {
    fn inputs(&self) -> Result<Inputs> {
        self.target.validate()?;
        let inputs = Inputs {
            host: self.host.clone(),
            service: self.service.clone(),
        };
        inputs.validate()?;
        Ok(inputs)
    }
}

#[derive(Serialize)]
struct Report {
    schema_version: u8,
    profile: Option<&'static str>,
    started_unix_ms: u128,
    elapsed_ms: u128,
    target: Target,
    problem: Option<String>,
    stop_reason: String,
    observations: Vec<Observation>,
    selections: Vec<model::Selection>,
    assessment: Option<String>,
    warnings: Vec<String>,
}

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

fn execute(common: &Common, inputs: &Inputs, check: Check) -> Result<Observation> {
    let spec = actions::command(&common.target, check, inputs, common.timeout)?;
    eprintln!("Checking {check:?} on {:?}...", common.target);
    match runner::run(check, spec.clone(), Duration::from_secs(common.timeout)) {
        Ok(result) => Ok(result),
        Err(error) => Ok(Observation {
            check,
            command: spec,
            exit_code: None,
            timed_out: false,
            elapsed_ms: 0,
            stdout: String::new(),
            stderr: format!("{error:#}"),
            output_truncated: false,
        }),
    }
}

fn emit(common: &Common, report: &Report) -> Result<()> {
    let json = serde_json::to_string_pretty(report)?;
    if let Some(path) = &common.report {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .with_context(|| format!("cannot create report {}", path.display()))?;
        f.write_all(json.as_bytes())?;
    }
    if common.json {
        println!("{json}");
    } else {
        println!(
            "microdiag | {:?} | {} checks | {:.1}s",
            report.target,
            report.observations.len(),
            report.elapsed_ms as f64 / 1000.0
        );
        for o in &report.observations {
            println!(
                "\n{:?} [{}; {} ms]",
                o.check,
                if o.timed_out {
                    "timeout"
                } else if o.successful() {
                    "completed"
                } else {
                    "check failed"
                },
                o.elapsed_ms
            );
            if !o.stdout.is_empty() {
                println!("{}", clean(&o.stdout));
            }
            if !o.stderr.is_empty() {
                println!("stderr: {}", clean(&o.stderr));
            }
            if o.output_truncated {
                println!("[Output capped at 16 KiB per stream.]");
            }
        }
        if let Some(s) = &report.assessment {
            println!(
                "\nModel assessment, verify against the evidence:\n{}",
                clean(s)
            );
        }
        for w in &report.warnings {
            println!("\n{}", clean(w));
        }
        println!("\nStopped: {}", report.stop_reason);
    }
    Ok(())
}

fn new_report(common: &Common, problem: Option<String>) -> Report {
    Report {
        schema_version: 1,
        profile: problem.as_ref().map(|_| model::PROFILE),
        started_unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
        elapsed_ms: 0,
        target: common.target.clone(),
        problem,
        stop_reason: String::new(),
        observations: vec![],
        selections: vec![],
        assessment: None,
        warnings: vec![],
    }
}

fn run() -> Result<bool> {
    match Cli::parse().command {
        Commands::Evaluate { model_dir, threads } => {
            let workers = usize::from(threads).min(
                std::thread::available_parallelism()
                    .map(usize::from)
                    .unwrap_or(1),
            );
            rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build_global()?;
            let mut engine =
                model::Engine::load(&model_dir.unwrap_or_else(model::default_model_dir))?;
            let report = model::evaluate(&mut engine)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            return Ok(report["passed"] != report["total"]);
        }
        Commands::Verify { model_dir } => {
            let dir = model_dir.unwrap_or_else(model::default_model_dir);
            model::verify(&dir)?;
            println!("Verified {} in {}", model::PROFILE, dir.display());
        }
        Commands::Actions { common } => {
            let inputs = common.inputs()?;
            ensure!(
                common.report.is_none(),
                "actions writes its catalog to stdout; use --json to capture it"
            );
            let specs = actions::available(&common.target, &inputs).into_iter().map(|c|
                Ok(serde_json::json!({"check": c, "description": c.description(), "command": actions::command(&common.target, c, &inputs, common.timeout)?}))
            ).collect::<Result<Vec<_>>>()?;
            if common.json {
                println!("{}", serde_json::to_string_pretty(&specs)?);
            } else {
                for row in specs {
                    println!(
                        "{}: {}",
                        row["check"].as_str().unwrap(),
                        row["description"].as_str().unwrap()
                    );
                }
            }
        }
        Commands::Collect { common, checks } => {
            let inputs = common.inputs()?;
            for check in &checks {
                actions::command(&common.target, *check, &inputs, common.timeout)?;
            }
            let start = Instant::now();
            let mut report = new_report(&common, None);
            for check in checks {
                if !report.observations.iter().any(|o| o.check == check) {
                    report.observations.push(execute(&common, &inputs, check)?);
                }
            }
            report.elapsed_ms = start.elapsed().as_millis();
            report.stop_reason = "requested checks completed".into();
            let failed = report.observations.iter().any(|o| !o.successful());
            emit(&common, &report)?;
            return Ok(failed);
        }
        Commands::Diagnose {
            problem,
            common,
            model_dir,
            steps,
            threads,
            assessment,
        } => {
            ensure!(
                !problem.trim().is_empty() && problem.chars().count() <= 1500,
                "problem must contain 1 to 1500 characters"
            );
            let inputs = common.inputs()?;
            let workers = usize::from(threads).min(
                std::thread::available_parallelism()
                    .map(usize::from)
                    .unwrap_or(1),
            );
            rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build_global()?;
            let dir = model_dir.unwrap_or_else(model::default_model_dir);
            let start = Instant::now();
            eprintln!(
                "Loading {} on CPU with {} threads...",
                model::PROFILE,
                workers
            );
            let mut engine = model::Engine::load(&dir)?;
            eprintln!("Model loaded in {:.1}s.", start.elapsed().as_secs_f32());
            let mut report = new_report(&common, Some(problem.clone()));
            report.stop_reason = "command budget reached".into();
            for _ in 0..steps {
                let candidates = actions::available(&common.target, &inputs)
                    .into_iter()
                    .filter(|c| !report.observations.iter().any(|o| o.check == *c))
                    .collect::<Vec<_>>();
                if candidates.is_empty() {
                    report.stop_reason = "all available checks completed".into();
                    break;
                }
                eprintln!("Selecting next check...");
                let selection = match engine.select(
                    &problem,
                    &common.target,
                    &report.observations,
                    &candidates,
                    !report.observations.is_empty(),
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        report
                            .warnings
                            .push(format!("Model selection failed: {e:#}"));
                        report.stop_reason = "model error".into();
                        break;
                    }
                };
                let check = selection.check;
                report.selections.push(selection);
                if let Some(check) = check {
                    report.observations.push(execute(&common, &inputs, check)?);
                } else {
                    report.stop_reason = "model selected finish".into();
                    break;
                }
            }
            if assessment && !report.observations.is_empty() {
                eprintln!("Assessing collected evidence...");
                match engine.summarize(&problem, &common.target, &report.observations) {
                    Ok(s) => report.assessment = Some(s),
                    Err(e) => report
                        .warnings
                        .push(format!("Model assessment failed: {e:#}")),
                }
            }
            report.elapsed_ms = start.elapsed().as_millis();
            let failed =
                report.observations.iter().any(|o| !o.successful()) || !report.warnings.is_empty();
            emit(&common, &report)?;
            return Ok(failed);
        }
    }
    Ok(false)
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(false) => std::process::ExitCode::SUCCESS,
        Ok(true) => std::process::ExitCode::from(2),
        Err(e) => {
            eprintln!("microdiag: {}", clean(&format!("{e:#}")));
            std::process::ExitCode::FAILURE
        }
    }
}
