use crate::config::{
    expand_path, expand_program, AppConfig, CommandSpec, LogSource, ProcessProbe, StopMethod,
};
use anyhow::{bail, Context, Result};
use reqwest::{blocking::Client, redirect::Policy};
use serde::Serialize;
use std::{
    fs,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Pid, Signal, System};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CombinedState {
    RunningHealthy,
    RunningUnhealthy,
    EndpointOnly,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServiceStatus {
    pub state: CombinedState,
    pub process_running: bool,
    pub http_healthy: bool,
    pub pid: Option<u32>,
    pub http_status: Option<u16>,
    pub process_error: Option<String>,
    pub http_error: Option<String>,
    pub checked_at_unix_ms: u128,
}

#[derive(Debug, Clone)]
struct ProcessObservation {
    running: bool,
    pid: Option<u32>,
}

impl ServiceStatus {
    pub fn menu_label(&self) -> String {
        match self.state {
            CombinedState::RunningHealthy => match self.pid {
                Some(pid) => format!("Running · HTTP OK · PID {pid}"),
                None => "Running · HTTP OK".into(),
            },
            CombinedState::RunningUnhealthy => match self.pid {
                Some(pid) => format!("Running · HTTP unavailable · PID {pid}"),
                None => "Running · HTTP unavailable".into(),
            },
            CombinedState::EndpointOnly => match self.http_status {
                Some(code) => format!("HTTP reachable ({code}) · process not found"),
                None => "HTTP reachable · process not found".into(),
            },
            CombinedState::Stopped => "Stopped · HTTP unavailable".into(),
        }
    }
}

pub fn probe_status(config: &AppConfig) -> ServiceStatus {
    let (process, process_error) = match probe_process(&config.process) {
        Ok(observation) => (observation, None),
        Err(error) => (
            ProcessObservation {
                running: false,
                pid: None,
            },
            Some(format!("{error:#}")),
        ),
    };
    let (http_healthy, http_status, http_error) = match probe_http(config.health_endpoint()) {
        Ok(code) => ((200..400).contains(&code), Some(code), None),
        Err(error) => (false, None, Some(format!("{error:#}"))),
    };
    let state = classify(process.running, http_healthy);
    let checked_at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();

    ServiceStatus {
        state,
        process_running: process.running,
        http_healthy,
        pid: process.pid,
        http_status,
        process_error,
        http_error,
        checked_at_unix_ms,
    }
}

fn classify(process_running: bool, http_healthy: bool) -> CombinedState {
    match (process_running, http_healthy) {
        (true, true) => CombinedState::RunningHealthy,
        (true, false) => CombinedState::RunningUnhealthy,
        (false, true) => CombinedState::EndpointOnly,
        (false, false) => CombinedState::Stopped,
    }
}

fn probe_http(endpoint: &str) -> Result<u16> {
    let client = Client::builder()
        .timeout(Duration::from_millis(1500))
        .redirect(Policy::limited(3))
        .build()
        .context("failed to create HTTP probe client")?;
    let response = client
        .get(endpoint)
        .send()
        .with_context(|| format!("HTTP probe failed for {endpoint}"))?;
    Ok(response.status().as_u16())
}

fn probe_process(probe: &ProcessProbe) -> Result<ProcessObservation> {
    match probe {
        ProcessProbe::SystemdUserUnit { unit } => probe_systemd_user_unit(unit),
        ProcessProbe::PidFile { path } => {
            let path = expand_path(path);
            let pid = fs::read_to_string(&path)
                .with_context(|| format!("failed to read PID file {}", path.display()))?
                .trim()
                .parse::<u32>()
                .with_context(|| format!("invalid PID in {}", path.display()))?;
            Ok(ProcessObservation {
                running: process_exists(pid),
                pid: process_exists(pid).then_some(pid),
            })
        }
        ProcessProbe::CommandContains { pattern } => {
            let needle = pattern.to_lowercase();
            let this_pid = std::process::id();
            let system = System::new_all();
            let mut matches: Vec<u32> = system
                .processes()
                .iter()
                .filter_map(|(pid, process)| {
                    let pid = pid.as_u32();
                    if pid == this_pid {
                        return None;
                    }
                    let command = process
                        .cmd()
                        .iter()
                        .map(|part| part.to_string_lossy())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let haystack =
                        format!("{} {command}", process.name().to_string_lossy()).to_lowercase();
                    haystack.contains(&needle).then_some(pid)
                })
                .collect();
            matches.sort_unstable();
            Ok(ProcessObservation {
                running: !matches.is_empty(),
                pid: matches.first().copied(),
            })
        }
    }
}

fn probe_systemd_user_unit(unit: &str) -> Result<ProcessObservation> {
    let output = Command::new("systemctl")
        .args([
            "--user",
            "show",
            unit,
            "--property=LoadState",
            "--property=ActiveState",
            "--property=MainPID",
            "--no-pager",
        ])
        .env("LC_ALL", "C")
        .output()
        .context("failed to run systemctl --user show")?;
    if !output.status.success() {
        bail!(
            "systemctl could not inspect {unit}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_systemd_show(&text)
}

fn parse_systemd_show(text: &str) -> Result<ProcessObservation> {
    let mut load_state = None;
    let mut active_state = None;
    let mut pid = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("LoadState=") {
            load_state = Some(value.trim());
        } else if let Some(value) = line.strip_prefix("ActiveState=") {
            active_state = Some(value.trim());
        } else if let Some(value) = line.strip_prefix("MainPID=") {
            pid = value.trim().parse::<u32>().ok().filter(|pid| *pid > 0);
        }
    }
    if load_state == Some("not-found") {
        return Ok(ProcessObservation {
            running: false,
            pid: None,
        });
    }
    let running = matches!(active_state, Some("active" | "activating" | "reloading"));
    Ok(ProcessObservation {
        running,
        pid: running.then_some(pid).flatten(),
    })
}

fn process_exists(pid: u32) -> bool {
    System::new_all().process(Pid::from_u32(pid)).is_some()
}

pub fn open_or_start(config: &AppConfig) -> Result<String> {
    let initial = probe_status(config);
    if initial.http_healthy {
        open::that(&config.url).with_context(|| format!("failed to open {}", config.url))?;
        return Ok("Opened the service URL".into());
    }

    let command = config
        .start
        .as_ref()
        .context("no start command is configured")?;
    spawn_detached(command)?;

    let deadline = Instant::now() + Duration::from_secs(config.start_wait_seconds);
    while Instant::now() < deadline {
        if probe_status(config).http_healthy {
            if !config.start_opens_url {
                open::that(&config.url).with_context(|| {
                    format!("service started but opening {} failed", config.url)
                })?;
            }
            return Ok("Service started and HTTP became healthy".into());
        }
        thread::sleep(Duration::from_millis(500));
    }
    bail!(
        "start command ran, but {} did not become healthy within {} seconds",
        config.health_endpoint(),
        config.start_wait_seconds
    )
}

pub fn stop_service(config: &AppConfig) -> Result<String> {
    match &config.stop {
        StopMethod::SystemdUserUnit { unit } => {
            run_checked(
                &CommandSpec {
                    program: "systemctl".into(),
                    args: vec!["--user".into(), "stop".into(), unit.clone()],
                    working_directory: None,
                },
                "stop service",
            )?;
        }
        StopMethod::Process { timeout_seconds } => {
            let observation = probe_process(&config.process)?;
            let Some(pid) = observation.pid else {
                if !observation.running {
                    return Ok("Service was already stopped".into());
                }
                bail!("process probe reports running but did not provide a PID");
            };
            terminate_process(pid, Duration::from_secs(*timeout_seconds))?;
        }
        StopMethod::Command {
            program,
            args,
            working_directory,
        } => run_checked(
            &CommandSpec {
                program: program.clone(),
                args: args.clone(),
                working_directory: working_directory.clone(),
            },
            "stop service",
        )?,
        StopMethod::None => bail!("stopping is disabled by the configuration"),
    }
    Ok("Service stopped".into())
}

pub fn restart_service(config: &AppConfig) -> Result<String> {
    stop_service(config)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let status = probe_status(config);
        if !status.process_running && !status.http_healthy {
            break;
        }
        thread::sleep(Duration::from_millis(250));
    }
    open_or_start(config)?;
    Ok("Service restarted and HTTP became healthy".into())
}

fn terminate_process(pid: u32, timeout: Duration) -> Result<()> {
    let system = System::new_all();
    let process = system
        .process(Pid::from_u32(pid))
        .with_context(|| format!("process {pid} no longer exists"))?;
    let signaled = process
        .kill_with(Signal::Term)
        .unwrap_or_else(|| process.kill());
    if !signaled {
        bail!("operating system refused to terminate process {pid}");
    }
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !process_exists(pid) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(200));
    }
    let system = System::new_all();
    if let Some(process) = system.process(Pid::from_u32(pid)) {
        if !process.kill() {
            bail!("process {pid} did not exit and could not be force-killed");
        }
    }
    Ok(())
}

fn spawn_detached(command: &CommandSpec) -> Result<()> {
    let mut child = build_command(command);
    child
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        child.creation_flags(CREATE_NO_WINDOW);
    }
    let mut spawned = child
        .spawn()
        .with_context(|| format!("failed to start {}", command.program))?;
    // Dropping `Child` without waiting can leave a zombie when a short-lived
    // launcher exits. A dedicated waiter also handles long-running direct DSH
    // children without blocking the tray event loop.
    thread::spawn(move || {
        let _ = spawned.wait();
    });
    Ok(())
}

fn run_checked(command: &CommandSpec, purpose: &str) -> Result<()> {
    let output = build_command(command)
        .output()
        .with_context(|| format!("failed to {purpose} with {}", command.program))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        bail!(
            "command for {purpose} exited with {}: {}{}",
            output.status,
            stdout.trim(),
            stderr.trim()
        );
    }
    Ok(())
}

fn build_command(spec: &CommandSpec) -> Command {
    let mut command = Command::new(expand_program(&spec.program));
    command.args(&spec.args);
    if let Some(directory) = &spec.working_directory {
        command.current_dir(expand_path(directory));
    }
    command
}

pub fn collect_logs(config: &AppConfig) -> Result<String> {
    let bytes = match &config.logs {
        LogSource::SystemdUserUnit { unit, lines } => {
            let output = Command::new("journalctl")
                .args([
                    "--user",
                    "--unit",
                    unit,
                    "--lines",
                    &lines.to_string(),
                    "--no-pager",
                ])
                .env("LC_ALL", "C")
                .output()
                .context("failed to run journalctl")?;
            if !output.status.success() {
                bail!(
                    "journalctl failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            output.stdout
        }
        LogSource::File { path, max_bytes } => read_tail(&expand_path(path), *max_bytes)?,
        LogSource::Command {
            program,
            args,
            working_directory,
            max_bytes,
        } => {
            let output = build_command(&CommandSpec {
                program: program.clone(),
                args: args.clone(),
                working_directory: working_directory.clone(),
            })
            .output()
            .with_context(|| format!("failed to collect logs with {program}"))?;
            let mut combined = output.stdout;
            combined.extend_from_slice(&output.stderr);
            tail_bytes(combined, *max_bytes)
        }
        LogSource::None => bail!("no log source is configured"),
    };
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_tail(path: &Path, max_bytes: usize) -> Result<Vec<u8>> {
    let mut file = fs::File::open(path)
        .with_context(|| format!("failed to open log file {}", path.display()))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(tail_bytes(bytes, max_bytes))
}

fn tail_bytes(bytes: Vec<u8>, max_bytes: usize) -> Vec<u8> {
    if bytes.len() <= max_bytes {
        bytes
    } else {
        bytes[bytes.len() - max_bytes..].to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LogSource;
    use std::{io::Write, net::TcpListener};
    use tempfile::tempdir;

    #[test]
    fn state_classification_covers_split_brain_cases() {
        assert_eq!(classify(true, true), CombinedState::RunningHealthy);
        assert_eq!(classify(true, false), CombinedState::RunningUnhealthy);
        assert_eq!(classify(false, true), CombinedState::EndpointOnly);
        assert_eq!(classify(false, false), CombinedState::Stopped);
    }

    #[test]
    fn parses_systemd_state_and_pid() {
        let observation =
            parse_systemd_show("LoadState=loaded\nActiveState=active\nMainPID=4242\n").unwrap();
        assert!(observation.running);
        assert_eq!(observation.pid, Some(4242));

        let stopped =
            parse_systemd_show("LoadState=not-found\nActiveState=inactive\nMainPID=0\n").unwrap();
        assert!(!stopped.running);
        assert_eq!(stopped.pid, None);
    }

    #[test]
    fn reads_only_the_configured_log_tail() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("service.log");
        fs::write(&path, b"0123456789").unwrap();
        let mut config = test_config("http://127.0.0.1:9");
        config.logs = LogSource::File { path, max_bytes: 4 };
        assert_eq!(collect_logs(&config).unwrap(), "6789");
    }

    #[test]
    fn combines_a_real_pid_and_real_http_probe() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0_u8; 1024];
            let _ = stream.read(&mut buffer);
            stream
                .write_all(
                    b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        });

        let dir = tempdir().unwrap();
        let pid_file = dir.path().join("service.pid");
        fs::write(&pid_file, std::process::id().to_string()).unwrap();
        let mut config = test_config(&format!("http://{address}"));
        config.process = ProcessProbe::PidFile { path: pid_file };
        let status = probe_status(&config);
        server.join().unwrap();

        assert_eq!(status.state, CombinedState::RunningHealthy);
        assert_eq!(status.pid, Some(std::process::id()));
        assert_eq!(status.http_status, Some(204));
    }

    #[cfg(unix)]
    #[test]
    fn process_stop_targets_the_pid_returned_by_the_probe() {
        let marker = format!("27.{}", std::process::id());
        let mut child = Command::new("sleep").arg(&marker).spawn().unwrap();
        let child_pid = child.id();
        let reaper = thread::spawn(move || child.wait().unwrap());

        let mut config = test_config("http://127.0.0.1:9");
        config.process = ProcessProbe::CommandContains {
            pattern: format!("sleep {marker}"),
        };
        config.stop = StopMethod::Process { timeout_seconds: 2 };

        let before = probe_status(&config);
        assert!(before.process_running);
        assert_eq!(before.pid, Some(child_pid));
        stop_service(&config).unwrap();
        let exit = reaper.join().unwrap();
        assert!(!exit.success());
        assert!(!process_exists(child_pid));
    }

    fn test_config(url: &str) -> AppConfig {
        AppConfig {
            schema_version: 1,
            display_name: "Test".into(),
            url: url.into(),
            health_url: None,
            poll_interval_seconds: 5,
            start_wait_seconds: 2,
            start_opens_url: false,
            project_directory: None,
            start: None,
            process: ProcessProbe::CommandContains {
                pattern: "definitely-not-a-process".into(),
            },
            stop: StopMethod::None,
            logs: LogSource::None,
        }
    }
}
