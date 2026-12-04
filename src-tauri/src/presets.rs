//! Curated cross-cutting **Presets** — pre-configured bundles that touch
//! lighting and keymap overrides in one move.
//!
//! A preset is an *additive* recipe by default: applying it patches the
//! current state, it doesn't wipe everything first. That way a user who
//! likes their custom keymap can still pull a Gaming-FPS lighting profile
//! without losing their work. The UI lets the user opt into each
//! component (lighting / keymap) per-preset.
//!
//! Adding new presets: add an entry to `library()`. Keep them safe
//! (no irreversible firmware writes) and keep them opinionated (a preset that does
//! nothing teaches the user nothing).

use ak820_protocol::commands::{
    keymap::KeyAction,
    lighting::{Direction, LightingConfig},
};
use serde::Serialize;

/// One curated preset bundle.
#[derive(Debug, Clone, Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    /// User-facing grouping in the picker UI.
    pub category: &'static str,
    /// Icon id (lucide name). The UI picks its icon from `category`.
    pub icon: &'static str,
    pub description: &'static str,

    /// If present, applied via `apply_lighting`.
    pub lighting: Option<LightingConfig>,
    /// Sparse base-layer keymap overrides — `(slot, action)` pairs.
    pub keymap_overrides: Vec<(u8, KeyAction)>,
    /// Sparse Fn-layer keymap overrides.
    pub fn_keymap_overrides: Vec<(u8, KeyAction)>,
}

/// Convenience: a single LightingConfig with the common defaults filled in.
fn lighting(mode: &'static str, color: &'static str, brightness: u8) -> LightingConfig {
    LightingConfig {
        mode: parse_mode(mode),
        color: color.into(),
        secondary: None,
        color_mode: 0,
        effect_mode_type: 0,
        brightness,
        speed: 3,
        direction: Direction::Left,
    }
}

fn parse_mode(name: &str) -> ak820_protocol::commands::lighting::Mode {
    ak820_protocol::commands::lighting::Mode::from_name(name)
        .unwrap_or(ak820_protocol::commands::lighting::Mode::Static)
}

/// Curated set. 10 entries today; trivially extendable.
pub fn library() -> Vec<Preset> {
    vec![
        // ===== Gaming =================================================
        Preset {
            id: "gaming-fps",
            name: "Juegos — FPS",
            category: "Gaming",
            icon: "crosshair",
            description: "Rojo fijo para concentrarse. Bloq Mayús vuelve a su función \
                 predeterminada para evitar pulsaciones accidentales.",
            lighting: Some(lighting("static", "FF0F0F", 5)),
            keymap_overrides: vec![
                // slot 48 = Caps Lock — neutralise to avoid mid-firefight grief
                (48, KeyAction::Default),
            ],
            fn_keymap_overrides: vec![],
        },
        Preset {
            id: "gaming-mmo",
            name: "Juegos — MMO",
            category: "Gaming",
            icon: "crosshair",
            description: "Magenta con respiración para ver la fila F con poca luz.",
            lighting: Some(lighting("breath", "FF00FF", 4)),
            keymap_overrides: vec![],
            fn_keymap_overrides: vec![],
        },
        // ===== Dev ====================================================
        Preset {
            id: "dev-linux",
            name: "Desarrollo — Terminal Linux",
            category: "Dev",
            icon: "terminal",
            description: "Blanco fijo con brillo bajo para sesiones nocturnas de terminal. \
                 Bloq Mayús pasa a ser Ctrl izquierdo (ergonomía al estilo Emacs).",
            lighting: Some(lighting("static", "FFFFFF", 2)),
            keymap_overrides: vec![
                // Caps Lock slot (48) → Left Ctrl (HID 224)
                (48, KeyAction::Keyboard { usage: 224 }),
            ],
            fn_keymap_overrides: vec![],
        },
        Preset {
            id: "dev-vibe-coder",
            name: "Desarrollo — Arcoíris",
            category: "Dev",
            icon: "terminal",
            description: "Animación de espectro arcoíris con brillo máximo.",
            lighting: Some(LightingConfig {
                mode: parse_mode("spectrum"),
                color: "FFFFFF".into(),
                secondary: None,
                color_mode: 1,
                effect_mode_type: 0,
                brightness: 5,
                speed: 4,
                direction: Direction::Right,
            }),
            keymap_overrides: vec![],
            fn_keymap_overrides: vec![],
        },
        Preset {
            id: "dev-white-hacker",
            name: "Desarrollo — Verde",
            category: "Dev",
            icon: "terminal",
            description: "Verde fijo con brillo medio. Bloq Mayús pasa a ser Esc \
                 para editores al estilo vi.",
            lighting: Some(lighting("static", "00FF40", 4)),
            keymap_overrides: vec![
                // Caps Lock (48) → Escape (HID 41)
                (48, KeyAction::Keyboard { usage: 41 }),
            ],
            fn_keymap_overrides: vec![],
        },
        // ===== Office =================================================
        Preset {
            id: "office-ms365",
            name: "Oficina — Azul",
            category: "Office",
            icon: "briefcase",
            description: "Azul fijo y tranquilo para jornadas largas.",
            lighting: Some(lighting("static", "0078D4", 3)),
            keymap_overrides: vec![],
            fn_keymap_overrides: vec![],
        },
        // ===== Creative ===============================================
        Preset {
            id: "music-production",
            name: "Producción musical",
            category: "Creative",
            icon: "music",
            description: "Arcoíris en flujo con brillo máximo.",
            lighting: Some(LightingConfig {
                mode: parse_mode("flowing"),
                color: "FFFFFF".into(),
                secondary: None,
                color_mode: 1,
                effect_mode_type: 0,
                brightness: 5,
                speed: 3,
                direction: Direction::Right,
            }),
            keymap_overrides: vec![],
            fn_keymap_overrides: vec![],
        },
        Preset {
            id: "writing-focus",
            name: "Escritura — Concentración",
            category: "Creative",
            icon: "music",
            description: "Iluminación apagada, sin distracciones.",
            lighting: Some(lighting("off", "000000", 0)),
            keymap_overrides: vec![],
            fn_keymap_overrides: vec![],
        },
        // ===== Lifestyle ==============================================
        Preset {
            id: "streaming",
            name: "Transmisión",
            category: "Lifestyle",
            icon: "radio",
            description: "Rojo pulsante: recuerde que está en directo.",
            lighting: Some(LightingConfig {
                mode: parse_mode("pulsating"),
                color: "FF0000".into(),
                secondary: None,
                color_mode: 0,
                effect_mode_type: 0,
                brightness: 5,
                speed: 2,
                direction: Direction::Left,
            }),
            keymap_overrides: vec![],
            fn_keymap_overrides: vec![],
        },
        Preset {
            id: "travel-battery-saver",
            name: "Viaje — Ahorro de batería",
            category: "Lifestyle",
            icon: "radio",
            description: "Iluminación apagada para estirar la batería en viajes largos.",
            lighting: Some(lighting("off", "000000", 0)),
            keymap_overrides: vec![],
            fn_keymap_overrides: vec![],
        },
    ]
}

/// Resolve a preset by id.
pub fn find(id: &str) -> Option<Preset> {
    library().into_iter().find(|p| p.id == id)
}
