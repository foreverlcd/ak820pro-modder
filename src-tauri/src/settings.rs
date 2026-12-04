//! App settings the Rust side needs before (or without) a webview: whether
//! closing the window keeps the tray running, and the last few lighting
//! configurations for the tray's quick menu. Stored as JSON in
//! `$XDG_CONFIG_HOME/ak820pro-modder/settings.json`. The UI theme lives in
//! the webview's localStorage (see `src/theme.ts`): it is only needed
//! where there is a webview, and reading it there avoids a flash at start.

use ak820_protocol::commands::lighting::{LightingConfig, Mode};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Closing the window leaves the app running in the tray.
    pub close_to_tray: bool,
    /// Most recent first, at most [`MAX_RECENT`], no duplicates.
    pub recent_lighting: Vec<LightingConfig>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            recent_lighting: Vec::new(),
        }
    }
}

/// `$XDG_CONFIG_HOME`, else `~/.config`.
pub fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

pub fn default_path() -> Option<PathBuf> {
    Some(config_home()?.join(crate::APP_ID).join("settings.json"))
}

/// Missing or unreadable settings fall back to the defaults.
pub fn load_from(path: &Path) -> AppSettings {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Write via a temporary file and rename, so a crash never leaves half a file.
pub fn save_to(path: &Path, settings: &AppSettings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    std::fs::rename(&tmp, path)
}

fn same(a: &LightingConfig, b: &LightingConfig) -> bool {
    serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

/// Remember `config` as the most recent lighting. "Off" is not stored: the
/// tray always offers it.
pub fn push_recent(list: &mut Vec<LightingConfig>, config: &LightingConfig) {
    if config.mode == Mode::Off {
        return;
    }
    list.retain(|c| !same(c, config));
    list.insert(0, config.clone());
    list.truncate(MAX_RECENT);
}

pub fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Off => "Apagado",
        Mode::Static => "Fijo",
        Mode::SingleOn => "Tecla encendida",
        Mode::SingleOff => "Tecla apagada",
        Mode::Glittering => "Destellos",
        Mode::Falling => "Lluvia",
        Mode::Colourful => "Multicolor",
        Mode::Breath => "Respiración",
        Mode::Spectrum => "Espectro",
        Mode::Outward => "Expansión",
        Mode::Scrolling => "Desplazamiento",
        Mode::Rolling => "Rodillo",
        Mode::Rotating => "Rotación",
        Mode::Explode => "Explosión",
        Mode::Launch => "Lanzamiento",
        Mode::Ripples => "Ondas",
        Mode::Flowing => "Flujo",
        Mode::Pulsating => "Pulso",
        Mode::Tilt => "Inclinación",
        Mode::Shuttle => "Lanzadera",
        Mode::Custom => "Por tecla",
    }
}

/// Short menu label, e.g. "Fijo · #FF0F0F · brillo 5/5".
pub fn lighting_label(config: &LightingConfig) -> String {
    let colour = if config.color_mode != 0 {
        "arcoíris".to_string()
    } else {
        format!(
            "#{}",
            config.color.trim_start_matches('#').to_ascii_uppercase()
        )
    };
    if config.mode == Mode::Custom {
        return format!(
            "{} · brillo {}/5",
            mode_label(config.mode),
            config.brightness
        );
    }
    format!(
        "{} · {} · brillo {}/5",
        mode_label(config.mode),
        colour,
        config.brightness
    )
}

pub fn off_config() -> LightingConfig {
    LightingConfig {
        mode: Mode::Off,
        color: "000000".into(),
        secondary: None,
        color_mode: 0,
        effect_mode_type: 0,
        brightness: 0,
        speed: 0,
        direction: ak820_protocol::commands::lighting::Direction::Left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ak820_protocol::commands::lighting::Direction;

    fn cfg(mode: Mode, color: &str) -> LightingConfig {
        LightingConfig {
            mode,
            color: color.into(),
            secondary: None,
            color_mode: 0,
            effect_mode_type: 0,
            brightness: 5,
            speed: 3,
            direction: Direction::Left,
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ak820-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_or_corrupt_file_gives_defaults() {
        let dir = temp_dir("missing");
        let path = dir.join("settings.json");
        let s = load_from(&path);
        assert!(s.close_to_tray);
        assert!(s.recent_lighting.is_empty());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "{not json").unwrap();
        assert!(load_from(&path).close_to_tray);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_then_load_round_trips_and_fills_new_fields() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("nested").join("settings.json");
        let mut s = AppSettings {
            close_to_tray: false,
            ..Default::default()
        };
        push_recent(&mut s.recent_lighting, &cfg(Mode::Static, "FF0000"));
        save_to(&path, &s).unwrap();
        let back = load_from(&path);
        assert!(!back.close_to_tray);
        assert_eq!(back.recent_lighting.len(), 1);
        // An older file without `recent_lighting` still loads.
        std::fs::write(&path, r#"{"close_to_tray": false}"#).unwrap();
        let old = load_from(&path);
        assert!(!old.close_to_tray && old.recent_lighting.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recent_list_is_mru_deduplicated_and_bounded() {
        let mut list = Vec::new();
        for c in ["FF0000", "00FF00", "0000FF", "FFFFFF", "123456"] {
            push_recent(&mut list, &cfg(Mode::Static, c));
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0].color, "123456");
        push_recent(&mut list, &cfg(Mode::Static, "0000FF"));
        assert_eq!(list[0].color, "0000FF");
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list.iter().filter(|c| c.color == "0000FF").count(), 1);
        push_recent(&mut list, &off_config());
        assert_eq!(list[0].color, "0000FF");
    }

    #[test]
    fn labels_are_spanish_and_compact() {
        assert_eq!(
            lighting_label(&cfg(Mode::Static, "ff0f0f")),
            "Fijo · #FF0F0F · brillo 5/5"
        );
        let mut rainbow = cfg(Mode::Spectrum, "FFFFFF");
        rainbow.color_mode = 1;
        assert_eq!(lighting_label(&rainbow), "Espectro · arcoíris · brillo 5/5");
    }
}
