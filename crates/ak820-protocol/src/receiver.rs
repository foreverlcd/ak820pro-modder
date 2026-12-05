//! The 2.4 GHz receiver (`0C45:FDFD`): global lighting, the sleep timer and
//! the clock through it, and the cable-or-receiver routing for them.
//!
//! The receiver has no feature reports. Its configuration collection
//! (vendor usage page `0xFF60`, interface 3) takes 32-byte output reports,
//! report ID 0 in front:
//!
//! ```text
//! [command] [length] [chunk no.] [up to 28 data bytes …] [checksum]
//! ```
//!
//! The checksum in byte 31 is the sum of bytes 0–30 modulo 256. The receiver
//! acknowledges a frame by sending back a report whose first three bytes
//! repeat the frame's; the vendor driver polls 20 times, 10 ms apart. The
//! clock is command `0C` with one 16-byte chunk: the first 14 bytes of the
//! cable clock packet (with the weekday, Sunday = 0, in byte 10) and `AA 55`.
//! Lighting (command `05`) and system settings (`07`) use the same one-chunk
//! layout: the first 14 bytes of the cable packet, then `AA 55` (the cable
//! lighting packet ends `55 AA`, the receiver chunk `AA 55`). ak820-mac
//! reports lighting tested on hardware and system settings untested. Battery
//! is command `20` with one zero byte; the receiver answers `20 01 00 <%>`,
//! 0 meaning unknown. Per-key RGB and the screen image are cable only; the
//! vendor software can't send them through the receiver either.
//!
//! Caveat for `07`: the payload is this crate's cable sleep packet (code in
//! byte 8, after gohv). ak820-mac's system packet puts the sleep code in
//! byte 6 and other settings in bytes 1–8, so one of the two layouts is
//! wrong; neither has been confirmed on hardware.
//!
//! Source: gha-projects/ak820-mac (MIT), `ak820.py` and
//! `docs/receptor-24g.md` at `abd46c4`, which took it from the vendor
//! driver; DarkTiengo/ak820ctl reports the clock over the receiver working
//! on hardware. The receiver also answers while the keyboard itself is
//! asleep, so an ack proves delivery to the receiver, not to the keyboard.

use crate::commands::clock::TftDateTime;
use crate::commands::lighting::{LightingConfig, Mode};
use crate::{Error, Result};
use hidapi::{HidApi, HidDevice};
use serde::Serialize;
use std::time::Duration;
use tracing::{debug, info};

pub const RECEIVER_PID: u16 = 0xFDFD;
pub const RECEIVER_USAGE_PAGE: u16 = 0xFF60;
/// Interface number of the configuration collection.
pub const RECEIVER_INTERFACE: i32 = 3;
pub const FRAME_LEN: usize = 32;
const CHUNK_DATA: usize = 28;
pub const CMD_LIGHTING: u8 = 0x05;
pub const CMD_SYSTEM: u8 = 0x07;
pub const CMD_CLOCK: u8 = 0x0C;
pub const CMD_BATTERY: u8 = 0x20;

const ACK_POLLS: usize = 20;
const ACK_POLL_MS: i32 = 10;
const WRITE_ATTEMPTS: usize = 3;

/// Split `data` into receiver frames for `command`.
pub fn frames(command: u8, data: &[u8]) -> Vec<[u8; FRAME_LEN]> {
    data.chunks(CHUNK_DATA)
        .enumerate()
        .map(|(index, chunk)| {
            let mut frame = [0u8; FRAME_LEN];
            frame[0] = command;
            frame[1] = chunk.len() as u8;
            frame[2] = index as u8;
            frame[3..3 + chunk.len()].copy_from_slice(chunk);
            frame[FRAME_LEN - 1] = checksum(&frame);
            frame
        })
        .collect()
}

fn checksum(frame: &[u8; FRAME_LEN]) -> u8 {
    frame[..FRAME_LEN - 1]
        .iter()
        .fold(0u8, |sum, b| sum.wrapping_add(*b))
}

/// The receiver's 16-byte chunk for a 64-byte cable packet: its first 14
/// bytes, then `AA 55`.
fn short_payload(cable: &[u8; 64]) -> [u8; 16] {
    let mut data = [0u8; 16];
    data[..14].copy_from_slice(&cable[..14]);
    data[14..].copy_from_slice(&[0xAA, 0x55]);
    data
}

/// The 16 clock bytes sent through the receiver.
pub fn clock_payload(now: &TftDateTime) -> Result<[u8; 16]> {
    let mut data = short_payload(&crate::legacy::clock_packet(now)?);
    data[10] = now.weekday;
    Ok(data)
}

/// The 16 lighting bytes sent through the receiver (command `05`). Custom
/// (mode 80) shows the per-key colour bank, which only the cable can fill.
pub fn lighting_payload(config: &LightingConfig) -> Result<[u8; 16]> {
    if config.mode == Mode::Custom {
        return Err(Error::CableOnly("La iluminación por tecla (Personalizado)"));
    }
    Ok(short_payload(&crate::legacy::lighting_packet(config)?))
}

/// The 16 sleep-timer bytes sent through the receiver (command `07`). See
/// the module docs for the layout caveat.
pub fn sleep_payload(minutes: u8) -> Result<[u8; 16]> {
    Ok(short_payload(&crate::legacy::sleep_packet(minutes)?))
}

/// Does `reply` acknowledge `frame`?
pub fn is_ack(frame: &[u8; FRAME_LEN], reply: &[u8]) -> bool {
    reply.len() >= 3 && reply[..3] == frame[..3]
}

/// Battery percentage from the reply to command `20`; 0 means the
/// receiver doesn't know.
pub fn parse_battery(reply: &[u8]) -> Option<u8> {
    reply
        .get(3)
        .copied()
        .filter(|p| (1..=100).contains(p) && reply[..3] == [CMD_BATTERY, 1, 0])
}

/// hidraw path of the receiver's configuration collection, if plugged in.
pub fn find(api: &HidApi) -> Option<String> {
    api.device_list()
        .find(|d| {
            d.vendor_id() == crate::VENDOR_ID
                && d.product_id() == RECEIVER_PID
                && d.usage_page() == RECEIVER_USAGE_PAGE
        })
        .map(|d| d.path().to_string_lossy().into_owned())
}

/// Is the receiver plugged in?
pub fn present() -> Result<bool> {
    Ok(find(&HidApi::new()?).is_some())
}

/// Write `frame` and wait for its echo, which is returned.
fn send(device: &HidDevice, frame: &[u8; FRAME_LEN]) -> Result<Vec<u8>> {
    let mut wire = [0u8; FRAME_LEN + 1];
    wire[1..].copy_from_slice(frame);
    for attempt in 1..=WRITE_ATTEMPTS {
        device.write(&wire)?;
        std::thread::sleep(Duration::from_millis(5));
        let mut reply = [0u8; 64];
        for _ in 0..ACK_POLLS {
            let n = device.read_timeout(&mut reply, ACK_POLL_MS)?;
            if n > 0 && is_ack(frame, &reply[..n]) {
                return Ok(reply[..n].to_vec());
            }
        }
        debug!(attempt, "receiver did not echo frame");
    }
    Err(Error::ReceiverNoAck)
}

/// Send `payload` as `command` through the receiver at `path`; returns the
/// last echo.
fn send_payload(api: &HidApi, path: &str, command: u8, payload: &[u8]) -> Result<Vec<u8>> {
    let device = api
        .open_path(&std::ffi::CString::new(path).unwrap())
        .map_err(|e| crate::error::map_open_error(path, e))?;
    let _guard = crate::legacy::TransactionLock::acquire(RECEIVER_PID)?;
    let mut last = Vec::new();
    for frame in frames(command, payload) {
        last = send(&device, &frame)?;
    }
    Ok(last)
}

/// [`send_payload`] to whichever receiver is plugged in.
fn send_to_receiver(command: u8, payload: &[u8]) -> Result<Vec<u8>> {
    let api = HidApi::new()?;
    let path = find(&api).ok_or(Error::DeviceNotFound {
        vid: crate::VENDOR_ID,
        interface: RECEIVER_INTERFACE,
    })?;
    send_payload(&api, &path, command, payload)
}

/// Set the keyboard clock through the receiver at `path`.
pub fn sync_clock(api: &HidApi, path: &str, now: &TftDateTime) -> Result<()> {
    send_payload(api, path, CMD_CLOCK, &clock_payload(now)?)?;
    info!(?now, "clock set through the 2.4 GHz receiver");
    Ok(())
}

/// Set global lighting through the receiver.
pub fn set_lighting(config: &LightingConfig) -> Result<()> {
    send_to_receiver(CMD_LIGHTING, &lighting_payload(config)?)?;
    info!(
        mode = config.mode.name(),
        brightness = config.brightness,
        "lighting set through the 2.4 GHz receiver"
    );
    Ok(())
}

/// Set the sleep timer (0, 1, 5 or 30 minutes) through the receiver.
pub fn set_sleep(minutes: u8) -> Result<()> {
    // Disabled on purpose: our sleep packet puts the code in byte 8, while
    // ak820-mac's system packet uses byte 6 and other settings in bytes 1-8.
    // Until verified on hardware, a receiver write could change another
    // setting, so the sleep timer stays cable-only.
    let _ = minutes;
    Err(Error::CableOnly("Temporizador de reposo (sin verificar por el receptor 2.4G)"))
}

#[allow(dead_code)]
fn set_sleep_unverified(minutes: u8) -> Result<()> {
    send_to_receiver(CMD_SYSTEM, &sleep_payload(minutes)?)?;
    info!(minutes, "sleep timer set through the 2.4 GHz receiver");
    Ok(())
}

/// Battery percentage reported by the receiver, `None` when it doesn't know.
pub fn battery() -> Result<Option<u8>> {
    Ok(parse_battery(&send_to_receiver(CMD_BATTERY, &[0])?))
}

/// Which link a command went over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    Cable,
    Receiver,
}

/// The name the clock code has always used.
pub type ClockRoute = Route;

/// The cable wins when both are there: it carries everything.
pub fn choose_route(cable: bool, receiver: bool) -> Option<Route> {
    match (cable, receiver) {
        (true, _) => Some(Route::Cable),
        (false, true) => Some(Route::Receiver),
        (false, false) => None,
    }
}

/// How the keyboard can be configured right now: enumerates the cable
/// control endpoint and the receiver, opens nothing.
pub fn current_route() -> Result<Option<Route>> {
    let cable = crate::select_control(&crate::enumerate()?).is_some();
    Ok(choose_route(cable, present()?))
}

/// Run `cable` on the control connection if the keyboard is attached by
/// cable, else `receiver`.
fn auto(
    cable: impl FnOnce(&crate::Connection) -> Result<()>,
    receiver: impl FnOnce() -> Result<()>,
) -> Result<Route> {
    match crate::Connection::open_control() {
        Ok(connection) => {
            cable(&connection)?;
            return Ok(Route::Cable);
        }
        Err(Error::DeviceNotFound { .. }) => {}
        Err(e) => return Err(e),
    }
    receiver()?;
    Ok(Route::Receiver)
}

/// Set the keyboard clock over the cable (control interface) if the
/// keyboard is attached that way, else through the 2.4 GHz receiver.
pub fn sync_clock_auto(now: &TftDateTime) -> Result<Route> {
    auto(
        |c| c.set_tft_datetime(now),
        || sync_clock_receiver_only(now).map(drop),
    )
}

/// Set global lighting over the cable, else through the receiver.
pub fn set_lighting_auto(config: &LightingConfig) -> Result<Route> {
    auto(|c| c.set_lighting(config), || set_lighting(config))
}

/// Set the sleep timer over the cable, else through the receiver.
pub fn set_sleep_auto(minutes: u8) -> Result<Route> {
    auto(|c| c.set_legacy_sleep(minutes), || set_sleep(minutes))
}

/// The receiver half of [`sync_clock_auto`], for callers that already
/// tried the cable themselves.
pub fn sync_clock_receiver_only(now: &TftDateTime) -> Result<Route> {
    let api = HidApi::new()?;
    let path = find(&api).ok_or(Error::DeviceNotFound {
        vid: crate::VENDOR_ID,
        interface: crate::CONTROL_INTERFACE,
    })?;
    sync_clock(&api, &path, now)?;
    Ok(Route::Receiver)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::lighting::Direction;
    use time::macros::datetime;

    #[test]
    fn clock_frame_matches_receiver_layout() {
        // Saturday 2026-09-12 19:07:45.
        let now = TftDateTime::from(datetime!(2026-09-12 19:07:45 UTC));
        let payload = clock_payload(&now).unwrap();
        assert_eq!(
            payload,
            [0, 1, 0x5A, 26, 9, 12, 19, 7, 45, 0, 6, 0, 0, 0, 0xAA, 0x55]
        );
        let frames = frames(CMD_CLOCK, &payload);
        assert_eq!(frames.len(), 1);
        let f = frames[0];
        assert_eq!(&f[..3], &[0x0C, 16, 0]);
        assert_eq!(&f[3..19], &payload);
        assert!(f[19..31].iter().all(|&b| b == 0));
        let sum: u32 = f[..31].iter().map(|&b| b as u32).sum();
        assert_eq!(f[31], (sum % 256) as u8);
    }

    #[test]
    fn long_payloads_are_chunked_by_28() {
        let data = vec![1u8; 60];
        let frames = frames(0x10, &data);
        assert_eq!(frames.len(), 3);
        assert_eq!(&frames[1][..3], &[0x10, 28, 1]);
        assert_eq!(&frames[2][..3], &[0x10, 4, 2]);
    }

    fn config(mode: Mode, color: &str, brightness: u8, speed: u8) -> LightingConfig {
        LightingConfig {
            mode,
            color: color.into(),
            secondary: None,
            color_mode: 0,
            effect_mode_type: 0,
            brightness,
            speed,
            direction: Direction::Left,
        }
    }

    fn checked(frame: &[u8; FRAME_LEN]) -> bool {
        let sum: u32 = frame[..31].iter().map(|&b| b as u32).sum();
        frame[31] == (sum % 256) as u8
    }

    /// ak820-mac `paquete_luces` + `datos_24g` + `tramas_24g`: effect, RGB,
    /// four zeros, rainbow, brightness, speed, direction, two zeros, AA 55.
    #[test]
    fn lighting_frame_matches_ak820_mac() {
        // `luces ondulas --color 00FF80 --brillo 4 --velocidad 2 --direccion derecha`
        let mut cfg = config(Mode::Ripples, "00FF80", 4, 2);
        cfg.direction = Direction::Right;
        let payload = lighting_payload(&cfg).unwrap();
        let ripples = Mode::Ripples as u8;
        assert_eq!(
            payload,
            [ripples, 0, 0xFF, 0x80, 0, 0, 0, 0, 0, 4, 2, 3, 0, 0, 0xAA, 0x55]
        );
        let cable = crate::legacy::lighting_packet(&cfg).unwrap();
        assert_eq!(&payload[..14], &cable[..14]);
        assert_eq!(&cable[14..16], &[0x55, 0xAA]);

        let f = frames(CMD_LIGHTING, &payload);
        assert_eq!(f.len(), 1);
        assert_eq!(&f[0][..3], &[0x05, 16, 0]);
        assert_eq!(&f[0][3..19], &payload);
        assert!(f[0][19..31].iter().all(|&b| b == 0));
        assert!(checked(&f[0]));

        // ak820-mac `fijo` = effect 07 at speed 0; brightness 0–5.
        let fixed = lighting_payload(&config(Mode::Static, "FF0000", 5, 3)).unwrap();
        assert_eq!(
            fixed,
            [7, 0xFF, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0xAA, 0x55]
        );
        let whole = frames(CMD_LIGHTING, &fixed)[0];
        let mut expected = [0u8; 32];
        expected[..19].copy_from_slice(&[
            0x05, 16, 0, 7, 0xFF, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0xAA, 0x55,
        ]);
        expected[31] = 0x05u8
            .wrapping_add(16)
            .wrapping_add(7)
            .wrapping_add(0xFF)
            .wrapping_add(5)
            .wrapping_add(0xAA)
            .wrapping_add(0x55);
        assert_eq!(whole, expected);
    }

    #[test]
    fn custom_mode_is_cable_only() {
        let err = lighting_payload(&config(Mode::Custom, "FFFFFF", 3, 0)).unwrap_err();
        assert!(matches!(err, Error::CableOnly(_)));
        assert!(err.to_string().contains("solo con cable USB"));
    }

    #[test]
    fn sleep_frame_is_cable_packet_head_and_aa55() {
        let payload = sleep_payload(5).unwrap();
        assert_eq!(
            payload,
            [0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0xAA, 0x55]
        );
        let f = frames(CMD_SYSTEM, &payload)[0];
        assert_eq!(&f[..3], &[0x07, 16, 0]);
        assert_eq!(&f[3..19], &payload);
        assert!(checked(&f));
        assert!(sleep_payload(10).is_err());
    }

    #[test]
    fn battery_frame_and_reply() {
        let f = frames(CMD_BATTERY, &[0])[0];
        assert_eq!(&f[..4], &[0x20, 1, 0, 0]);
        assert_eq!(f[31], 0x21);
        assert!(is_ack(&f, &[0x20, 1, 0, 87]));
        assert_eq!(parse_battery(&[0x20, 1, 0, 87]), Some(87));
        assert_eq!(parse_battery(&[0x20, 1, 0, 0]), None);
        assert_eq!(parse_battery(&[0x20, 1, 0, 101]), None);
        assert_eq!(parse_battery(&[0x05, 1, 0, 50]), None);
        assert_eq!(parse_battery(&[0x20, 1]), None);
    }

    #[test]
    fn cable_is_preferred_over_the_receiver() {
        assert_eq!(choose_route(true, true), Some(Route::Cable));
        assert_eq!(choose_route(true, false), Some(Route::Cable));
        assert_eq!(choose_route(false, true), Some(Route::Receiver));
        assert_eq!(choose_route(false, false), None);
    }

    #[test]
    fn ack_needs_the_first_three_bytes() {
        let frame = frames(CMD_CLOCK, &[0u8; 16])[0];
        assert!(is_ack(&frame, &frame));
        assert!(!is_ack(&frame, &[0x0C, 16]));
        assert!(!is_ack(&frame, &[0x0C, 15, 0, 0]));
        let lighting = frames(CMD_LIGHTING, &[0u8; 16])[0];
        assert!(is_ack(&lighting, &[0x05, 16, 0, 0xFF]));
        assert!(!is_ack(&lighting, &[0x05, 16, 1]));
        assert!(!is_ack(&lighting, &frame));
    }
}
