# microdiag

microdiag is a Rust CLI that uses a bundled Qwen3-0.6B model to select diagnostic commands for Windows, WSL, and Linux. It runs on CPU. Inference runs inside the executable through Candle. The portable folder includes the model and tokenizer, so the destination machine needs no model installation, server, Python, API key, or network connection for inference.

Download the portable x64 package for [Windows and WSL](https://github.com/cdracars/microdiag/releases/download/v0.1.0/microdiag-windows-x64.zip) or [Linux](https://github.com/cdracars/microdiag/releases/download/v0.1.0/microdiag-linux-x64.zip). Each ZIP is about 658 MB and includes the model. Extract the whole folder before running the CLI. [SHA-256 checksums](https://github.com/cdracars/microdiag/releases/download/v0.1.0/SHA256SUMS.txt) are available for both downloads.

This is a prototype. The [validation notes](VALIDATION.md) cover memory use, test results, and known limitations. See the [third-party notices](THIRD_PARTY.md) for the model and runtime licenses.

To try the command runner without downloading the model, run this from the project directory with Rust and a working linker installed.

```sh
cargo run --locked --release -- collect --checks memory,processes,disk
```

Diagnostic reports can contain machine names, addresses, and process details. Review them before posting them in a public issue.

This version specializes the application for one model. It does not fine-tune the model's weights. The Qwen chat template, non-thinking mode, action decoder, quantization, context budget, and summary sampling are fixed in `src/model.rs` and `models/manifest.json`.

## Run the portable package

Open PowerShell in `dist/microdiag-windows-x64`:

```powershell
.\microdiag.exe diagnose "Why is this machine slow?"
.\microdiag.exe diagnose "Why is WSL running out of memory?" --target wsl:Ubuntu-22.04
.\microdiag.exe diagnose "Why does this hostname fail?" --host example.com
.\microdiag.exe collect --target windows --checks hyperv,memory,processes
.\microdiag.exe collect --target wsl --checks memory,processes,services --service ssh.service --json
.\microdiag.exe actions --json
.\microdiag.exe verify
```

The Linux package contains a static x86-64 musl executable. Copy the whole folder into Linux, then run:

```sh
chmod +x microdiag
./microdiag diagnose "Why is this machine slow?"
./microdiag collect --checks memory,processes,disk
```

For Linux inference under WSL, keep the portable folder on the Linux filesystem. Loading the model through a Windows-mounted drive adds filesystem overhead. The Windows executable can inspect WSL while keeping inference on Windows.

Model-free `collect` works even if the weights are missing. It can be called by a terminal, script, or another agent without a provider. A VM that cannot accept commands still requires a working transport into the guest. The local model cannot restore a disconnected bridge. This prototype supports local Linux and Windows-to-WSL commands. It does not yet use SSH or T3's VM bridge.

## Diagnostic behavior

The model chooses a check name as a JSON string, such as `"memory"`. A finite token trie restricts generation to complete names in the available catalog. Rust maps the chosen check to a fixed command. The model cannot generate executable shell text. Completed checks leave the available list, and the loop stops after three checks by default. Use `--steps 1` through `--steps 8` to change that limit.

Rust resolves an explicit `--host` target first, then lets the model choose broader checks. A second playbook collects processes after a successful memory check, if the command budget permits. Memory totals cannot identify the programs responsible for usage. The 0.6B model stopped too early on that follow-up during evaluation, so Rust enforces this dependency. Each selection records `decision_source` as `model`, `dns_probe`, or `memory_follow_up`. Model-selected actions include raw logits at the first token branch among legal names. These scores are not calibrated confidence values. The playbooks do not invent scores.

Automatic Hyper-V checks require an explicit VM, virtual machine, hypervisor, or Hyper-V reference in the problem description. This keeps guest-memory metrics out of ordinary host-memory requests. Explicit `collect --checks hyperv` remains available for Windows host diagnostics.

Checks cover system details, memory and swap, processes, disk space, networking, TCP listeners, DNS, services, WSL state, and Hyper-V guest metrics. DNS requires `--host`. Hyper-V checks require Windows, the Hyper-V PowerShell module, and permission to query it. Windows service checks without `--service` list stopped automatic services; some of those services are stopped by design. Linux service checks require systemd.

Each command has a 15-second timeout and a 16 KiB output limit per stream. Windows job objects and Linux process groups bound command lifetimes. WSL commands also run inside the Linux `timeout` utility. Commands inherit the current user's permissions and do not request elevation. WSL checks can start a stopped distribution.

The default report shows command evidence. `--assessment` adds an experimental model-written interpretation. A live prototype test produced unsupported claims, so assessments are disabled by default. The small model also collected extra memory evidence after a process-list request was already answered. Use `collect` for exact checks, or limit `diagnose` with `--steps`. Raw output, command arguments, failures, timeouts, and action scores remain available in JSON reports. Use `--report incident.report.json` to save a report without overwriting an existing file.

Exit codes are `0` for a completed run, `1` for setup or validation errors, and `2` when a diagnostic command fails, times out, or model processing fails after collection starts. A nonzero exit code does not establish that the machine is unhealthy. Progress goes to stderr; `--json` writes the report to stdout.

## Build

Install a Rust toolchain. This project was first built on Windows with the GNU Rust toolchain. The CPU inference path uses Rust dependencies and requires no separate C++ inference library.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal
.\scripts\fetch-build-tools.ps1
.\scripts\build.ps1
.\scripts\fetch-model.ps1
.\scripts\build.ps1 -Test
.\scripts\package.ps1 -SkipBuild
```

The model fetch script downloads about 651 MB of weights and tokenizer data. It verifies the files against the hashes compiled into the executable. Fetching happens on the build machine; the app never downloads models at startup. The build-tools script downloads a pinned LLVM-MinGW toolchain, verifies its hash, and extracts it into `.tools`. These tools supply the Windows linker and import-library generator. They are development dependencies and are not bundled with the app.

To cross-compile a static Linux package from Windows:

```powershell
.\scripts\build.ps1 -Platform linux
.\scripts\package.ps1 -Platform linux -SkipBuild
```

Linux checks use common command-line tools such as `sh`, `timeout`, `free`, `vmstat`, `ps`, `df`, `ip`, `ss`, `getent`, and `systemctl`. The executable is self-contained; these operating-system diagnostic tools remain prerequisites for their corresponding checks.

## Evaluate the fixed model

```powershell
.\microdiag.exe evaluate
```

This command loads the bundled model and checks the model and playbook together against eleven fixtures compiled from `eval/cases.json`. It runs no diagnostic commands and writes a JSON result with decision sources, action scores, and timings. Nine fixtures cover explicit requests for memory, processes, disk, DNS, services, listeners, WSL, and Hyper-V checks. Two fixtures cover a completed request and the enforced memory-to-process follow-up. Passing these fixtures does not establish general diagnostic accuracy or validate model-written assessments.
