//! Keeps the keyboard clock right while the app runs (usually hidden in the
//! tray): after resume from suspend, once a day, and when the UTC offset
//! changes (DST, a new time zone). Plug-in events are handled outside the
//! app by `ak820-clock-sync.service` (udev); both record the time of the
//! last sync in the same stamp file, so neither repeats the other's work.
//!
//! Resume: logind's `PrepareForSleep(false)` on the system bus (no root
//! needed to listen). The keyboard or receiver may take a few seconds to
//! come back, so the sync is retried quietly on a short backoff.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ak820_protocol::receiver::ClockRoute;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{ensure_open, AppError, ConnState};

/// Re-sync when the last successful sync is older than this.
pub const DAILY_SECS: i64 = 24 * 3600;
/// How often the scheduler wakes up to check the above and the UTC offset.
pub const TICK: Duration = Duration::from_secs(10 * 60);
/// First check after start: lets the login-time udev sync land first.
pub const FIRST_TICK: Duration = Duration::from_secs(45);
/// Delays before each attempt after a resume (cumulative ~2 min).
pub const RESUME_RETRY_DELAYS: [Duration; 5] = [
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(15),
    Duration::from_secs(30),
    Duration::from_secs(60),
];

/// How the keyboard is attached right now, from the hidraw devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    Cable,
    Receiver,
    Bluetooth,
    None,
}

impl Link {
    pub fn label(self) -> &'static str {
        match self {
            Link::Cable => "Conectado por cable",
            Link::Receiver => "Conectado por el receptor 2.4G",
            Link::Bluetooth => "Conectado por Bluetooth (sin configuración)",
            Link::None => "Teclado no conectado",
        }
    }

    pub fn can_set_clock(self) -> bool {
        matches!(self, Link::Cable | Link::Receiver)
    }

    /// Global lighting goes over the cable or through the receiver.
    pub fn can_set_lighting(self) -> bool {
        matches!(self, Link::Cable | Link::Receiver)
    }
}

/// Classify the `HID_ID` values (`BUS:VENDOR:PRODUCT`, e.g.
/// `0003:00000C45:00008009`) of the hidraw devices present. Cable wins
/// over the receiver when both are there.
pub fn link_from_hid_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> Link {
    let mut link = Link::None;
    for id in ids {
        let mut parts = id.trim().split(':');
        let (Some(bus), Some(vid), Some(pid)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let (Ok(bus), Ok(vid), Ok(pid)) = (
            u16::from_str_radix(bus, 16),
            u32::from_str_radix(vid, 16),
            u32::from_str_radix(pid, 16),
        ) else {
            continue;
        };
        if vid != 0x0C45 {
            continue;
        }
        let found = match (bus, pid) {
            (0x0003, 0x8009 | 0x800A) => Link::Cable,
            (0x0003, 0xFDFD) => Link::Receiver,
            (0x0005, 0xFEFE) => Link::Bluetooth,
            _ => continue,
        };
        link = match (link, found) {
            (Link::Cable, _) | (_, Link::Cable) => Link::Cable,
            (Link::Receiver, _) | (_, Link::Receiver) => Link::Receiver,
            _ => found,
        };
    }
    link
}

/// Read `/sys/class/hidraw/*/device/uevent`: a handful of small sysfs
/// reads, no device is opened.
pub fn scan_link() -> Link {
    let Ok(entries) = std::fs::read_dir("/sys/class/hidraw") else {
        return Link::None;
    };
    let ids: Vec<String> = entries
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("device/uevent")).ok())
        .filter_map(|text| {
            text.lines()
                .find_map(|l| l.strip_prefix("HID_ID=").map(str::to_owned))
        })
        .collect();
    link_from_hid_ids(ids.iter().map(String::as_str))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Startup,
    Daily,
    OffsetChanged,
    Resume,
    Manual,
}

/// The scheduler's decision on one tick. `last_sync` is the shared stamp
/// (any process), `offset_seen` the UTC offset at the previous tick.
pub fn periodic_reason(
    now: i64,
    last_sync: Option<i64>,
    offset_now: Option<i32>,
    offset_seen: Option<i32>,
) -> Option<Reason> {
    if let (Some(a), Some(b)) = (offset_now, offset_seen) {
        if a != b {
            return Some(Reason::OffsetChanged);
        }
    }
    match last_sync {
        None => Some(Reason::Startup),
        // The wall clock jumped back past the stamp: it can't be trusted.
        Some(t) if now + 3600 < t => Some(Reason::Daily),
        Some(t) if now - t >= DAILY_SECS => Some(Reason::Daily),
        Some(_) => None,
    }
}

/// What the UI and the tray show.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ClockStatus {
    /// Local time of the last sync done by this process, `HH:MM`.
    pub last_ok_local: Option<String>,
    pub last_route: Option<ClockRoute>,
    pub last_error: Option<String>,
    /// Unix time of the last sync by any process (service, CLI, app).
    pub last_any_unix: Option<i64>,
}

#[derive(Default)]
pub struct ClockState {
    status: Mutex<ClockStatus>,
    resume_generation: AtomicU64,
}

impl ClockState {
    pub fn snapshot(&self) -> ClockStatus {
        let mut s = self.status.lock().unwrap().clone();
        s.last_any_unix = ak820_protocol::clock_stamp::last();
        s
    }
}

/// Set the keyboard clock now, over whatever link is present.
pub async fn sync_now(app: &AppHandle, reason: Reason) -> Result<ClockRoute, AppError> {
    let result = sync_inner(app).await;
    let state = app.state::<Arc<ClockState>>();
    {
        let mut s = state.status.lock().unwrap();
        match &result {
            Ok((route, hhmm)) => {
                ak820_protocol::clock_stamp::record();
                s.last_ok_local = Some(hhmm.clone());
                s.last_route = Some(*route);
                s.last_error = None;
                tracing::info!(?reason, ?route, "keyboard clock synced");
            }
            Err(e) => {
                s.last_error = Some(match e {
                    AppError::Protocol(m) => m.clone(),
                });
            }
        }
    }
    crate::tray::refresh(app);
    result.map(|(route, _)| route)
}

async fn sync_inner(app: &AppHandle) -> Result<(ClockRoute, String), AppError> {
    let link = tokio::task::spawn_blocking(scan_link)
        .await
        .map_err(|e| AppError::Protocol(format!("scan task: {e}")))?;
    let now = tokio::task::spawn_blocking(ak820_protocol::legacy::local_now)
        .await
        .map_err(|e| AppError::Protocol(format!("local time task: {e}")))??;
    let hhmm = format!("{:02}:{:02}", now.hour(), now.minute());
    let datetime = now.into();
    match link {
        Link::Cable => {
            let conn = app.state::<Arc<ConnState>>();
            let _tft = crate::tft_io::lock().await;
            conn.with(|slot| {
                ensure_open(slot)?.set_tft_datetime(&datetime)?;
                Ok(())
            })
            .await?;
            Ok((ClockRoute::Cable, hhmm))
        }
        Link::Receiver => {
            let route = tokio::task::spawn_blocking(move || {
                ak820_protocol::receiver::sync_clock_receiver_only(&datetime)
            })
            .await
            .map_err(|e| AppError::Protocol(format!("receiver task: {e}")))??;
            Ok((route, hhmm))
        }
        Link::Bluetooth => Err(AppError::Protocol(
            "Por Bluetooth el teclado no acepta la hora; conéctelo por cable o con el receptor 2.4G"
                .into(),
        )),
        Link::None => Err(AppError::Protocol("Teclado no conectado".into())),
    }
}

/// Wake up every [`TICK`]; sync when a day has passed or the UTC offset
/// changed. Without a keyboard nothing is sent and the sync stays due.
pub fn spawn_scheduler(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut offset_seen: Option<i32> = None;
        let mut delay = FIRST_TICK;
        loop {
            tokio::time::sleep(delay).await;
            delay = TICK;
            let offset_now = tokio::task::spawn_blocking(ak820_protocol::legacy::local_now)
                .await
                .ok()
                .and_then(|r| r.ok())
                .map(|t| t.offset().whole_seconds());
            let reason = periodic_reason(
                ak820_protocol::clock_stamp::now_unix(),
                ak820_protocol::clock_stamp::last(),
                offset_now,
                offset_seen,
            );
            if offset_now.is_some() {
                offset_seen = offset_now;
            }
            crate::tray::refresh(&app);
            let Some(reason) = reason else { continue };
            if !scan_link().can_set_clock() {
                continue;
            }
            if let Err(e) = sync_now(&app, reason).await {
                tracing::debug!(?e, ?reason, "scheduled clock sync failed");
            }
        }
    });
}

#[zbus::proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait LoginManager {
    #[zbus(signal)]
    fn prepare_for_sleep(&self, start: bool) -> zbus::Result<()>;
}

/// Listen for resume and re-sync. Logs and gives up quietly when the
/// system bus or logind isn't there.
pub fn spawn_resume_listener(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        if let Err(e) = resume_loop(app).await {
            tracing::warn!(?e, "not watching for resume from suspend");
        }
    });
}

async fn resume_loop(app: AppHandle) -> zbus::Result<()> {
    use futures_util::StreamExt;
    let bus = zbus::Connection::system().await?;
    let proxy = LoginManagerProxy::new(&bus).await?;
    let mut signals = proxy.receive_prepare_for_sleep().await?;
    while let Some(signal) = signals.next().await {
        let Ok(args) = signal.args() else { continue };
        let state = app.state::<Arc<ClockState>>();
        // Each sleep or resume cancels a retry loop still running.
        let generation = state.resume_generation.fetch_add(1, Ordering::SeqCst) + 1;
        if args.start {
            continue;
        }
        tracing::info!("resumed from suspend; re-syncing the keyboard clock");
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            // The cached HID handle died with the suspend.
            let _ = app
                .state::<Arc<ConnState>>()
                .with(|slot| {
                    slot.take();
                    Ok(())
                })
                .await;
            for (attempt, delay) in RESUME_RETRY_DELAYS.iter().enumerate() {
                tokio::time::sleep(*delay).await;
                let state = app.state::<Arc<ClockState>>();
                if state.resume_generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                if !scan_link().can_set_clock() {
                    continue;
                }
                match sync_now(&app, Reason::Resume).await {
                    Ok(_) => return,
                    Err(e) => tracing::debug!(attempt, ?e, "post-resume clock sync failed"),
                }
            }
            tracing::info!("keyboard not reachable after resume; the daily check will retry");
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_prefers_cable_then_receiver() {
        assert_eq!(link_from_hid_ids([]), Link::None);
        assert_eq!(
            link_from_hid_ids(["0003:00001D57:0000FA60", "0018:0000048D:00008051"]),
            Link::None
        );
        assert_eq!(
            link_from_hid_ids(["0003:00000C45:0000FDFD"]),
            Link::Receiver
        );
        assert_eq!(
            link_from_hid_ids(["0003:00000C45:0000FDFD", "0003:00000C45:0000800A"]),
            Link::Cable
        );
        assert_eq!(
            link_from_hid_ids(["0003:00000C45:00008009", "0003:00000C45:0000FDFD"]),
            Link::Cable
        );
        assert_eq!(
            link_from_hid_ids(["0005:00000C45:0000FEFE"]),
            Link::Bluetooth
        );
        assert_eq!(
            link_from_hid_ids(["0005:00000C45:0000FEFE", "0003:00000C45:0000FDFD"]),
            Link::Receiver
        );
        // The ISP bootloader and garbage are ignored.
        assert_eq!(
            link_from_hid_ids(["0003:00000C45:00007140", "nonsense"]),
            Link::None
        );
    }

    #[test]
    fn tray_lighting_works_over_cable_and_receiver() {
        assert!(Link::Cable.can_set_lighting());
        assert!(Link::Receiver.can_set_lighting());
        assert!(!Link::Bluetooth.can_set_lighting());
        assert!(!Link::None.can_set_lighting());
    }

    #[test]
    fn first_tick_syncs_then_waits_a_day() {
        let t0 = 1_780_000_000;
        assert_eq!(
            periodic_reason(t0, None, Some(-18000), None),
            Some(Reason::Startup)
        );
        assert_eq!(
            periodic_reason(t0 + 60, Some(t0), Some(-18000), Some(-18000)),
            None
        );
        assert_eq!(
            periodic_reason(t0 + DAILY_SECS - 1, Some(t0), Some(-18000), Some(-18000)),
            None
        );
        assert_eq!(
            periodic_reason(t0 + DAILY_SECS, Some(t0), Some(-18000), Some(-18000)),
            Some(Reason::Daily)
        );
    }

    #[test]
    fn offset_change_triggers_a_sync() {
        let t0 = 1_780_000_000;
        // DST: +01:00 → +02:00 ten minutes after a sync.
        assert_eq!(
            periodic_reason(t0 + 600, Some(t0), Some(7200), Some(3600)),
            Some(Reason::OffsetChanged)
        );
        // Unknown offset never counts as a change.
        assert_eq!(periodic_reason(t0 + 600, Some(t0), None, Some(3600)), None);
        assert_eq!(periodic_reason(t0 + 600, Some(t0), Some(3600), None), None);
    }

    #[test]
    fn clock_jumping_back_makes_the_stamp_stale() {
        let t0 = 1_780_000_000;
        assert_eq!(
            periodic_reason(t0 - 7200, Some(t0), None, None),
            Some(Reason::Daily)
        );
        assert_eq!(periodic_reason(t0 - 60, Some(t0), None, None), None);
    }

    #[test]
    fn resume_backoff_grows_and_stays_short() {
        let delays = RESUME_RETRY_DELAYS;
        assert!(
            delays[0] >= Duration::from_secs(2),
            "give USB time to come back"
        );
        assert!(delays.windows(2).all(|w| w[0] < w[1]));
        let total: Duration = delays.iter().sum();
        assert!(total <= Duration::from_secs(180));
        assert!(
            TICK < Duration::from_secs(3600),
            "DST is noticed within the hour"
        );
    }
}
