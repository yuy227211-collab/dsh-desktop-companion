use anyhow::{bail, Context, Result};
use directories::{BaseDirs, ProjectDirs};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};
use url::Url;

const APP_QUALIFIER: &str = "io";
const APP_ORGANIZATION: &str = "github";
const APP_NAME: &str = "dsh-desktop-companion";

fn default_schema_version() -> u32 {
    1
}

fn default_display_name() -> String {
    "DeepSeek Harness".into()
}

fn default_url() -> String {
    "http://127.0.0.1:3080".into()
}

fn default_poll_interval() -> u64 {
    5
}

fn default_start_wait() -> u64 {
    30
}

fn default_log_lines() -> usize {
    200
}

fn default_max_log_bytes() -> usize {
    512 * 1024
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_display_name")]
    pub display_name: String,
    #[serde(default = "default_url")]
    pub url: String,
    #[serde(default)]
    pub health_url: Option<String>,
    #[serde(default = "default_poll_interval")]
    pub poll_interval_seconds: u64,
    #[serde(default = "default_start_wait")]
    pub start_wait_seconds: u64,
    #[serde(default)]
    pub start_opens_url: bool,
    #[serde(default)]
    pub project_directory: Option<PathBuf>,
    #[serde(default)]
    pub start: Option<CommandSpec>,
    pub process: ProcessProbe,
    pub stop: StopMethod,
    pub logs: LogSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSpec {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub working_directory: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ProcessProbe {
    SystemdUserUnit { unit: String },
    PidFile { path: PathBuf },
    CommandContains { pattern: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum StopMethod {
    SystemdUserUnit {
        unit: String,
    },
    Process {
        #[serde(default = "default_stop_timeout")]
        timeout_seconds: u64,
    },
    Command {
        program: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        working_directory: Option<PathBuf>,
    },
    None,
}

fn default_stop_timeout() -> u64 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum LogSource {
    SystemdUserUnit {
        unit: String,
        #[serde(default = "default_log_lines")]
        lines: usize,
    },
    File {
        path: PathBuf,
        #[serde(default = "default_max_log_bytes")]
        max_bytes: usize,
    },
    Command {
        program: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        working_directory: Option<PathBuf>,
        #[serde(default = "default_max_log_bytes")]
        max_bytes: usize,
    },
    None,
}

impl AppConfig {
    pub fn platform_default() -> Self {
        #[cfg(target_os = "linux")]
        {
            let home = BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf());
            let launcher = home
                .as_ref()
                .map(|h| h.join(".local/bin/launch-deepseek-harness"));
            let known_project = home.as_ref().and_then(|h| {
                [
                    h.join("Documents/ChatGPT/Deepseek harness"),
                    h.join("文档/ChatGPT/Deepseek harness"),
                ]
                .into_iter()
                .find(|path| path.is_dir())
            });
            let use_launcher = launcher.as_ref().is_some_and(|path| path.is_file());
            let start = if use_launcher {
                CommandSpec {
                    program: launcher.unwrap().to_string_lossy().into_owned(),
                    args: vec![],
                    working_directory: None,
                }
            } else {
                CommandSpec {
                    program: "dsh".into(),
                    args: vec![
                        "web".into(),
                        "--host".into(),
                        "127.0.0.1".into(),
                        "--port".into(),
                        "3080".into(),
                    ],
                    working_directory: known_project.clone(),
                }
            };
            let (process, stop, logs) = if use_launcher {
                (
                    ProcessProbe::SystemdUserUnit {
                        unit: "deepseek-harness-web.service".into(),
                    },
                    StopMethod::SystemdUserUnit {
                        unit: "deepseek-harness-web.service".into(),
                    },
                    LogSource::SystemdUserUnit {
                        unit: "deepseek-harness-web.service".into(),
                        lines: default_log_lines(),
                    },
                )
            } else {
                (
                    ProcessProbe::CommandContains {
                        pattern: "dsh web".into(),
                    },
                    StopMethod::Process {
                        timeout_seconds: default_stop_timeout(),
                    },
                    LogSource::None,
                )
            };

            Self {
                schema_version: 1,
                display_name: default_display_name(),
                url: default_url(),
                health_url: None,
                poll_interval_seconds: default_poll_interval(),
                start_wait_seconds: default_start_wait(),
                start_opens_url: use_launcher,
                project_directory: known_project,
                start: Some(start),
                process,
                stop,
                logs,
            }
        }

        #[cfg(not(target_os = "linux"))]
        Self {
            schema_version: 1,
            display_name: default_display_name(),
            url: default_url(),
            health_url: None,
            poll_interval_seconds: default_poll_interval(),
            start_wait_seconds: default_start_wait(),
            start_opens_url: false,
            project_directory: None,
            start: Some(CommandSpec {
                program: "dsh".into(),
                args: vec![
                    "web".into(),
                    "--host".into(),
                    "127.0.0.1".into(),
                    "--port".into(),
                    "3080".into(),
                ],
                working_directory: None,
            }),
            process: ProcessProbe::CommandContains {
                pattern: "dsh web".into(),
            },
            stop: StopMethod::Process {
                timeout_seconds: default_stop_timeout(),
            },
            logs: LogSource::None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            bail!(
                "unsupported schema_version {}; expected 1",
                self.schema_version
            );
        }
        if self.display_name.trim().is_empty() {
            bail!("display_name cannot be empty");
        }
        validate_url_without_credentials("url", &self.url)?;
        if let Some(url) = &self.health_url {
            validate_url_without_credentials("health_url", url)?;
        }
        if !(1..=300).contains(&self.poll_interval_seconds) {
            bail!("poll_interval_seconds must be between 1 and 300");
        }
        if !(1..=300).contains(&self.start_wait_seconds) {
            bail!("start_wait_seconds must be between 1 and 300");
        }
        if let Some(command) = &self.start {
            validate_command(command)?;
        }
        match &self.process {
            ProcessProbe::SystemdUserUnit { unit } if unit.trim().is_empty() => {
                bail!("process systemd unit cannot be empty")
            }
            ProcessProbe::CommandContains { pattern } if pattern.trim().is_empty() => {
                bail!("process command pattern cannot be empty")
            }
            _ => {}
        }
        match &self.stop {
            StopMethod::SystemdUserUnit { unit } if unit.trim().is_empty() => {
                bail!("stop systemd unit cannot be empty")
            }
            StopMethod::Process { timeout_seconds } if *timeout_seconds > 300 => {
                bail!("stop timeout_seconds must be at most 300")
            }
            StopMethod::Command {
                program,
                args,
                working_directory,
            } => validate_command(&CommandSpec {
                program: program.clone(),
                args: args.clone(),
                working_directory: working_directory.clone(),
            })?,
            _ => {}
        }
        match &self.logs {
            LogSource::SystemdUserUnit { unit, lines } => {
                if unit.trim().is_empty() || *lines == 0 || *lines > 100_000 {
                    bail!("log systemd unit must be non-empty and lines must be 1..=100000")
                }
            }
            LogSource::File { max_bytes, .. } | LogSource::Command { max_bytes, .. }
                if *max_bytes == 0 || *max_bytes > 100 * 1024 * 1024 =>
            {
                bail!("log max_bytes must be between 1 and 104857600")
            }
            LogSource::Command {
                program,
                args,
                working_directory,
                ..
            } => validate_command(&CommandSpec {
                program: program.clone(),
                args: args.clone(),
                working_directory: working_directory.clone(),
            })?,
            _ => {}
        }
        Ok(())
    }

    pub fn health_endpoint(&self) -> &str {
        self.health_url.as_deref().unwrap_or(&self.url)
    }

    pub fn poll_interval(&self) -> Duration {
        Duration::from_secs(self.poll_interval_seconds)
    }
}

fn validate_command(command: &CommandSpec) -> Result<()> {
    if command.program.trim().is_empty() {
        bail!("command program cannot be empty");
    }
    if command.program.contains('\0') || command.args.iter().any(|arg| arg.contains('\0')) {
        bail!("command contains a NUL byte");
    }
    Ok(())
}

fn validate_url_without_credentials(field: &str, value: &str) -> Result<()> {
    let parsed = Url::parse(value).with_context(|| format!("{field} is not a valid URL"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("{field} must use http or https");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("{field} must not contain credentials");
    }
    for (key, _) in parsed.query_pairs() {
        let normalized = key.to_ascii_lowercase();
        if ["token", "api_key", "apikey", "password", "secret", "auth"]
            .iter()
            .any(|sensitive| normalized.contains(sensitive))
        {
            bail!("{field} must not contain credential-like query parameters");
        }
    }
    Ok(())
}

pub fn project_dirs() -> Result<ProjectDirs> {
    ProjectDirs::from(APP_QUALIFIER, APP_ORGANIZATION, APP_NAME)
        .context("the operating system did not provide an application data directory")
}

pub fn default_config_path() -> Result<PathBuf> {
    Ok(project_dirs()?.config_dir().join("config.toml"))
}

pub fn log_snapshot_path() -> Result<PathBuf> {
    Ok(project_dirs()?.cache_dir().join("logs.txt"))
}

pub fn load_or_create(path: &Path) -> Result<AppConfig> {
    if !path.exists() {
        let config = AppConfig::platform_default();
        write_config(path, &config)?;
        return Ok(config);
    }
    let contents = fs::read_to_string(path)
        .with_context(|| format!("failed to read config {}", path.display()))?;
    let config: AppConfig = toml::from_str(&contents)
        .with_context(|| format!("failed to parse config {}", path.display()))?;
    config.validate()?;
    Ok(config)
}

pub fn write_config(path: &Path, config: &AppConfig) -> Result<()> {
    config.validate()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create config directory {}", parent.display()))?;
    }
    let serialized = toml::to_string_pretty(config).context("failed to serialize config")?;
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("failed to write config {}", path.display()))?;
    file.write_all(serialized.as_bytes())?;
    Ok(())
}

pub fn expand_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if text == "~" {
        return BaseDirs::new()
            .map(|dirs| dirs.home_dir().to_path_buf())
            .unwrap_or_else(|| path.into());
    }
    if let Some(rest) = text.strip_prefix("~/") {
        if let Some(base_dirs) = BaseDirs::new() {
            return base_dirs.home_dir().join(rest);
        }
    }
    path.to_path_buf()
}

pub fn expand_program(program: &str) -> String {
    expand_path(Path::new(program))
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_config() -> AppConfig {
        AppConfig {
            schema_version: 1,
            display_name: "Test".into(),
            url: "http://127.0.0.1:3080".into(),
            health_url: None,
            poll_interval_seconds: 5,
            start_wait_seconds: 10,
            start_opens_url: false,
            project_directory: None,
            start: None,
            process: ProcessProbe::CommandContains {
                pattern: "dsh web".into(),
            },
            stop: StopMethod::None,
            logs: LogSource::None,
        }
    }

    #[test]
    fn rejects_credentials_in_urls() {
        let mut config = valid_config();
        config.url = "http://user:password@127.0.0.1:3080".into();
        assert!(config
            .validate()
            .unwrap_err()
            .to_string()
            .contains("credentials"));

        config.url = "http://127.0.0.1:3080/?api_token=secret".into();
        assert!(config
            .validate()
            .unwrap_err()
            .to_string()
            .contains("credential-like"));
    }

    #[test]
    fn round_trips_config_without_unknown_state() {
        let config = valid_config();
        let text = toml::to_string_pretty(&config).unwrap();
        let decoded: AppConfig = toml::from_str(&text).unwrap();
        decoded.validate().unwrap();
        assert_eq!(decoded.url, config.url);
    }

    #[test]
    fn explicit_unknown_fields_are_rejected() {
        let text = r#"
schema_version = 1
url = "http://127.0.0.1:3080"
surprise = true

[process]
type = "command-contains"
pattern = "dsh web"

[stop]
type = "none"

[logs]
type = "none"
"#;
        assert!(toml::from_str::<AppConfig>(text).is_err());
    }
}
