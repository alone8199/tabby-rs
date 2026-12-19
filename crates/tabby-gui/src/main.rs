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

const APP_NAME: &str = "Tabby RS";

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

/// Build a 64x64 window icon: dark rounded tile with a prompt chevron.
fn make_icon() -> egui::IconData {
    const S: usize = 64;
    let mut rgba = vec![0u8; S * S * 4];
    let inside_rounded = |x: i32, y: i32, r: i32| -> bool {
        let (x0, y0, x1, y1) = (r, r, S as i32 - 1 - r, S as i32 - 1 - r);
        if x >= x0 && x <= x1 || y >= y0 && y <= y1 {
            return x >= 0 && y >= 0 && x < S as i32 && y < S as i32;
        }
        let cx = if x < x0 { x0 } else { x1 };
        let cy = if y < y0 { y0 } else { y1 };
        let dx = x - cx;
        let dy = y - cy;
        dx * dx + dy * dy <= r * r
    };
    let mut put = |x: i32, y: i32, c: [u8; 4]| {
        if x >= 0 && y >= 0 && (x as usize) < S && (y as usize) < S {
            let idx = (y as usize * S + x as usize) * 4;
            rgba[idx..idx + 4].copy_from_slice(&c);
        }
    };
    for y in 0..S as i32 {
        for x in 0..S as i32 {
            if inside_rounded(x, y, 13) {
                // Subtle vertical gradient.
                let t = y as f32 / S as f32;
                let r = (0x24 as f32 * (1.0 - t) + 0x1a as f32 * t) as u8;
                let g = (0x2d as f32 * (1.0 - t) + 0x21 as f32 * t) as u8;
                let b = (0x40 as f32 * (1.0 - t) + 0x30 as f32 * t) as u8;
                put(x, y, [r, g, b, 255]);
            }
        }
    }
    // Prompt ">" in Tabby green.
    let green = [0xb1, 0xe9, 0x69, 255];
    for (a, b) in [((17, 20), (31, 32)), ((31, 32), (17, 44))] {
        let (x0, y0) = a;
        let (x1, y1) = b;
        let steps = 28;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let x = x0 as f32 + (x1 - x0) as f32 * t;
            let y = y0 as f32 + (y1 - y0) as f32 * t;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    put(x.round() as i32 + dx, y.round() as i32 + dy, green);
                }
            }
        }
    }
    // Underscore cursor in Tabby blue.
    let blue = [0x5d, 0xa9, 0xf6, 255];
    for y in 42..46 {
        for x in 34..48 {
            put(x, y, blue);
        }
    }
    egui::IconData {
        rgba,
        width: S as u32,
        height: S as u32,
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

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id("tabby-rs")
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([560.0, 360.0])
            .with_icon(Arc::new(make_icon())),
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
