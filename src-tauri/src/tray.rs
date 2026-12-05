//! Tray icon as a native StatusNotifierItem (what Plasma's system tray
//! speaks) via `ksni`, rather than Tauri's libappindicator tray: no extra
//! GTK menu library, and the tooltip works (libappindicator has none).
//!
//! The tray keeps running when the window is closed; the window (and its
//! WebKit processes) is destroyed then, and rebuilt on "Abrir".

use std::sync::{Arc, Mutex};

use ak820_protocol::commands::lighting::LightingConfig;
use ksni::TrayMethods;
use tauri::{AppHandle, Manager};

use crate::clock_sync::{self, ClockState, Link, Reason};
use crate::settings;

pub struct AppTray {
    app: AppHandle,
    link: Link,
    clock: clock_sync::ClockStatus,
    recent: Vec<LightingConfig>,
    icon: Vec<ksni::Icon>,
}

/// The running tray, if the desktop has a StatusNotifierWatcher.
#[derive(Default)]
pub struct TrayState(Mutex<Option<ksni::Handle<AppTray>>>);

impl TrayState {
    pub fn is_active(&self) -> bool {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|h| !h.is_closed())
    }
}

/// The Ajazz logo without background (tray-*.png), embedded so the tray needs no installed
/// icon theme entry; the red outline reads well on a dark panel.
fn icon_pixmaps() -> Vec<ksni::Icon> {
    [
        &include_bytes!("../icons/tray-32.png")[..],
        &include_bytes!("../icons/tray-128.png")[..],
    ]
    .iter()
    .filter_map(|bytes| image::load_from_memory(bytes).ok())
    .map(|img| {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        // StatusNotifierItem wants ARGB32 in network byte order.
        let data = rgba
            .pixels()
            .flat_map(|p| [p[3], p[0], p[1], p[2]])
            .collect();
        ksni::Icon {
            width: width as i32,
            height: height as i32,
            data,
        }
    })
    .collect()
}

/// Tooltip text, kept separate for testing.
pub fn tooltip_text(link: Link, clock: &clock_sync::ClockStatus) -> String {
    let mut lines = vec![link.label().to_string()];
    match (&clock.last_ok_local, &clock.last_error) {
        (_, Some(err)) => lines.push(format!("Hora no sincronizada: {err}")),
        (Some(t), None) => lines.push(format!("Hora sincronizada a las {t}")),
        (None, None) if clock.last_any_unix.is_some() => {
            lines.push("Hora sincronizada al conectar".into())
        }
        (None, None) => {}
    }
    lines.join("\n")
}

impl ksni::Tray for AppTray {
    fn id(&self) -> String {
        crate::APP_ID.into()
    }

    fn title(&self) -> String {
        crate::APP_DISPLAY_NAME.into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icon.clone()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            icon_pixmap: self.icon.clone(),
            title: "AK820 Pro".into(),
            description: tooltip_text(self.link, &self.clock),
            ..Default::default()
        }
    }

    /// Left click opens the window.
    fn activate(&mut self, _x: i32, _y: i32) {
        crate::show_main_window(&self.app);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let lights = self.link.can_set_lighting();

        let mut lighting: Vec<ksni::MenuItem<Self>> = Vec::new();
        if !lights {
            lighting.push(
                StandardItem {
                    label: "Conecte el teclado por cable o con el receptor 2.4G".into(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        }
        for config in &self.recent {
            let config = config.clone();
            lighting.push(
                StandardItem {
                    label: settings::lighting_label(&config).replace('_', "__"),
                    enabled: lights,
                    activate: Box::new(move |tray: &mut Self| {
                        apply_lighting(tray.app.clone(), config.clone())
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }
        if !self.recent.is_empty() {
            lighting.push(MenuItem::Separator);
        }
        lighting.push(
            StandardItem {
                label: "Apagar iluminación".into(),
                enabled: lights,
                activate: Box::new(|tray: &mut Self| {
                    apply_lighting(tray.app.clone(), settings::off_config())
                }),
                ..Default::default()
            }
            .into(),
        );

        vec![
            StandardItem {
                label: "Abrir AK820 Pro Modder".into(),
                icon_name: "window-new".into(),
                activate: Box::new(|tray: &mut Self| crate::show_main_window(&tray.app)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            SubMenu {
                label: "Iluminación".into(),
                icon_name: "brightness-high".into(),
                submenu: lighting,
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Sincronizar hora ahora".into(),
                icon_name: "chronometer".into(),
                enabled: self.link.can_set_clock(),
                activate: Box::new(|tray: &mut Self| {
                    let app = tray.app.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(e) = clock_sync::sync_now(&app, Reason::Manual).await {
                            tracing::warn!(?e, "clock sync from the tray failed");
                        }
                    });
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Salir".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|tray: &mut Self| tray.app.exit(0)),
                ..Default::default()
            }
            .into(),
        ]
    }

    /// Plasma restarted or has no tray: keep the service; it re-registers.
    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        true
    }
}

fn apply_lighting(app: AppHandle, config: LightingConfig) {
    tauri::async_runtime::spawn(async move {
        if let Err(e) = crate::apply_lighting_config(&app, config).await {
            tracing::warn!(?e, "lighting from the tray failed");
        }
    });
}

/// Start the tray. Returns false when there is no tray to show it in.
pub async fn start(app: &AppHandle) -> bool {
    let recent = app
        .state::<Arc<crate::SettingsState>>()
        .get()
        .recent_lighting;
    let tray = AppTray {
        app: app.clone(),
        link: clock_sync::scan_link(),
        clock: app.state::<Arc<ClockState>>().snapshot(),
        recent,
        icon: icon_pixmaps(),
    };
    match tray.spawn().await {
        Ok(handle) => {
            *app.state::<Arc<TrayState>>().0.lock().unwrap() = Some(handle);
            spawn_link_watch(app.clone());
            true
        }
        Err(e) => {
            tracing::warn!(?e, "no system tray available");
            false
        }
    }
}

/// Re-read link, clock status and recent lighting into the tray.
pub fn refresh(app: &AppHandle) {
    let Some(handle) = app.state::<Arc<TrayState>>().0.lock().unwrap().clone() else {
        return;
    };
    let link = clock_sync::scan_link();
    let clock = app.state::<Arc<ClockState>>().snapshot();
    let recent = app
        .state::<Arc<crate::SettingsState>>()
        .get()
        .recent_lighting;
    tauri::async_runtime::spawn(async move {
        handle
            .update(move |tray| {
                tray.link = link;
                tray.clock = clock;
                tray.recent = recent;
            })
            .await;
    });
}

/// Poll the attachment (sysfs only, no device I/O) so the tooltip and the
/// menu follow plug/unplug.
fn spawn_link_watch(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last = clock_sync::scan_link();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let link = clock_sync::scan_link();
            if link != last {
                last = link;
                refresh(&app);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icons_decode() {
        let icons = icon_pixmaps();
        assert_eq!(icons.len(), 2);
        assert_eq!((icons[0].width, icons[0].height), (32, 32));
        assert_eq!(icons[0].data.len(), 32 * 32 * 4);
    }

    #[test]
    fn tooltip_reports_link_and_last_sync() {
        let mut clock = clock_sync::ClockStatus::default();
        assert_eq!(tooltip_text(Link::None, &clock), "Teclado no conectado");
        clock.last_any_unix = Some(1);
        assert_eq!(
            tooltip_text(Link::Receiver, &clock),
            "Conectado por el receptor 2.4G\nHora sincronizada al conectar"
        );
        clock.last_ok_local = Some("14:03".into());
        assert_eq!(
            tooltip_text(Link::Cable, &clock),
            "Conectado por cable\nHora sincronizada a las 14:03"
        );
        clock.last_error = Some("Teclado no conectado".into());
        assert!(tooltip_text(Link::None, &clock)
            .ends_with("Hora no sincronizada: Teclado no conectado"));
    }
}
