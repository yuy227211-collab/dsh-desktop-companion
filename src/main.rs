use anyhow::{Context, Result};
use clap::Parser;
use dsh_desktop_companion::{
    config::{
        default_config_path, expand_path, load_or_create, log_snapshot_path, AppConfig, LogSource,
        StopMethod,
    },
    service::{
        collect_logs, open_or_start, probe_status, restart_service, stop_service, ServiceStatus,
    },
};
use png::ColorType;
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use single_instance::SingleInstance;
use std::{fs, io::Cursor, path::PathBuf, sync::Arc, thread, time::Duration};
use tao::{
    event::{Event, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

const MENU_OPEN: &str = "open";
const MENU_REFRESH: &str = "refresh";
const MENU_LOGS: &str = "logs";
const MENU_PROJECT: &str = "project";
const MENU_CONFIG: &str = "config";
const MENU_RESTART: &str = "restart";
const MENU_STOP: &str = "stop";
const MENU_QUIT: &str = "quit";

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Use an explicit configuration file instead of the platform default.
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,

    /// Print one real process/HTTP status snapshot as JSON and exit.
    #[arg(long)]
    status: bool,

    /// Print the resolved configuration path and exit.
    #[arg(long)]
    print_config_path: bool,

    /// Exit the tray process after N seconds (intended for smoke tests).
    #[arg(long, hide = true, value_name = "SECONDS")]
    quit_after: Option<u64>,
}

#[derive(Debug, Clone)]
enum UserEvent {
    Menu(String),
    Status(ServiceStatus),
    ActionFinished { result: Result<String, String> },
    Quit,
}

struct TrayUi {
    _tray: TrayIcon,
    status: MenuItem,
    open: MenuItem,
    restart: MenuItem,
    stop: MenuItem,
}

impl TrayUi {
    fn update_status(&self, status: &ServiceStatus) {
        let label = if status.process_error.is_some() && !status.http_healthy {
            "Process probe error · HTTP unavailable".to_string()
        } else {
            status.menu_label()
        };
        self.status.set_text(label);
        self.open.set_text(if status.http_healthy {
            "Open DeepSeek Harness"
        } else {
            "Start && Open DeepSeek Harness"
        });
        self.stop.set_enabled(status.process_running);
        self.restart
            .set_enabled(status.process_running || status.http_healthy);
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let config_path = match cli.config {
        Some(path) => path,
        None => default_config_path()?,
    };

    if cli.print_config_path {
        println!("{}", config_path.display());
        return Ok(());
    }

    let config = Arc::new(load_or_create(&config_path)?);
    if cli.status {
        println!("{}", serde_json::to_string_pretty(&probe_status(&config))?);
        return Ok(());
    }

    let instance = SingleInstance::new("io.github.yuy227211-collab.dsh-desktop-companion")
        .context("failed to create the single-instance lock")?;
    if !instance.is_single() {
        let _ = MessageDialog::new()
            .set_level(MessageLevel::Info)
            .set_title("DSH Desktop Companion")
            .set_description("The tray companion is already running.")
            .set_buttons(MessageButtons::Ok)
            .show();
        return Ok(());
    }

    run_tray(config, Arc::new(config_path), cli.quit_after)
}

fn run_tray(
    config: Arc<AppConfig>,
    config_path: Arc<PathBuf>,
    quit_after: Option<u64>,
) -> Result<()> {
    #[cfg(target_os = "macos")]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(not(target_os = "macos"))]
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
        event_loop.set_dock_visibility(false);
    }
    let proxy = event_loop.create_proxy();

    let menu_proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let _ = menu_proxy.send_event(UserEvent::Menu(event.id.0));
    }));

    start_status_poller(proxy.clone(), config.clone());
    request_status(proxy.clone(), config.clone());

    if let Some(seconds) = quit_after {
        let quit_proxy = proxy.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(seconds));
            let _ = quit_proxy.send_event(UserEvent::Quit);
        });
    }

    let mut ui: Option<TrayUi> = None;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => match build_tray(&config) {
                Ok(tray) => ui = Some(tray),
                Err(error) => {
                    show_error(
                        "DSH Desktop Companion could not start",
                        &format!("{error:#}"),
                    );
                    *control_flow = ControlFlow::Exit;
                }
            },
            Event::UserEvent(UserEvent::Status(status)) => {
                if let Some(ui) = &ui {
                    ui.update_status(&status);
                }
            }
            Event::UserEvent(UserEvent::ActionFinished { result }) => match result {
                Ok(message) => eprintln!("{message}"),
                Err(error) => show_error("DSH Desktop Companion", &error),
            },
            Event::UserEvent(UserEvent::Menu(id)) => match id.as_str() {
                MENU_OPEN => spawn_action(proxy.clone(), config.clone(), |config| {
                    open_or_start(config)
                }),
                MENU_REFRESH => request_status(proxy.clone(), config.clone()),
                MENU_LOGS => spawn_action(proxy.clone(), config.clone(), open_log_snapshot),
                MENU_PROJECT => {
                    let result = config
                        .project_directory
                        .as_ref()
                        .context("no project directory is configured")
                        .and_then(|path| {
                            let path = expand_path(path);
                            open::that(&path)
                                .with_context(|| format!("failed to open {}", path.display()))
                        })
                        .map(|_| "Opened the project directory".into())
                        .map_err(|error| format!("{error:#}"));
                    let _ = proxy.send_event(UserEvent::ActionFinished { result });
                }
                MENU_CONFIG => {
                    let result = open::that(config_path.as_ref())
                        .with_context(|| {
                            format!("failed to open configuration {}", config_path.display())
                        })
                        .map(|_| "Opened the configuration file".into())
                        .map_err(|error| format!("{error:#}"));
                    let _ = proxy.send_event(UserEvent::ActionFinished { result });
                }
                MENU_RESTART => {
                    if confirm(
                        "Restart DeepSeek Harness?",
                        "This will stop the configured service and start it again.",
                    ) {
                        spawn_action(proxy.clone(), config.clone(), restart_service);
                    }
                }
                MENU_STOP => {
                    if confirm(
                        "Stop DeepSeek Harness?",
                        "This will stop the configured service. The companion will remain open.",
                    ) {
                        spawn_action(proxy.clone(), config.clone(), stop_service);
                    }
                }
                MENU_QUIT => *control_flow = ControlFlow::Exit,
                _ => {}
            },
            Event::UserEvent(UserEvent::Quit) => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
}

fn build_tray(config: &AppConfig) -> Result<TrayUi> {
    let menu = Menu::new();
    let status = MenuItem::with_id("status", "Checking process and HTTP…", false, None);
    let open = MenuItem::with_id(MENU_OPEN, "Open DeepSeek Harness", true, None);
    let refresh = MenuItem::with_id(MENU_REFRESH, "Refresh Status", true, None);
    let logs = MenuItem::with_id(
        MENU_LOGS,
        "View Logs",
        !matches!(config.logs, LogSource::None),
        None,
    );
    let project = MenuItem::with_id(
        MENU_PROJECT,
        "Open Project Directory",
        config.project_directory.is_some(),
        None,
    );
    let open_config = MenuItem::with_id(MENU_CONFIG, "Open Configuration", true, None);
    let restart = MenuItem::with_id(
        MENU_RESTART,
        "Restart Service…",
        config.start.is_some() && !matches!(config.stop, StopMethod::None),
        None,
    );
    let stop = MenuItem::with_id(
        MENU_STOP,
        "Stop Service…",
        !matches!(config.stop, StopMethod::None),
        None,
    );
    let quit = MenuItem::with_id(MENU_QUIT, "Quit Companion", true, None);
    let separator_1 = PredefinedMenuItem::separator();
    let separator_2 = PredefinedMenuItem::separator();
    let separator_3 = PredefinedMenuItem::separator();

    menu.append(&status)?;
    menu.append(&separator_1)?;
    menu.append(&open)?;
    menu.append(&refresh)?;
    menu.append(&logs)?;
    menu.append(&project)?;
    menu.append(&open_config)?;
    menu.append(&separator_2)?;
    menu.append(&restart)?;
    menu.append(&stop)?;
    menu.append(&separator_3)?;
    menu.append(&quit)?;

    let tray = TrayIconBuilder::new()
        .with_id("dsh-desktop-companion")
        .with_tooltip("DSH Desktop Companion")
        .with_icon(load_icon()?)
        .with_icon_as_template(true)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(true)
        .build()
        .context("failed to create the native tray icon")?;

    Ok(TrayUi {
        _tray: tray,
        status,
        open,
        restart,
        stop,
    })
}

fn load_icon() -> Result<Icon> {
    let decoder = png::Decoder::new(Cursor::new(include_bytes!("../assets/icon-32.png")));
    let mut reader = decoder
        .read_info()
        .context("failed to decode embedded icon")?;
    let mut buffer = vec![0; reader.output_buffer_size().context("icon is too large")?];
    let info = reader
        .next_frame(&mut buffer)
        .context("failed to read embedded icon pixels")?;
    if info.color_type != ColorType::Rgba {
        anyhow::bail!("embedded tray icon must be RGBA");
    }
    buffer.truncate(info.buffer_size());
    Icon::from_rgba(buffer, info.width, info.height).context("invalid tray icon dimensions")
}

fn start_status_poller(proxy: EventLoopProxy<UserEvent>, config: Arc<AppConfig>) {
    thread::spawn(move || loop {
        thread::sleep(config.poll_interval());
        let status = probe_status(&config);
        if proxy.send_event(UserEvent::Status(status)).is_err() {
            break;
        }
    });
}

fn request_status(proxy: EventLoopProxy<UserEvent>, config: Arc<AppConfig>) {
    thread::spawn(move || {
        let status = probe_status(&config);
        let _ = proxy.send_event(UserEvent::Status(status));
    });
}

fn spawn_action<F>(proxy: EventLoopProxy<UserEvent>, config: Arc<AppConfig>, action: F)
where
    F: FnOnce(&AppConfig) -> Result<String> + Send + 'static,
{
    thread::spawn(move || {
        let result = action(&config).map_err(|error| format!("{error:#}"));
        let _ = proxy.send_event(UserEvent::ActionFinished { result });
        let _ = proxy.send_event(UserEvent::Status(probe_status(&config)));
    });
}

fn open_log_snapshot(config: &AppConfig) -> Result<String> {
    let logs = collect_logs(config)?;
    let path = log_snapshot_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let status = probe_status(config);
    let body = format!(
        "DSH Desktop Companion log snapshot\nStatus: {}\nChecked: {}\n\n{}",
        status.menu_label(),
        status.checked_at_unix_ms,
        logs
    );
    fs::write(&path, body)
        .with_context(|| format!("failed to write log snapshot {}", path.display()))?;
    open::that(&path).with_context(|| format!("failed to open log snapshot {}", path.display()))?;
    Ok(format!("Opened log snapshot {}", path.display()))
}

fn confirm(title: &str, description: &str) -> bool {
    matches!(
        MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title(title)
            .set_description(description)
            .set_buttons(MessageButtons::OkCancel)
            .show(),
        MessageDialogResult::Ok | MessageDialogResult::Yes
    )
}

fn show_error(title: &str, description: &str) {
    let _ = MessageDialog::new()
        .set_level(MessageLevel::Error)
        .set_title(title)
        .set_description(description)
        .set_buttons(MessageButtons::Ok)
        .show();
}
