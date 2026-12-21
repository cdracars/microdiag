use anyhow::{Result, bail, ensure};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    System,
    Memory,
    Processes,
    Disk,
    Network,
    Listeners,
    Dns,
    Services,
    Wsl,
    Hyperv,
}

impl Check {
    pub const ALL: [Self; 10] = [
        Self::System,
        Self::Memory,
        Self::Processes,
        Self::Disk,
        Self::Network,
        Self::Listeners,
        Self::Dns,
        Self::Services,
        Self::Wsl,
        Self::Hyperv,
    ];

    pub fn description(self) -> &'static str {
        match self {
            Self::System => "OS, uptime, and CPU overview",
            Self::Memory => "available memory, swap, and memory pressure",
            Self::Processes => "processes using the most memory and CPU",
            Self::Disk => "disk capacity and free space",
            Self::Network => "network addresses, routes, and DNS configuration",
            Self::Listeners => "TCP listeners and owning processes",
            Self::Dns => "resolve the supplied hostname",
            Self::Services => "failed services or the supplied service status",
            Self::Wsl => "installed WSL distributions and their state",
            Self::Hyperv => "Hyper-V guest state, assigned memory, and demand",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Target {
    Windows,
    Linux,
    Wsl(Option<String>),
}

impl std::str::FromStr for Target {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "auto" => Ok(if cfg!(windows) {
                Self::Windows
            } else {
                Self::Linux
            }),
            "windows" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            "wsl" => Ok(Self::Wsl(None)),
            _ if s.starts_with("wsl:") => {
                let name = &s[4..];
                if !name.is_empty()
                    && name.len() <= 128
                    && !name.starts_with('-')
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_. ".contains(c))
                {
                    Ok(Self::Wsl(Some(name.into())))
                } else {
                    Err("invalid WSL distribution name".into())
                }
            }
            _ => Err("use auto, windows, linux, wsl, or wsl:DISTRIBUTION".into()),
        }
    }
}

impl Target {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Windows | Self::Wsl(_) => {
                ensure!(cfg!(windows), "this target requires the Windows executable")
            }
            Self::Linux => ensure!(
                cfg!(target_os = "linux"),
                "use --target wsl for Linux checks from Windows"
            ),
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Inputs {
    pub host: Option<String>,
    pub service: Option<String>,
}

impl Inputs {
    pub fn validate(&self) -> Result<()> {
        if let Some(host) = &self.host {
            let ip = host.parse::<std::net::IpAddr>().is_ok();
            let dns = !host.is_empty()
                && host.len() <= 253
                && host.trim_end_matches('.').split('.').all(|s| {
                    !s.is_empty()
                        && s.len() <= 63
                        && !s.starts_with('-')
                        && !s.ends_with('-')
                        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                });
            ensure!(ip || dns, "host must be a DNS name or IP address");
        }
        if let Some(s) = &self.service {
            ensure!(
                !s.is_empty()
                    && s.len() <= 128
                    && !s.starts_with('-')
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.@".contains(&b)),
                "service must contain only letters, digits, -, _, ., or @"
            );
        }
        Ok(())
    }
}

pub fn available(target: &Target, inputs: &Inputs) -> Vec<Check> {
    Check::ALL
        .into_iter()
        .filter(|c| match c {
            Check::Dns => inputs.host.is_some(),
            Check::Wsl | Check::Hyperv => matches!(target, Target::Windows),
            _ => true,
        })
        .collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
}

pub fn command(
    target: &Target,
    check: Check,
    inputs: &Inputs,
    timeout_secs: u64,
) -> Result<CommandSpec> {
    inputs.validate()?;
    ensure!(
        available(target, inputs).contains(&check),
        "check {check:?} is unavailable for this target or needs --host"
    );
    let args = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if matches!(target, Target::Windows) {
        if check == Check::Wsl {
            return Ok(CommandSpec {
                program: "wsl.exe".into(),
                args: args(&["--list", "--verbose"]),
            });
        }
        let script = match check {
            Check::System => "Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,LastBootUpTime; Get-CimInstance Win32_Processor | Select-Object Name,NumberOfLogicalProcessors,LoadPercentage".into(),
            Check::Memory => "Get-CimInstance Win32_OperatingSystem | Select-Object TotalVisibleMemorySize,FreePhysicalMemory,TotalVirtualMemorySize,FreeVirtualMemory; Get-CimInstance Win32_PageFileUsage | Select-Object Name,AllocatedBaseSize,CurrentUsage,PeakUsage".into(),
            Check::Processes => "'Top working set in bytes. CPU is cumulative seconds, not current utilization.'; Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 12 Id,ProcessName,WorkingSet64,CPU | Format-Table -AutoSize".into(),
            Check::Disk => "Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' | Select-Object DeviceID,Size,FreeSpace".into(),
            Check::Network => "Get-NetIPConfiguration | Select-Object InterfaceAlias,IPv4Address,IPv4DefaultGateway,DNSServer | Format-List; Get-NetRoute -AddressFamily IPv4 | Sort-Object RouteMetric | Select-Object -First 12 DestinationPrefix,NextHop,InterfaceAlias,RouteMetric | Format-Table -AutoSize".into(),
            Check::Listeners => "Get-NetTCPConnection -State Listen | Sort-Object LocalPort | Select-Object -First 30 LocalAddress,LocalPort,OwningProcess | Format-Table -AutoSize".into(),
            Check::Dns => format!("Resolve-DnsName -Name '{}' -DnsOnly | Select-Object Name,Type,IPAddress,NameHost | Format-Table -AutoSize", inputs.host.as_deref().unwrap()),
            Check::Services => match &inputs.service {
                Some(s) => format!("Get-Service -Name '{s}' | Select-Object Name,Status,StartType | Format-Table -AutoSize"),
                None => "Get-CimInstance Win32_Service -Filter \"StartMode='Auto' AND State<>'Running'\" | Select-Object -First 20 Name,State,StartMode,ExitCode | Format-Table -AutoSize".into(),
            },
            Check::Hyperv => "Get-VM | Select-Object Name,State,CPUUsage,MemoryAssigned,MemoryDemand,MemoryStatus,Uptime,Status | Format-List".into(),
            Check::Wsl => unreachable!(),
        };
        let wrapped = format!(
            "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); {script}"
        );
        Ok(CommandSpec {
            program: "powershell.exe".into(),
            args: vec![
                "-NoLogo".into(),
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-Command".into(),
                wrapped,
            ],
        })
    } else {
        let script = match check {
            Check::System => "uname -a && uptime".into(),
            Check::Memory => "free -m && vmstat 1 2 && { test ! -r /proc/pressure/memory || cat /proc/pressure/memory; }".into(),
            Check::Processes => "ps -eo pid,comm,pcpu,pmem,rss --sort=-rss | head -n 16".into(),
            Check::Disk => "df -h -x tmpfs -x devtmpfs".into(),
            Check::Network => "ip -brief address && ip route && cat /etc/resolv.conf".into(),
            Check::Listeners => "ss -ltnp".into(),
            Check::Dns => format!("getent ahosts '{}'", inputs.host.as_deref().unwrap()),
            Check::Services => match &inputs.service {
                Some(s) => format!("systemctl status --no-pager --lines=12 -- '{s}'"),
                None => "systemctl --failed --no-pager --plain".into(),
            },
            Check::Wsl | Check::Hyperv => bail!("Windows host check requested on Linux"),
        };
        // The inner timeout also kills Linux children if wsl.exe stops responding.
        let mut cmd_args = args(&[
            "timeout",
            "--signal=KILL",
            &format!("{}s", timeout_secs.saturating_sub(1).max(1)),
            "env",
            "LC_ALL=C",
            "sh",
            "-c",
            &script,
        ]);
        match target {
            Target::Wsl(distro) => {
                let mut prefix = vec![];
                if let Some(d) = distro {
                    prefix.extend(["--distribution".into(), d.clone()]);
                }
                prefix.push("--exec".into());
                prefix.append(&mut cmd_args);
                Ok(CommandSpec {
                    program: "wsl.exe".into(),
                    args: prefix,
                })
            }
            _ => Ok(CommandSpec {
                program: cmd_args.remove(0),
                args: cmd_args,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_shell_input() {
        for s in ["a'; touch /tmp/b; '", "$(whoami)", "-x", "a\nb", "a..b"] {
            assert!(
                Inputs {
                    host: Some(s.into()),
                    service: None
                }
                .validate()
                .is_err()
            );
        }
        assert!(
            Inputs {
                host: None,
                service: Some("sshd;reboot".into())
            }
            .validate()
            .is_err()
        );
    }
    #[test]
    fn target_catalog_and_arguments_are_separate() {
        let t: Target = "wsl:Ubuntu-22.04".parse().unwrap();
        let c = command(&t, Check::Memory, &Inputs::default(), 12).unwrap();
        assert_eq!(&c.args[..3], &["--distribution", "Ubuntu-22.04", "--exec"]);
        assert!(!available(&t, &Inputs::default()).contains(&Check::Hyperv));
        assert!(command(&t, Check::Dns, &Inputs::default(), 12).is_err());
        for s in ["localhost", "example.org.", "127.0.0.1", "::1"] {
            assert!(
                Inputs {
                    host: Some(s.into()),
                    service: None
                }
                .validate()
                .is_ok()
            );
        }
    }
}
