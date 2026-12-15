use crate::services::window_ops;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct OutputInfo {
    pub name: String,
    pub active: bool,
    pub primary: bool,
    pub resolution: Option<String>,
    pub offset: Option<(i32, i32)>,
    pub is_internal: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DisplayState {
    pub outputs: Vec<OutputInfo>,
    pub internal_name: String,
    pub external_name: Option<String>,
    pub mode_label: String,
    pub active_mode_key: String, // "laptop", "mirror", "extend", "external"
    pub autorandr_profiles: Vec<String>,
    pub has_arandr: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    LaptopOnly,
    Mirror,
    ExtendRight,
    ExtendLeft,
    ExternalOnly,
}

fn is_internal_output(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("edp") || lower.starts_with("lvds") || lower.starts_with("dsi")
}

fn parse_geom_token(tok: &str) -> Option<(String, (i32, i32))> {
    // e.g. "1920x1080+0+0" or "1366x768+1920+0"
    let plus1 = tok.find('+')?;
    let res = &tok[..plus1];
    if !res.contains('x') {
        return None;
    }
    let rest = &tok[plus1 + 1..];
    let plus2 = rest.find('+')?;
    let x = rest[..plus2].parse::<i32>().ok()?;
    let y = rest[plus2 + 1..].parse::<i32>().ok()?;
    Some((res.to_string(), (x, y)))
}

pub fn get_display_state() -> DisplayState {
    let mut outputs: Vec<OutputInfo> = Vec::new();

    if let Ok(out) = Command::new("xrandr").arg("--query").output() {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            if line.starts_with(' ') || line.starts_with('\t') {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 2 {
                continue;
            }
            let name = parts[0].to_string();
            let status = parts[1];
            if status != "connected" {
                continue;
            }
            let primary = parts.contains(&"primary");
            let mut resolution: Option<String> = None;
            let mut offset: Option<(i32, i32)> = None;
            for tok in parts.iter().skip(2) {
                if let Some((res, off)) = parse_geom_token(tok) {
                    resolution = Some(res);
                    offset = Some(off);
                    break;
                }
            }
            let active = resolution.is_some();
            outputs.push(OutputInfo {
                is_internal: is_internal_output(&name),
                name,
                active,
                primary,
                resolution,
                offset,
            });
        }
    }

    let internal_name = outputs
        .iter()
        .find(|o| o.is_internal)
        .map(|o| o.name.clone())
        .or_else(|| outputs.first().map(|o| o.name.clone()))
        .unwrap_or_else(|| "eDP-1".to_string());

    let external_name = outputs
        .iter()
        .find(|o| o.name != internal_name)
        .map(|o| o.name.clone());

    let internal_active = outputs
        .iter()
        .find(|o| o.name == internal_name)
        .map(|o| o.active)
        .unwrap_or(true);
    let external_active = external_name
        .as_ref()
        .and_then(|en| outputs.iter().find(|o| o.name == *en))
        .map(|o| o.active)
        .unwrap_or(false);

    let (mode_label, active_mode_key) = match (internal_active, external_active) {
        (true, false) => {
            if let Some(ref ext) = external_name {
                (format!("Laptop ({} siap)", ext), "laptop".to_string())
            } else {
                let res = outputs
                    .iter()
                    .find(|o| o.name == internal_name)
                    .and_then(|o| o.resolution.clone())
                    .unwrap_or_else(|| "Single".to_string());
                (format!("Laptop • {}", res), "laptop".to_string())
            }
        }
        (false, true) => (
            format!(
                "Proyektor ({})",
                external_name.as_deref().unwrap_or("External")
            ),
            "external".to_string(),
        ),
        (true, true) => {
            let int_off = outputs
                .iter()
                .find(|o| o.name == internal_name)
                .and_then(|o| o.offset);
            let ext_off = external_name
                .as_ref()
                .and_then(|en| outputs.iter().find(|o| o.name == *en))
                .and_then(|o| o.offset);
            if int_off.is_some() && int_off == ext_off {
                ("Mirror • 2 Layar".to_string(), "mirror".to_string())
            } else {
                ("Extend • 2 Layar".to_string(), "extend".to_string())
            }
        }
        (false, false) => ("Laptop Saja".to_string(), "laptop".to_string()),
    };

    let autorandr_profiles = Command::new("autorandr")
        .arg("--list")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let has_arandr = Command::new("which")
        .arg("arandr")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    DisplayState {
        outputs,
        internal_name,
        external_name,
        mode_label,
        active_mode_key,
        autorandr_profiles,
        has_arandr,
    }
}

fn reapply_wallpaper() {
    if let Ok(home) = std::env::var("HOME") {
        let fehbg = format!("{}/.fehbg", home);
        if Path::new(&fehbg).exists() {
            let _ = Command::new("bash")
                .arg(&fehbg)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            return;
        }
        let fallback_wp = format!("{}/Downloads/walpaper.jpg", home);
        if Path::new(&fallback_wp).exists() {
            let _ = Command::new("feh")
                .args(["--bg-fill", &fallback_wp])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

pub fn apply_display_mode(mode: DisplayMode) -> Result<String, String> {
    let st = get_display_state();
    let internal = st.internal_name.clone();

    let mut args: Vec<String> = Vec::new();
    let msg: String;

    match mode {
        DisplayMode::LaptopOnly => {
            args.extend(["--output".into(), internal.clone(), "--auto".into(), "--primary".into()]);
            for o in &st.outputs {
                if o.name != internal {
                    args.extend(["--output".into(), o.name.clone(), "--off".into()]);
                }
            }
            msg = format!("Layar Laptop Saja ({})", internal);
        }
        DisplayMode::Mirror => {
            let Some(ext) = st.external_name else {
                return Err("Tidak ada proyektor / monitor eksternal yang terhubung".into());
            };
            args.extend([
                "--output".into(),
                internal.clone(),
                "--auto".into(),
                "--primary".into(),
                "--output".into(),
                ext.clone(),
                "--auto".into(),
                "--same-as".into(),
                internal.clone(),
            ]);
            msg = format!("Mirror / Duplikat ke {}", ext);
        }
        DisplayMode::ExtendRight => {
            let Some(ext) = st.external_name else {
                return Err("Tidak ada proyektor / monitor eksternal yang terhubung".into());
            };
            args.extend([
                "--output".into(),
                internal.clone(),
                "--auto".into(),
                "--primary".into(),
                "--output".into(),
                ext.clone(),
                "--auto".into(),
                "--right-of".into(),
                internal.clone(),
            ]);
            msg = format!("Extend ke Kanan ({})", ext);
        }
        DisplayMode::ExtendLeft => {
            let Some(ext) = st.external_name else {
                return Err("Tidak ada proyektor / monitor eksternal yang terhubung".into());
            };
            args.extend([
                "--output".into(),
                internal.clone(),
                "--auto".into(),
                "--primary".into(),
                "--output".into(),
                ext.clone(),
                "--auto".into(),
                "--left-of".into(),
                internal.clone(),
            ]);
            msg = format!("Extend ke Kiri ({})", ext);
        }
        DisplayMode::ExternalOnly => {
            let Some(ext) = st.external_name else {
                return Err("Tidak ada proyektor / monitor eksternal yang terhubung".into());
            };
            args.extend([
                "--output".into(),
                internal,
                "--off".into(),
                "--output".into(),
                ext.clone(),
                "--auto".into(),
                "--primary".into(),
            ]);
            msg = format!("Hanya Proyektor / Layar Eksternal ({})", ext);
        }
    }

    let out = Command::new("xrandr")
        .args(&args)
        .output()
        .map_err(|e| format!("Gagal menjalankan xrandr: {}", e))?;

    if !out.status.success() {
        return Err(format!(
            "xrandr gagal: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    reapply_wallpaper();
    window_ops::send_desktop_notification("Mode Layar", &msg, Some("video-display"));
    Ok(msg)
}

pub fn apply_autorandr_auto() -> Result<String, String> {
    let out = Command::new("autorandr")
        .arg("--change")
        .output()
        .map_err(|e| format!("autorandr gagal: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    reapply_wallpaper();
    Ok("Profil autorandr otomatis diterapkan".into())
}

pub fn apply_autorandr_profile(profile: &str) -> Result<String, String> {
    let out = Command::new("autorandr")
        .args(["--load", profile])
        .output()
        .map_err(|e| format!("autorandr gagal: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    reapply_wallpaper();
    let msg = format!("Profil '{}' diterapkan", profile);
    window_ops::send_desktop_notification("Mode Layar", &msg, Some("video-display"));
    Ok(msg)
}

pub fn open_arandr() {
    std::thread::spawn(|| {
        let _ = Command::new("arandr")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    });
}
