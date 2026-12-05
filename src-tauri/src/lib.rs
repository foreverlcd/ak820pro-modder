use ak820_protocol::{
    commands::clock::TftDateTime,
    commands::keymap::Keymap,
    commands::lighting::{Direction, LightingConfig, Mode},
    commands::macros::{Macro, MACRO_BYTE_LIMIT, MACRO_SLOT_COUNT, MAX_ACTIONS_PER_MACRO},
    commands::per_key_rgb::CustomLedMap,
    commands::system::{DeviceInfoReport, GameMode, SleepPreset, SLEEP_PRESETS},
    commands::tft::{TftAnimation, TftUploadReport},
    commands::tft_image::{self, FitMode},
    commands::tft_presets::{self, TftPresetInfo},
    receiver::Route,
    Connection, DeviceInfo,
};
use serde::Serialize;
use tauri::{Manager, State};
use tokio::sync::Mutex;
use tracing_subscriber::EnvFilter;

/// User-visible name of this build (window title, About dialog).
pub const APP_DISPLAY_NAME: &str = "AK820 Pro Modder (Arch)";

/// Wayland app_id / X11 WM_CLASS. Must match the desktop file's basename and
/// its `StartupWMClass` (packaging/arch/ak820pro-modder.desktop).
pub const APP_ID: &str = "ak820pro-modder";

mod autostart;
mod clock_sync;
mod presets;
mod settings;
mod tft_io;
mod tft_memory;
mod tray;
use clock_sync::{ClockState, ClockStatus, Link, Reason};
use presets::Preset;
use settings::AppSettings;
use std::sync::Arc;
use tft_memory::TftMemory;
use tray::TrayState;

/// Settings shared by the commands, the tray and the exit handler.
pub struct SettingsState {
    path: Option<std::path::PathBuf>,
    inner: std::sync::Mutex<AppSettings>,
}

impl SettingsState {
    fn load() -> Self {
        let path = settings::default_path();
        let inner = path.as_deref().map(settings::load_from).unwrap_or_default();
        Self {
            path,
            inner: std::sync::Mutex::new(inner),
        }
    }

    pub fn get(&self) -> AppSettings {
        self.inner.lock().unwrap().clone()
    }

    /// Change and persist. A failed write is logged; the change still
    /// holds for this session.
    pub fn update(&self, f: impl FnOnce(&mut AppSettings)) {
        let mut guard = self.inner.lock().unwrap();
        f(&mut guard);
        if let Some(path) = &self.path {
            if let Err(e) = settings::save_to(path, &guard) {
                tracing::warn!(?e, "could not save settings");
            }
        }
    }
}

#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", content = "message")]
pub enum AppError {
    #[error("protocol error: {0}")]
    Protocol(String),
}

impl From<ak820_protocol::Error> for AppError {
    fn from(value: ak820_protocol::Error) -> Self {
        AppError::Protocol(value.to_string())
    }
}

/// Holds a single open control connection across calls so we don't
/// re-enumerate and re-open the HID device on every UI tick.
///
/// **Why `tokio::sync::Mutex`** (not `std::sync::Mutex`):
/// HID I/O is synchronous and can block for tens of milliseconds per call.
/// With a `std` mutex, an awaiting Tauri command parks its tokio worker
/// thread; under modest concurrency that exhausts the worker pool and the
/// webview freezes (upstream hit this on the System, Macros, and Keymap views).
/// The tokio mutex suspends only the awaiting *task*, leaving the worker
/// free for unrelated commands (probe polling, frontend rendering callbacks,
/// etc.). All HID-touching commands are now `async fn` and acquire this
/// mutex via `.lock().await`.
#[derive(Default)]
pub struct ConnState(Mutex<Option<Connection>>);

impl ConnState {
    /// Acquire the connection slot, run a synchronous closure that may touch
    /// HID, and release the lock. Wraps `tokio::sync::Mutex::lock().await`
    /// so callers don't repeat the boilerplate. The closure itself stays
    /// sync because the underlying `hidapi` I/O is blocking — that's
    /// acceptable because we hold the mutex for short bursts and the
    /// concurrent runtime can still progress other tasks.
    ///
    /// **Auto-reconnect**: if a *cached* `Connection` returns a stale-handle
    /// error (device unplugged, USB sleep, hidapi handle invalidated), the
    /// slot is cleared and the closure runs once more. The retry re-enters
    /// `ensure_open()`, which re-enumerates and re-opens the HID device —
    /// so the first action after a re-plug succeeds transparently without
    /// the user having to click Refresh twice.
    ///
    /// We require `FnMut` (not `FnOnce`) for this. All current call sites
    /// borrow their inputs (`&keymap`, `&map`, etc.) rather than consuming
    /// them, so the closure can be called twice without lifetime issues.
    async fn with<R, F>(&self, mut f: F) -> Result<R, AppError>
    where
        F: FnMut(&mut Option<Connection>) -> Result<R, AppError>,
    {
        let mut guard = self.0.lock().await;
        let had_cached_conn = guard.is_some();
        match f(&mut guard) {
            Ok(v) => Ok(v),
            Err(err) if had_cached_conn && is_stale_handle_error(&err) => {
                // The cached HID handle is no good. Drop it and retry once
                // with a fresh open — covers unplug/replug and suspend
                // wake-up where hidapi returns "Device is disconnected".
                tracing::info!(?err, "stale HID handle, clearing slot and retrying once");
                *guard = None;
                f(&mut guard)
            }
            Err(err) => Err(err),
        }
    }
}

/// Pattern-match on the stringified error to decide whether the cached HID
/// handle is suspect. Errors raised by `Connection::open_control()` itself
/// (i.e. when the slot was already empty) shouldn't trigger a retry — the
/// caller in [`ConnState::with`] gates this with `had_cached_conn`.
fn is_stale_handle_error(err: &AppError) -> bool {
    let AppError::Protocol(msg) = err;
    // hidapi wraps platform errors with a "HID error: …" prefix, the body
    // typically mentions "disconnected" or "Device not found" depending
    // on which call (read / write / re-enumeration) tripped first.
    msg.contains("disconnected") || msg.contains("Device not found") || msg.contains("HID error")
}

pub(crate) fn ensure_open(slot: &mut Option<Connection>) -> Result<&Connection, AppError> {
    if slot.is_none() {
        *slot = Some(Connection::open_control()?);
    }
    Ok(slot.as_ref().unwrap())
}

const NOT_CONNECTED: &str = "Teclado no conectado: conéctelo por cable USB o con el receptor 2.4G";

/// Run `cable` on the control connection when the keyboard is attached by
/// cable, else `receiver` through the 2.4 GHz receiver. The cable wins
/// when both are there (it carries everything). A cached cable handle that
/// went stale is dropped by [`ConnState::with`], which then routes again.
async fn on_link<R>(
    state: &ConnState,
    mut cable: impl FnMut(&Connection) -> Result<R, AppError>,
    mut receiver: impl FnMut() -> Result<R, AppError>,
) -> Result<(R, Route), AppError> {
    state
        .with(|slot| {
            if slot.is_none() {
                match ak820_protocol::receiver::current_route()? {
                    Some(Route::Cable) => {}
                    Some(Route::Receiver) => return Ok((receiver()?, Route::Receiver)),
                    None => return Err(AppError::Protocol(NOT_CONNECTED.into())),
                }
            }
            Ok((cable(ensure_open(slot)?)?, Route::Cable))
        })
        .await
}

#[tauri::command]
fn get_capabilities() -> Result<ak820_protocol::capabilities::DeviceCapabilities, AppError> {
    use ak820_protocol::capabilities::DeviceCapabilities;
    let candidates = ak820_protocol::enumerate()?;
    if let Some(device) = ak820_protocol::select_control(&candidates) {
        return Ok(DeviceCapabilities::for_protocol(device.protocol));
    }
    if ak820_protocol::receiver::present()? {
        return Ok(DeviceCapabilities::for_receiver());
    }
    Err(AppError::Protocol(NOT_CONNECTED.into()))
}

#[derive(Serialize)]
struct LegacyStatus {
    link: Route,
    /// The cable control endpoint; absent over the receiver.
    device: Option<DeviceInfo>,
    battery: ak820_protocol::legacy::BatteryStatus,
}

#[tauri::command]
async fn get_legacy_status(state: State<'_, Arc<ConnState>>) -> Result<LegacyStatus, AppError> {
    let (status, _) = on_link(
        &state,
        |connection| {
            Ok(LegacyStatus {
                link: Route::Cable,
                device: Some(connection.info().clone()),
                battery: connection.get_legacy_battery()?,
            })
        },
        || {
            // A sleeping keyboard is no error here: the level is just unknown.
            let percent = ak820_protocol::receiver::battery().unwrap_or_else(|e| {
                tracing::info!(?e, "no battery level from the receiver");
                None
            });
            Ok(LegacyStatus {
                link: Route::Receiver,
                device: None,
                battery: ak820_protocol::legacy::BatteryStatus {
                    percent,
                    wired_full: false,
                },
            })
        },
    )
    .await?;
    Ok(status)
}

#[tauri::command]
async fn set_legacy_sleep(state: State<'_, Arc<ConnState>>, minutes: u8) -> Result<(), AppError> {
    on_link(
        &state,
        |connection| Ok(connection.set_legacy_sleep(minutes)?),
        || Ok(ak820_protocol::receiver::set_sleep(minutes)?),
    )
    .await?;
    Ok(())
}

/// Set the keyboard clock (over the cable, or the 2.4 GHz receiver).
#[tauri::command]
async fn sync_legacy_clock(app: tauri::AppHandle) -> Result<(), AppError> {
    clock_sync::sync_now(&app, Reason::Manual).await.map(|_| ())
}

#[tauri::command]
fn list_devices() -> Result<Vec<DeviceInfo>, AppError> {
    Ok(ak820_protocol::enumerate()?)
}

/// Read-only liveness probe. Crucially does NOT touch the cached HID handle
/// in `ConnState` — enumeration is cheap, and locking the mutex from a polling
/// loop would block view-level operations (lighting set / system reads).
/// Uses the same endpoint selection as `Connection::open_control`, so
/// "connected" always refers to the interface the next command will open.
#[tauri::command]
fn probe_device() -> Result<ProbeView, AppError> {
    let candidates = ak820_protocol::enumerate()?;
    if let Some(d) = ak820_protocol::select_control(&candidates) {
        return Ok(ProbeView {
            connected: true,
            interface: d.interface,
            product: d.product.clone(),
            firmware_version: None,
            link: Some(Route::Cable),
        });
    }
    Ok(if ak820_protocol::receiver::present()? {
        ProbeView {
            connected: true,
            interface: ak820_protocol::receiver::RECEIVER_INTERFACE,
            product: Some("AK820 Pro".into()),
            firmware_version: None,
            link: Some(Route::Receiver),
        }
    } else {
        ProbeView {
            connected: false,
            interface: -1,
            product: None,
            firmware_version: None,
            link: None,
        }
    })
}

/// `ProbeReport` plus how the keyboard is attached.
#[derive(Serialize)]
struct ProbeView {
    connected: bool,
    interface: i32,
    product: Option<String>,
    firmware_version: Option<String>,
    link: Option<Route>,
}

#[tauri::command]
async fn close_device(state: State<'_, Arc<ConnState>>) -> Result<(), AppError> {
    state
        .with(|slot| {
            slot.take();
            Ok(())
        })
        .await
}

#[derive(Serialize)]
struct LightingModeInfo {
    name: &'static str,
    supports_direction: bool,
    directions: Vec<&'static str>,
}

#[tauri::command]
fn list_lighting_modes() -> Vec<LightingModeInfo> {
    Mode::ALL
        .iter()
        .map(|m| {
            let dirs = m.supported_directions();
            LightingModeInfo {
                name: m.name(),
                supports_direction: !dirs.is_empty(),
                directions: dirs.iter().map(direction_name).collect(),
            }
        })
        .collect()
}

#[tauri::command]
async fn get_device_info(state: State<'_, Arc<ConnState>>) -> Result<DeviceInfoReport, AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            Ok(conn.get_device_info()?)
        })
        .await
}

#[tauri::command]
async fn get_game_mode(state: State<'_, Arc<ConnState>>) -> Result<GameMode, AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            Ok(conn.get_game_mode()?)
        })
        .await
}

#[tauri::command]
async fn set_game_mode(
    state: State<'_, Arc<ConnState>>,
    memory: State<'_, Arc<TftMemory>>,
    mode: GameMode,
) -> Result<(), AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            conn.set_game_mode(&mode)?;
            Ok(())
        })
        .await?;
    restore_tft_quietly(memory.inner());
    Ok(())
}

#[tauri::command]
fn list_sleep_presets() -> Vec<SleepPreset> {
    SLEEP_PRESETS.to_vec()
}

#[tauri::command]
async fn get_keymap(state: State<'_, Arc<ConnState>>) -> Result<Keymap, AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            Ok(conn.get_keymap()?)
        })
        .await
}

#[tauri::command]
async fn get_fn_keymap(state: State<'_, Arc<ConnState>>) -> Result<Keymap, AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            Ok(conn.get_fn_keymap()?)
        })
        .await
}

/// Read the firmware's factory-default base-layer keymap without touching
/// the user's current state. The UI uses this to stage a reset that the
/// user reviews before pressing Save.
#[tauri::command]
async fn get_default_keymap(state: State<'_, Arc<ConnState>>) -> Result<Keymap, AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            Ok(conn.get_default_keymap()?)
        })
        .await
}

#[tauri::command]
async fn get_default_fn_keymap(state: State<'_, Arc<ConnState>>) -> Result<Keymap, AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            Ok(conn.get_default_fn_keymap()?)
        })
        .await
}

#[tauri::command]
async fn set_keymap(
    state: State<'_, Arc<ConnState>>,
    memory: State<'_, Arc<TftMemory>>,
    keymap: Keymap,
) -> Result<(), AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            conn.set_keymap(&keymap)?;
            Ok(())
        })
        .await?;
    restore_tft_quietly(memory.inner());
    Ok(())
}

#[tauri::command]
async fn set_fn_keymap(
    state: State<'_, Arc<ConnState>>,
    memory: State<'_, Arc<TftMemory>>,
    keymap: Keymap,
) -> Result<(), AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            conn.set_fn_keymap(&keymap)?;
            Ok(())
        })
        .await?;
    restore_tft_quietly(memory.inner());
    Ok(())
}

#[tauri::command]
async fn get_macros(state: State<'_, Arc<ConnState>>) -> Result<Vec<Macro>, AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            Ok(conn.get_macros()?)
        })
        .await
}

#[tauri::command]
async fn set_macros(
    state: State<'_, Arc<ConnState>>,
    memory: State<'_, Arc<TftMemory>>,
    macros: Vec<Macro>,
) -> Result<(), AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            conn.set_macros(&macros)?;
            Ok(())
        })
        .await?;
    restore_tft_quietly(memory.inner());
    Ok(())
}

#[tauri::command]
async fn get_custom_led(state: State<'_, Arc<ConnState>>) -> Result<CustomLedMap, AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            // Family B has no colour-bank read-back; the editor starts black.
            if conn.info().protocol == ak820_protocol::device::DeviceProtocol::LegacyFeature {
                return Ok(CustomLedMap::default());
            }
            Ok(conn.get_custom_led()?)
        })
        .await
}

#[tauri::command]
async fn set_custom_led(
    state: State<'_, Arc<ConnState>>,
    memory: State<'_, Arc<TftMemory>>,
    map: CustomLedMap,
) -> Result<(), AppError> {
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            conn.set_custom_led(&map)?;
            Ok(())
        })
        .await?;
    restore_tft_quietly(memory.inner());
    Ok(())
}

#[derive(Serialize)]
struct MacroLimits {
    slot_count: usize,
    byte_limit: usize,
    max_actions_per_macro: usize,
}

#[tauri::command]
fn macro_limits() -> MacroLimits {
    MacroLimits {
        slot_count: MACRO_SLOT_COUNT,
        byte_limit: MACRO_BYTE_LIMIT,
        max_actions_per_macro: MAX_ACTIONS_PER_MACRO,
    }
}

/// Curated cross-cutting presets (lighting + keymap overrides) for common
/// use-cases. Returns every preset with its full payload
/// so the UI can render a preview without an extra round-trip.
#[tauri::command]
fn list_presets() -> Vec<Preset> {
    presets::library()
}

/// Which parts of a preset to apply. Lets the user pick — e.g. take only
/// the lighting from "Gaming FPS" but keep their custom keymap.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ApplyPresetOptions {
    pub lighting: bool,
    pub keymap: bool,
    pub fn_keymap: bool,
}

/// Result of an apply — what actually happened, surfaced to the UI.
#[derive(Debug, Clone, Serialize, Default)]
pub struct ApplyPresetReport {
    pub lighting_applied: bool,
    pub keymap_slots_changed: usize,
    pub fn_keymap_slots_changed: usize,
    pub warnings: Vec<String>,
}

#[tauri::command]
async fn apply_preset(
    app: tauri::AppHandle,
    state: State<'_, Arc<ConnState>>,
    memory: State<'_, Arc<TftMemory>>,
    id: String,
    options: ApplyPresetOptions,
) -> Result<ApplyPresetReport, AppError> {
    let preset =
        presets::find(&id).ok_or_else(|| AppError::Protocol(format!("preset '{id}' not found")))?;
    let keymap = options.keymap && !preset.keymap_overrides.is_empty();
    let fn_keymap = options.fn_keymap && !preset.fn_keymap_overrides.is_empty();
    // Key overrides are refused up front on boards without onboard remapping.
    if keymap || fn_keymap {
        let capabilities = get_capabilities()?;
        if capabilities.link == Route::Receiver {
            return Err(AppError::Protocol(
                "La reasignación de teclas está disponible solo con cable USB; no se envió ningún cambio"
                    .into(),
            ));
        }
        if (keymap && !capabilities.keymap) || (fn_keymap && !capabilities.fn_keymap) {
            return Err(AppError::Protocol(
                "Onboard key remapping is not decoded for this firmware; no preset changes were sent"
                    .into(),
            ));
        }
    }
    let mut report = ApplyPresetReport::default();
    let mut via_receiver = false;

    // 1. Lighting — single SET_LED_EFFECT write, optional. Over the cable,
    // else through the 2.4 GHz receiver.
    if options.lighting {
        if let Some(cfg) = preset.lighting.as_ref() {
            let cfg = cfg.clone();
            via_receiver = send_lighting(&state, &cfg).await? == Route::Receiver;
            remember_lighting(&app, &cfg);
            report.lighting_applied = true;
        }
    }

    // 2. Base-layer keymap overrides — read-modify-write the existing
    // 128-slot keymap so unchanged slots stay untouched.
    if options.keymap && !preset.keymap_overrides.is_empty() {
        let overrides = preset.keymap_overrides.clone();
        let changed = state
            .with(|slot| {
                let conn = ensure_open(slot)?;
                let mut km = conn.get_keymap()?;
                let mut changed = 0usize;
                for (s, action) in &overrides {
                    let i = *s as usize;
                    if i < km.slots.len() && km.slots[i] != *action {
                        km.slots[i] = action.clone();
                        changed += 1;
                    }
                }
                if changed > 0 {
                    conn.set_keymap(&km)?;
                }
                Ok(changed)
            })
            .await?;
        report.keymap_slots_changed = changed;
    }

    // 3. Fn-layer keymap overrides.
    if options.fn_keymap && !preset.fn_keymap_overrides.is_empty() {
        let overrides = preset.fn_keymap_overrides.clone();
        let changed = state
            .with(|slot| {
                let conn = ensure_open(slot)?;
                let mut km = conn.get_fn_keymap()?;
                let mut changed = 0usize;
                for (s, action) in &overrides {
                    let i = *s as usize;
                    if i < km.slots.len() && km.slots[i] != *action {
                        km.slots[i] = action.clone();
                        changed += 1;
                    }
                }
                if changed > 0 {
                    conn.set_fn_keymap(&km)?;
                }
                Ok(changed)
            })
            .await?;
        report.fn_keymap_slots_changed = changed;
    }

    // Cross-cutting presets potentially touch lighting + keymap +
    // macros, any of which the firmware may treat as TFT-resetting.
    // The restore is cheap when memory is empty. The receiver can't reach
    // the screen, so there's nothing to restore after a receiver write.
    if !via_receiver {
        restore_tft_quietly(memory.inner());
    }

    Ok(report)
}

/// Drop any cached HID handle so the next call has to re-enumerate and re-open
/// the device. The UI exposes this as the manual "Reconnect" action and we
/// also use it internally when the keyboard goes away (unplug, sleep, etc.).
#[tauri::command]
async fn force_reconnect(state: State<'_, Arc<ConnState>>) -> Result<(), AppError> {
    state
        .with(|slot| {
            slot.take();
            Ok(())
        })
        .await
}

/// SET_LED_EFFECT is observed (and confirmed against the AJAZZ web driver)
/// to reset the TFT to its factory animation, so `apply_lighting_config`
/// re-applies what the user last asked the TFT to show.
#[tauri::command]
async fn apply_lighting(app: tauri::AppHandle, config: LightingConfig) -> Result<(), AppError> {
    apply_lighting_config(&app, config).await
}

/// Schedule a re-apply of the last user-requested TFT content. Free no-op
/// when the memory is empty (the common case for users who never touch
/// the TFT). Debounced and fire-and-forget: the caller's command returns
/// right away and a burst of commands costs one upload. See
/// `tft_memory.rs`.
fn restore_tft_quietly(memory: &Arc<TftMemory>) {
    memory.schedule_restore();
}

fn direction_name(d: &Direction) -> &'static str {
    match d {
        Direction::Left => "left",
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::Right => "right",
    }
}

/* ------------------------------------------------- TFT presets (Phase 5c) --
 *
 * Commands the TFT view uses:
 *   list_tft_presets    - returns the static catalogue (id, name, desc,
 *                         frame count, total ms). No device touched.
 *   apply_tft_preset    - builds the named animation and uploads it.
 *   apply_tft_image     - decodes a PNG / JPEG / GIF and uploads it.
 *   tft_factory_default - back to the firmware's built-in animation.
 *   tft_sync_clock      - set the RTC behind the stock clock page.
 *
 * Uploads go through `tft_io`, which serialises all TFT traffic and
 * opens a dedicated handle on the 0xFF67 interface per upload; that
 * handle is separate from the `ConnState` control connection (0xFF68).
 */

/// Async because the first call builds every preset to measure it
/// (~130 ms release); sync commands would run that on the main thread.
#[tauri::command]
async fn list_tft_presets() -> Result<Vec<TftPresetInfo>, AppError> {
    tokio::task::spawn_blocking(tft_presets::catalogue)
        .await
        .map_err(|e| AppError::Protocol(format!("join presets: {e}")))
}

/// Restore the TFT to its firmware-default animation: built-in animation
/// index 0 via `SET_TFT_BUILT_IN_INDEX` on the **control** interface,
/// like the CLI's `tft select-index` (it used to go to the TFT interface,
/// which drops control frames). Holds the TFT lock so it can't land in
/// the middle of an upload.
///
/// Also clears the TFT memory: the user has explicitly asked for the
/// default, so a later Lighting change mustn't drag the old content back.
#[tauri::command]
async fn tft_factory_default(
    state: State<'_, Arc<ConnState>>,
    memory: State<'_, Arc<TftMemory>>,
) -> Result<(), AppError> {
    memory.forget().await;
    let _tft = tft_io::lock().await;
    state
        .with(|slot| {
            let conn = ensure_open(slot)?;
            conn.set_tft_built_in_index(0)?;
            Ok(())
        })
        .await
}

/// Set the keyboard's RTC (shown on the stock TFT clock page) to the
/// host's local time.
#[tauri::command]
async fn tft_sync_clock(app: tauri::AppHandle) -> Result<TftDateTime, AppError> {
    clock_sync::sync_now(&app, Reason::Manual).await?;
    let now = tokio::task::spawn_blocking(ak820_protocol::legacy::local_now)
        .await
        .map_err(|e| AppError::Protocol(format!("local time task: {e}")))??;
    Ok(now.into())
}

/* ------------------------------------------- app settings, tray, autostart -- */

#[derive(Serialize)]
struct AppSettingsView {
    close_to_tray: bool,
    autostart: bool,
    tray_available: bool,
}

fn settings_view(app: &tauri::AppHandle) -> AppSettingsView {
    AppSettingsView {
        close_to_tray: app.state::<Arc<SettingsState>>().get().close_to_tray,
        autostart: autostart::default_path().is_some_and(|p| autostart::is_enabled_at(&p)),
        tray_available: app.state::<Arc<TrayState>>().is_active(),
    }
}

#[tauri::command]
fn get_app_settings(app: tauri::AppHandle) -> AppSettingsView {
    settings_view(&app)
}

#[tauri::command]
fn set_close_to_tray(app: tauri::AppHandle, enabled: bool) -> AppSettingsView {
    app.state::<Arc<SettingsState>>()
        .update(|s| s.close_to_tray = enabled);
    settings_view(&app)
}

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<AppSettingsView, AppError> {
    let path = autostart::default_path()
        .ok_or_else(|| AppError::Protocol("No se encuentra la carpeta de configuración".into()))?;
    autostart::set_enabled_at(&path, enabled, &autostart::exec_command())
        .map_err(|e| AppError::Protocol(format!("No se pudo escribir {}: {e}", path.display())))?;
    Ok(settings_view(&app))
}

#[derive(Serialize)]
struct ClockStatusView {
    link: Link,
    #[serde(flatten)]
    status: ClockStatus,
}

#[tauri::command]
async fn get_clock_status(app: tauri::AppHandle) -> Result<ClockStatusView, AppError> {
    let link = tokio::task::spawn_blocking(clock_sync::scan_link)
        .await
        .map_err(|e| AppError::Protocol(format!("scan task: {e}")))?;
    Ok(ClockStatusView {
        link,
        status: app.state::<Arc<ClockState>>().snapshot(),
    })
}

#[tauri::command]
async fn sync_clock_now(app: tauri::AppHandle) -> Result<ClockStatusView, AppError> {
    clock_sync::sync_now(&app, Reason::Manual).await?;
    get_clock_status(app).await
}

/// Show the main window, creating it (and its webview) if it was closed
/// to the tray or the app started with `--tray`.
pub fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let Some(config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .cloned()
    else {
        return;
    };
    let app = app.clone();
    // Never build a webview on the thread that runs the event loop's
    // callback; a plain thread hands it to the event loop and waits.
    std::thread::spawn(move || {
        match tauri::WebviewWindowBuilder::from_config(&app, &config).and_then(|b| b.build()) {
            Ok(window) => {
                let _ = window.set_focus();
            }
            Err(e) => tracing::error!(?e, "could not open the main window"),
        }
    });
}

/// Closing the window to the tray: WebKitGTK keeps its web and network
/// processes (~350 MB) alive for the app's whole life once a webview has
/// existed, even after the window is destroyed. So instead of idling with
/// them, replace this process with a fresh `--tray` instance (same PID,
/// ~60 MB). Waits for HID and TFT work in flight, and saves the window
/// size first (the plugin otherwise writes it at exit).
fn relaunch_in_tray(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let _tft = tft_io::lock().await;
        let conn = app.state::<Arc<ConnState>>().inner().clone();
        let _hid = conn.0.lock().await;
        {
            use tauri_plugin_window_state::AppHandleExt;
            let _ = app.save_window_state(
                tauri_plugin_window_state::StateFlags::SIZE
                    | tauri_plugin_window_state::StateFlags::MAXIMIZED,
            );
        }
        let exe = std::env::current_exe()
            .ok()
            .filter(|p| p.exists())
            .unwrap_or_else(|| "/proc/self/exe".into());
        tracing::info!("window closed; continuing in the tray");
        use std::os::unix::process::CommandExt;
        let err = std::process::Command::new(exe).arg("--tray").exec();
        // exec only returns on failure: stay as we are, still in the tray.
        tracing::warn!(
            ?err,
            "could not restart into the tray; keeping this process"
        );
    });
}

/// After [`relaunch_in_tray`] the old WebKit helpers are still our
/// children; they exit as soon as their IPC sockets close and must be
/// reaped, or they linger as zombies. Only the PIDs present at start are
/// waited for, so `Command::output()` elsewhere keeps its own children.
fn reap_inherited_children() {
    let Ok(tasks) = std::fs::read_dir("/proc/self/task") else {
        return;
    };
    let pids: Vec<i32> = tasks
        .flatten()
        .filter_map(|t| std::fs::read_to_string(t.path().join("children")).ok())
        .flat_map(|text| {
            text.split_whitespace()
                .filter_map(|p| p.parse().ok())
                .collect::<Vec<i32>>()
        })
        .collect();
    if pids.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for pid in pids {
            let mut status = 0;
            // SAFETY: plain syscall on a PID that is our child.
            unsafe { libc::waitpid(pid, &mut status, 0) };
        }
    });
}

/// Set lighting over the cable, else through the 2.4 GHz receiver.
async fn send_lighting(state: &ConnState, config: &LightingConfig) -> Result<Route, AppError> {
    let (_, route) = on_link(
        state,
        |connection| Ok(connection.set_lighting(config)?),
        || Ok(ak820_protocol::receiver::set_lighting(config)?),
    )
    .await?;
    Ok(route)
}

/// Apply a lighting config, remember it for the tray, restore the TFT.
/// The TFT restore needs the cable; the receiver can't reach the screen.
pub(crate) async fn apply_lighting_config(
    app: &tauri::AppHandle,
    config: LightingConfig,
) -> Result<(), AppError> {
    let route = send_lighting(app.state::<Arc<ConnState>>().inner(), &config).await?;
    remember_lighting(app, &config);
    if route == Route::Cable {
        restore_tft_quietly(app.state::<Arc<TftMemory>>().inner());
    }
    Ok(())
}

fn remember_lighting(app: &tauri::AppHandle, config: &LightingConfig) {
    app.state::<Arc<SettingsState>>()
        .update(|s| settings::push_recent(&mut s.recent_lighting, config));
    tray::refresh(app);
}

/// Upload a user-supplied image (PNG, JPEG, or GIF) to the TFT.
/// `fit` is one of `"fill"` / `"contain"` / `"stretch"`. File read and
/// decode run on the blocking pool; a multi-frame GIF resize is real work.
/// `allow_legacy` is the user's confirmation to overwrite a family-B
/// board's stored animation.
#[tauri::command]
async fn apply_tft_image(
    memory: State<'_, Arc<TftMemory>>,
    path: String,
    fit: String,
    allow_legacy: bool,
) -> Result<TftUploadReport, AppError> {
    let fit_mode = FitMode::parse_lenient(&fit);
    let name = std::path::Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.clone());
    let anim = tokio::task::spawn_blocking(move || -> Result<TftAnimation, AppError> {
        let bytes =
            std::fs::read(&path).map_err(|e| AppError::Protocol(format!("read image: {e}")))?;
        Ok(tft_image::animation_from_bytes(&bytes, fit_mode)?)
    })
    .await
    .map_err(|e| AppError::Protocol(format!("join decode: {e}")))??;

    let anim = Arc::new(anim);
    let report = tft_io::upload(anim.clone(), allow_legacy).await?;
    // A confirmed family-B upload is a flash write; never repeat it as a
    // side effect (see `tft_memory`).
    if !allow_legacy {
        memory.remember(format!("image {name}"), anim).await;
    }
    Ok(report)
}

#[tauri::command]
async fn apply_tft_preset(
    memory: State<'_, Arc<TftMemory>>,
    id: String,
    allow_legacy: bool,
) -> Result<TftUploadReport, AppError> {
    // Build off-thread: the animated presets allocate and compute a few
    // hundred KB of pixels.
    let id_for_build = id.clone();
    let anim = tokio::task::spawn_blocking(move || tft_presets::build(&id_for_build))
        .await
        .map_err(|e| AppError::Protocol(format!("join build: {e}")))?
        .ok_or_else(|| AppError::Protocol(format!("unknown TFT preset id: {id}")))?;

    let anim = Arc::new(anim);
    let report = tft_io::upload(anim.clone(), allow_legacy).await?;
    if !allow_legacy {
        memory.remember(format!("preset {id}"), anim).await;
    }
    Ok(report)
}

/// Explicit user-facing "forget what TFT content was last applied".
/// Use this when the user has bound the TFT to live system info (Phase
/// 5e) and doesn't want a stale preset re-uploaded under their feet.
#[tauri::command]
async fn tft_forget_memory(memory: State<'_, Arc<TftMemory>>) -> Result<(), AppError> {
    memory.forget().await;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        // Logs go to stderr (stdout stays clean for `--json` output) and
        // carry no colour codes when not on a terminal, e.g. when systemd
        // forwards them to the journal.
        .with_writer(std::io::stderr)
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .init();

    // `--tray`: start hidden, with only the tray icon (used by autostart).
    let start_hidden = std::env::args().any(|a| a == "--tray");
    reap_inherited_children();

    let builder = tauri::Builder::default()
        // First, so a second launch hands over before doing anything else:
        // it opens the running instance's window and exits.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if !argv.iter().any(|a| a == "--tray") {
                show_main_window(app);
            }
        }))
        .manage(Arc::new(ConnState::default()))
        .manage(Arc::new(TftMemory::default()))
        .manage(Arc::new(SettingsState::load()))
        .manage(Arc::new(ClockState::default()))
        .manage(Arc::new(TrayState::default()))
        .plugin(tauri_plugin_dialog::init())
        // Size and maximized state only: Wayland doesn't let clients place
        // their own windows, so restoring a position would be meaningless.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        );

    builder
        .invoke_handler(tauri::generate_handler![
            list_devices,
            get_capabilities,
            get_legacy_status,
            set_legacy_sleep,
            sync_legacy_clock,
            probe_device,
            close_device,
            list_lighting_modes,
            apply_lighting,
            get_device_info,
            get_game_mode,
            set_game_mode,
            list_sleep_presets,
            force_reconnect,
            get_keymap,
            get_fn_keymap,
            get_default_keymap,
            get_default_fn_keymap,
            set_keymap,
            set_fn_keymap,
            get_macros,
            set_macros,
            macro_limits,
            get_custom_led,
            set_custom_led,
            list_presets,
            apply_preset,
            list_tft_presets,
            apply_tft_preset,
            apply_tft_image,
            tft_factory_default,
            tft_forget_memory,
            tft_sync_clock,
            get_app_settings,
            set_close_to_tray,
            set_autostart,
            get_clock_status,
            sync_clock_now,
        ])
        .setup(move |app| {
            use tauri::menu::{AboutMetadataBuilder, Menu, MenuItem, PredefinedMenuItem, SubmenuBuilder};

            // About dialog: credits the upstream project and its author.
            let about_meta = AboutMetadataBuilder::new()
                .name(Some(APP_DISPLAY_NAME))
                .version(Some(env!("CARGO_PKG_VERSION")))
                .copyright(Some("Copyright (c) 2026 wsclx · MIT licensed"))
                .authors(Some(vec!["wsclx (upstream author)".to_string()]))
                .website(Some("https://github.com/wsclx/ak820pro-modder"))
                .website_label(Some("github.com/wsclx/ak820pro-modder"))
                .comments(Some(
                    "Arch Linux build of AK820 Pro Modder, open-source control software for the Epomaker / Ajazz AK820 Pro keyboard.",
                ))
                .build();

            // GTK menu bar: only items that actually work on Linux.
            let file_menu = SubmenuBuilder::new(app, "Archivo")
                .item(&PredefinedMenuItem::about(app, Some("Acerca de"), Some(about_meta))?)
                .separator()
                .item(&MenuItem::with_id(app, "quit", "Salir", true, Some("CmdOrCtrl+Q"))?)
                .build()?;

            let view_menu = SubmenuBuilder::new(app, "Ver")
                .item(&MenuItem::with_id(
                    app, "reload", "Recargar", true, Some("CmdOrCtrl+R"),
                )?)
                .separator()
                .item(&MenuItem::with_id(
                    app, "toggle_devtools", "Herramientas de desarrollo", true, Some("CmdOrCtrl+Shift+I"),
                )?)
                .build()?;

            let menu = Menu::with_items(app, &[&file_menu, &view_menu])?;
            app.set_menu(menu)?;

            app.on_menu_event(|app, event| match event.id().as_ref() {
                "quit" => app.exit(0),
                "reload" => {
                    if let Some(win) = app.get_webview_window("main") {
                        let _ = win.eval("location.reload()");
                    }
                }
                "toggle_devtools" => {
                    if let Some(win) = app.get_webview_window("main") {
                        if win.is_devtools_open() {
                            win.close_devtools();
                        } else {
                            win.open_devtools();
                        }
                    }
                }
                _ => {}
            });

            // The tray, then the window unless started hidden. Without a
            // tray (no StatusNotifierWatcher) the window always opens.
            let handle = app.handle().clone();
            let tray_up = tauri::async_runtime::block_on(tray::start(&handle));
            if !start_hidden || !tray_up {
                show_main_window(&handle);
            }
            clock_sync::spawn_scheduler(handle.clone());
            clock_sync::spawn_resume_listener(handle);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building AK820 Pro app")
        .run(|app, event| {
            // Closing the last window ends the app unless the tray keeps it.
            // An explicit exit (tray "Salir", Ctrl+Q) carries a code.
            if let tauri::RunEvent::ExitRequested { code: None, api, .. } = event {
                let keep = app.state::<Arc<TrayState>>().is_active()
                    && app.state::<Arc<SettingsState>>().get().close_to_tray;
                if keep {
                    api.prevent_exit();
                    relaunch_in_tray(app.clone());
                }
            }
        });
}
