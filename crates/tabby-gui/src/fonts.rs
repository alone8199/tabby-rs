//! Fonts: Tabby's bundled Source Sans Pro (UI) and Source Code Pro (terminal
//! fallback), plus the platform terminal font (Liberation Mono / Consolas /
//! Menlo), an optional user-chosen monospace family and a CJK fallback from the
//! host operating system.

use eframe::egui::{FontData, FontDefinitions, FontFamily};
use std::path::{Path, PathBuf};

const SOURCE_SANS_REGULAR: &[u8] = include_bytes!("../assets/fonts/SourceSansPro-Regular.ttf");
const SOURCE_SANS_LIGHT: &[u8] = include_bytes!("../assets/fonts/SourceSansPro-Light.ttf");
const SOURCE_SANS_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/SourceSansPro-Semibold.ttf");
const SOURCE_SANS_BOLD: &[u8] = include_bytes!("../assets/fonts/SourceSansPro-Bold.ttf");
const SOURCE_SANS_ITALIC: &[u8] = include_bytes!("../assets/fonts/SourceSansPro-It.ttf");
const SOURCE_CODE_PRO: &[u8] = include_bytes!("../assets/fonts/SourceCodePro.ttf");

/// Tabby's platform default terminal font (`platformDefaults` in
/// tabby-terminal/src/config.ts).
pub fn platform_default_family() -> &'static str {
    if cfg!(target_os = "windows") {
        "Consolas"
    } else if cfg!(target_os = "macos") {
        "Menlo"
    } else {
        "Liberation Mono"
    }
}

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "windows") {
        if let Ok(windir) = std::env::var("WINDIR") {
            dirs.push(PathBuf::from(windir).join("Fonts"));
        } else {
            dirs.push(PathBuf::from("C:\\Windows\\Fonts"));
        }
        if let Some(local) = dirs::data_local_dir() {
            dirs.push(local.join("Microsoft").join("Windows").join("Fonts"));
        }
    } else if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/System/Library/Fonts/Supplemental"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        if let Some(home) = dirs::home_dir() {
            dirs.push(home.join("Library").join("Fonts"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        if let Some(data) = dirs::data_dir() {
            dirs.push(data.join("fonts"));
        }
        if let Some(home) = dirs::home_dir() {
            dirs.push(home.join(".local").join("share").join("fonts"));
            dirs.push(home.join(".fonts"));
        }
    }
    dirs.retain(|d| d.exists());
    dirs
}

fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn is_font_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .as_deref(),
        Some("ttf") | Some("otf") | Some("ttc") | Some("otc")
    )
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 || out.len() > 4000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, depth - 1, out);
        } else if is_font_file(&path) {
            out.push(path);
        }
    }
}

/// Find a font file whose file name contains `family` (spaces/case ignored).
pub fn find_font_file(family: &str) -> Option<PathBuf> {
    let needle = normalize(family);
    if needle.is_empty() {
        return None;
    }
    let mut files = Vec::new();
    for dir in font_dirs() {
        walk(&dir, 4, &mut files);
    }
    files.into_iter().find(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(|n| normalize(n).contains(&needle))
            .unwrap_or(false)
    })
}

fn first_existing(candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists() && is_font_file(p))
}

fn platform_mono_candidates() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    if cfg!(target_os = "windows") {
        if let Some(p) = first_existing(&["C:\\Windows\\Fonts\\consola.ttf"]) {
            out.push(("win-consolas", p));
        }
    } else if cfg!(target_os = "macos") {
        if let Some(p) = first_existing(&[
            "/System/Library/Fonts/Menlo.ttc",
            "/System/Library/Fonts/SFNSMono.ttf",
            "/System/Library/Fonts/Supplemental/Andale Mono.ttf",
        ]) {
            out.push(("mac-mono", p));
        }
    } else if let Some(p) = first_existing(&[
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationMono-Regular.ttf",
        "/usr/share/fonts/liberation-mono/LiberationMono-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ]) {
        out.push(("linux-mono", p));
    }
    out
}

fn cjk_candidates() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    if cfg!(target_os = "windows") {
        for (key, path) in [
            ("cjk-msyh", "C:\\Windows\\Fonts\\msyh.ttc"),
            ("cjk-msyh-ttf", "C:\\Windows\\Fonts\\msyh.ttf"),
            ("cjk-simsun", "C:\\Windows\\Fonts\\simsun.ttc"),
            ("cjk-simhei", "C:\\Windows\\Fonts\\simhei.ttf"),
        ] {
            if let Some(p) = first_existing(&[path]) {
                out.push((key, p));
                break;
            }
        }
    } else if cfg!(target_os = "macos") {
        for (key, path) in [
            ("cjk-pingfang", "/System/Library/Fonts/PingFang.ttc"),
            ("cjk-hiragino", "/System/Library/Fonts/Hiragino Sans GB.ttc"),
            ("cjk-stheiti", "/System/Library/Fonts/STHeiti Light.ttc"),
        ] {
            if let Some(p) = first_existing(&[path]) {
                out.push((key, p));
                break;
            }
        }
    } else {
        for (key, path) in [
            (
                "cjk-noto",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            ),
            (
                "cjk-noto",
                "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            ),
            (
                "cjk-noto-sc",
                "/usr/share/fonts/opentype/noto/NotoSansCJKsc-Regular.otf",
            ),
            ("cjk-wqy", "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc"),
            ("cjk-wqy", "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"),
            (
                "cjk-droid",
                "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            ),
            ("cjk-uming", "/usr/share/fonts/truetype/arphic/uming.ttc"),
        ] {
            if let Some(p) = first_existing(&[path]) {
                out.push((key, p));
                break;
            }
        }
    }
    out
}

fn named_family(name: &str) -> FontFamily {
    FontFamily::Name(std::sync::Arc::from(name))
}

/// Register fonts with egui. Safe to call again after the preferred monospace
/// family changes. Returns a list of loaded font descriptions for diagnostics.
pub fn install_fonts(ctx: &egui::Context, preferred_family: &str) -> Vec<String> {
    let mut fonts = FontDefinitions::default();
    let mut loaded = Vec::new();

    let insert = |fonts: &mut FontDefinitions, key: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(key.to_string(), FontData::from_static(bytes));
    };

    // 1. Bundled UI fonts (Source Sans Pro — Tabby's `$font-family-sans-serif`).
    insert(&mut fonts, "SourceSans", SOURCE_SANS_REGULAR);
    insert(&mut fonts, "SourceSansLight", SOURCE_SANS_LIGHT);
    insert(&mut fonts, "SourceSansSemi", SOURCE_SANS_SEMIBOLD);
    insert(&mut fonts, "SourceSansBold", SOURCE_SANS_BOLD);
    insert(&mut fonts, "SourceSansItalic", SOURCE_SANS_ITALIC);
    // 2. Bundled monospace font (shipped by Tabby for its terminal).
    insert(&mut fonts, "SourceCodePro", SOURCE_CODE_PRO);

    // 3. Optional user-chosen monospace family: goes to the front.
    let mut preferred_key: Option<String> = None;
    let wanted = if preferred_family.trim().is_empty() {
        platform_default_family()
    } else {
        preferred_family.trim()
    };
    let mut user_key: Option<String> = None;
    if let Some(path) = find_font_file(wanted) {
        if let Ok(bytes) = std::fs::read(&path) {
            let key = "user-mono".to_string();
            fonts
                .font_data
                .insert(key.clone(), FontData::from_owned(bytes));
            loaded.push(format!("{wanted} ({})", path.display()));
            user_key = Some(key);
        }
    }

    // 4. Platform monospace font as an extra option.
    let mut mono_add: Vec<String> = Vec::new();
    for (key, path) in platform_mono_candidates() {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts
                .font_data
                .insert(key.to_string(), FontData::from_owned(bytes));
            loaded.push(format!("{key} ({})", path.display()));
            mono_add.push(key.to_string());
        }
    }

    // 5. CJK fallback.
    let mut fallback_keys: Vec<String> = Vec::new();
    for (key, path) in cjk_candidates() {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts
                .font_data
                .insert(key.to_string(), FontData::from_owned(bytes));
            loaded.push(format!("{key} ({})", path.display()));
            fallback_keys.push(key.to_string());
        }
    }

    // ----- families --------------------------------------------------------
    // UI (proportional): Source Sans Pro first, then egui's built-in fonts for
    // symbols not present in Source Sans Pro, then CJK.
    let mut prop: Vec<String> = vec!["SourceSans".into()];
    prop.extend(
        fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default(),
    );
    prop.extend(fallback_keys.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, prop);

    fonts.families.insert(
        named_family("sans-light"),
        std::iter::once("SourceSansLight".to_string())
            .chain(fallback_keys.iter().cloned())
            .collect(),
    );
    fonts.families.insert(
        named_family("sans-semi"),
        std::iter::once("SourceSansSemi".to_string())
            .chain(fallback_keys.iter().cloned())
            .collect(),
    );
    fonts.families.insert(
        named_family("sans-bold"),
        std::iter::once("SourceSansBold".to_string())
            .chain(fallback_keys.iter().cloned())
            .collect(),
    );
    fonts.families.insert(
        named_family("sans-italic"),
        std::iter::once("SourceSansItalic".to_string())
            .chain(fallback_keys.iter().cloned())
            .collect(),
    );

    // Monospace: user/platform font -> Source Code Pro -> platform extras ->
    // egui defaults -> CJK.
    let mut mono: Vec<String> = Vec::new();
    if let Some(k) = &user_key {
        mono.push(k.clone());
        preferred_key = Some(k.clone());
    }
    if preferred_key.is_none() {
        // User asked for a font we could not locate on disk: still honour the
        // Tabby default order by starting with Source Code Pro.
    }
    mono.push("SourceCodePro".into());
    mono.extend(mono_add);
    mono.extend(
        fonts
            .families
            .get(&FontFamily::Monospace)
            .cloned()
            .unwrap_or_default(),
    );
    mono.extend(fallback_keys.iter().cloned());
    fonts.families.insert(FontFamily::Monospace, mono);

    ctx.set_fonts(fonts);
    loaded
}
