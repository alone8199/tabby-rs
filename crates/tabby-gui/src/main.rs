//! Tabby RS — a lightweight, native Rust rewrite of the Tabby terminal.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod chrome;
mod fonts;
mod model;
mod settings;
mod terminal_view;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use tabby_core::Config;

const APP_NAME: &str = "Tabby";

fn print_help() {
    println!(
        "{APP_NAME} {} — a lightweight native terminal emulator written in Rust\n\
         \n\
         USAGE:\n    tabby-rs [OPTIONS]\n\
         \n\
         OPTIONS:\n\
         \x20   -p, --profile <NAME>    Open a tab with the given profile on startup\n\
         \x20       --config <PATH>     Use a specific config file\n\
         \x20       --list-profiles     Print configured profiles and exit\n\
         \x20       --dump-config       Print the effective configuration (TOML) and exit\n\
         \x20       --check-config      Validate the configuration file and exit\n\
         \x20   -V, --version           Print version and exit\n\
         \x20   -h, --help              Print this help and exit\n\
         \n\
         SHORTCUTS:\n\
         \x20   Ctrl+Shift+T  new tab          Ctrl+Shift+W  close tab\n\
         \x20   Ctrl+Shift+D  split right      Ctrl+Shift+E  split down\n\
         \x20   Ctrl+Shift+Q  close pane       Ctrl+Shift+F  find\n\
         \x20   Ctrl+Shift+P  command palette  Ctrl+,        settings\n\
         \x20   Ctrl+Shift+C/V  copy / paste   Ctrl+Tab      next tab\n\
         \x20   Alt+1..9  select tab           Ctrl+=/-/0    zoom\n",
        tabby_core::VERSION
    );
}

struct Cli {
    profile: Option<String>,
    config: Option<PathBuf>,
    list_profiles: bool,
    dump_config: bool,
    check_config: bool,
    version: bool,
    help: bool,
}

fn parse_args(args: &[String]) -> Result<Cli, String> {
    let mut cli = Cli {
        profile: None,
        config: None,
        list_profiles: false,
        dump_config: false,
        check_config: false,
        version: false,
        help: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--profile" | "-p" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "--profile requires a value".to_string())?;
                cli.profile = Some(v.clone());
            }
            "--config" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| "--config requires a value".to_string())?;
                cli.config = Some(PathBuf::from(v));
            }
            "--list-profiles" => cli.list_profiles = true,
            "--dump-config" => cli.dump_config = true,
            "--check-config" => cli.check_config = true,
            "-V" | "--version" => cli.version = true,
            "-h" | "--help" => cli.help = true,
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    Ok(cli)
}

/// Window icon: the original Tabby logo rasterized to RGBA (`assets/icons/app-icon.rgba`,
/// 256×256) so the taskbar / dock entry matches the original app.
fn app_icon() -> egui::IconData {
    const S: u32 = 256;
    let bytes: &[u8] = include_bytes!("../assets/icons/app-icon.rgba");
    egui::IconData {
        rgba: bytes.to_vec(),
        width: S,
        height: S,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("tabby-rs: {e}\nTry `tabby-rs --help`.");
            std::process::exit(2);
        }
    };
    if cli.help {
        print_help();
        return;
    }
    if cli.version {
        println!("tabby-rs {}", tabby_core::VERSION);
        return;
    }

    let config_path = cli.config.clone().unwrap_or_else(Config::default_path);
    let load_result = Config::load(&config_path);
    let (mut config, load_error) = match load_result {
        Ok(c) => (c, None),
        Err(e) => (
            Config::default(),
            Some(format!("Config error in {}: {e}", config_path.display())),
        ),
    };

    if cli.check_config {
        match &load_error {
            None => {
                println!("Configuration OK: {}", config_path.display());
                println!("  profiles: {}", config.profiles.len());
                println!("  default profile: {}", config.default_profile);
                return;
            }
            Some(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
    if cli.list_profiles {
        for p in &config.profiles {
            let mark = if p.name == config.default_profile {
                "*"
            } else {
                " "
            };
            println!("{mark} {:<16} {}", p.name, p.summary());
        }
        return;
    }
    if cli.dump_config {
        match config.to_toml() {
            Ok(t) => {
                print!("{t}");
                return;
            }
            Err(e) => {
                eprintln!("tabby-rs: {e}");
                std::process::exit(1);
            }
        }
    }

    if let Some(e) = load_error {
        eprintln!("tabby-rs: {e} (using defaults)");
        let _ = config.save(&config_path);
        config = Config::default();
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_app_id("tabby")
        .with_inner_size([1120.0, 720.0])
        .with_min_inner_size([560.0, 360.0])
        .with_icon(Arc::new(app_icon()));
    // Original Tabby draws its own 38px tab bar in place of the OS title bar on
    // Linux/Windows; on macOS the native traffic lights are overlaid on the bar.
    #[cfg(not(target_os = "macos"))]
    {
        viewport = viewport.with_decorations(false);
    }
    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(true)
            .with_title_shown(false)
            .with_titlebar_buttons_shown(true);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let profile = cli.profile.clone();
    let result = eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            let app = app::TabbyApp::new(cc, config, config_path.clone(), profile.clone());
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = result {
        eprintln!("tabby-rs: failed to start the GUI: {e}");
        std::process::exit(1);
    }
}
