//! WShort composition root.
//!
//! M1 scope: configuration, logging, safe mode, startup/shutdown ordering and
//! `wshort doctor`. There is deliberately no tray, no hook and no COM adapter yet:
//! those are later milestones and this binary does not pretend otherwise.

#![forbid(unsafe_code)]

mod doctor;
mod lifecycle;
mod logging;
mod paths;

use std::io::BufRead;
use std::path::PathBuf;
use std::process::ExitCode;

use lifecycle::{App, ConfigService, WatcherService};

const USAGE: &str = "\
wshort — keyboard-first formatting for Microsoft Word

USAGE:
    wshort [OPTIONS]

OPTIONS:
    --doctor              Run environment and configuration checks, then exit
    --json                With --doctor: machine-readable output
    --config <PATH>       Use a specific configuration file
    --safe-mode           Ignore user configuration (embedded defaults, no plugins)
    --watch               Keep running and watch the config file until Enter
    -V, --version         Print version
    -h, --help            Print this help

EXIT CODES:
    0  success
    1  warnings only (doctor)
    2  errors
";

#[derive(Debug, Default, PartialEq, Eq)]
struct Cli {
    doctor: bool,
    json: bool,
    watch: bool,
    safe_mode: bool,
    version: bool,
    help: bool,
    config: Option<PathBuf>,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--doctor" => cli.doctor = true,
            "--json" => cli.json = true,
            "--watch" => cli.watch = true,
            "--safe-mode" => cli.safe_mode = true,
            "--version" | "-V" => cli.version = true,
            "--help" | "-h" => cli.help = true,
            "--config" => {
                let value = iter.next().ok_or("--config requires a path")?;
                cli.config = Some(PathBuf::from(value));
            }
            other => {
                if let Some(value) = other.strip_prefix("--config=") {
                    if value.is_empty() {
                        return Err("--config requires a path".to_string());
                    }
                    cli.config = Some(PathBuf::from(value));
                } else {
                    return Err(format!("unknown argument '{other}'"));
                }
            }
        }
    }

    if cli.json && !cli.doctor {
        return Err("--json is only valid with --doctor".to_string());
    }

    Ok(cli)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_args(args) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("error: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    if cli.help {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if cli.version {
        println!("wshort {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    run(cli)
}

fn run(cli: Cli) -> ExitCode {
    let config_path = cli.config.clone().unwrap_or_else(paths::config_path);

    if cli.doctor {
        let report = doctor::run(config_path);
        if cli.json {
            match serde_json::to_string_pretty(&report) {
                Ok(text) => println!("{text}"),
                Err(error) => eprintln!("error: could not serialize report: {error}"),
            }
        } else {
            print!("{}", report.render());
        }
        return ExitCode::from(report.exit_code());
    }

    // Logging level comes from config, but a broken config must still be logged.
    let store = wshort_config::ConfigStore::new(&config_path);
    let inspected = store.inspect();
    let logging_cfg = inspected
        .config
        .as_ref()
        .map(|c| c.logging.clone())
        .unwrap_or_default();

    let log_dir = paths::log_dir();
    if let Err(error) = logging::init(&log_dir, &logging_cfg) {
        eprintln!("warning: file logging disabled ({error}); continuing with stderr only");
    }

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        config = %config_path.display(),
        safe_mode = cli.safe_mode,
        "wshort starting"
    );

    let mut app = App::new();
    let config_service = ConfigService::new(store, cli.safe_mode);
    let config_handle = config_service.handle();
    app.register(Box::new(config_service));
    app.register(Box::new(WatcherService::new(config_path.clone())));

    if let Err(error) = app.start() {
        let info = error.info();
        tracing::error!(code = %info.code, class = ?info.class, trace_id = %info.trace_id, %error);
        eprintln!("wshort: {error} [{}]", info.code);
        eprintln!("trace id: {}", info.trace_id);
        return ExitCode::from(2);
    }

    let config = config_handle.lock().ok().and_then(|slot| slot.clone());
    match &config {
        Some(config) => {
            println!("wshort {} — ready", env!("CARGO_PKG_VERSION"));
            println!("  config      : {}", config_path.display());
            println!("  logs        : {}", log_dir.display());
            println!("  plugins     : {}", paths::plugins_dir().display());
            println!(
                "  shortcuts   : {} ({} binding(s), capture={:?})",
                if config.shortcuts.enabled {
                    "enabled"
                } else {
                    "disabled"
                },
                config.shortcuts.bindings.len(),
                config.shortcuts.capture_mode
            );
            println!(
                "  local API   : {}",
                if config.api.enabled {
                    format!("enabled on port {}", config.api.port)
                } else {
                    "disabled".to_string()
                }
            );
            if cli.safe_mode {
                println!("  mode        : SAFE (user config ignored)");
            }
            for warning in &inspected.report.warnings {
                println!("  warning     : {} — {}", warning.path, warning.message);
            }
        }
        None => {
            eprintln!("wshort: internal error: configuration service produced no config");
            app.shutdown();
            return ExitCode::from(2);
        }
    }

    if cli.watch {
        println!("\nwatching config — press Enter to exit");
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
    }

    app.shutdown();
    tracing::info!("wshort stopped");
    ExitCode::SUCCESS
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, String> {
        parse_args(args.iter().map(|s| (*s).to_string()))
    }

    #[test]
    fn defaults_are_all_false() {
        assert_eq!(parse(&[]).unwrap(), Cli::default());
    }

    #[test]
    fn parses_flags_and_config_path() {
        let cli = parse(&[
            "--doctor",
            "--json",
            "--config",
            "/tmp/x.toml",
            "--safe-mode",
        ])
        .unwrap();
        assert!(cli.doctor && cli.json && cli.safe_mode);
        assert_eq!(cli.config.unwrap().to_str(), Some("/tmp/x.toml"));
    }

    #[test]
    fn parses_equals_form() {
        let cli = parse(&["--config=/tmp/y.toml"]).unwrap();
        assert_eq!(cli.config.unwrap().to_str(), Some("/tmp/y.toml"));
    }

    #[test]
    fn rejects_unknown_argument() {
        assert!(parse(&["--nope"]).is_err());
    }

    #[test]
    fn rejects_missing_config_value() {
        assert!(parse(&["--config"]).is_err());
    }

    #[test]
    fn rejects_json_without_doctor() {
        assert!(parse(&["--json"]).is_err());
    }
}
