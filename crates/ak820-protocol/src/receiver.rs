//! The 2.4 GHz receiver (`0C45:FDFD`) and clock sync that works over cable
//! or receiver.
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
//!
//! Source: gha-projects/ak820-mac (MIT), `ak820.py` and
//! `docs/receptor-24g.md` at `abd46c4`, which took it from the vendor
//! driver; DarkTiengo/ak820ctl reports the clock over the receiver working
//! on hardware. The receiver also answers while the keyboard itself is
//! asleep, so an ack proves delivery to the receiver, not to the keyboard.

use crate::commands::clock::TftDateTime;
use crate::{Error, Result};
use hidapi::{HidApi, HidDevice};
use serde::Serialize;
use std::time::Duration;
use tracing::{debug, info};

pub const RECEIVER_PID: u16 = 0xFDFD;
pub const RECEIVER_USAGE_PAGE: u16 = 0xFF60;
pub const FRAME_LEN: usize = 32;
const CHUNK_DATA: usize = 28;
pub const CMD_CLOCK: u8 = 0x0C;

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

/// The 16 clock bytes sent through the receiver.
pub fn clock_payload(now: &TftDateTime) -> Result<[u8; 16]> {
    let cable = crate::legacy::clock_packet(now)?;
    let mut data = [0u8; 16];
    data[..14].copy_from_slice(&cable[..14]);
    data[10] = now.weekday;
    data[14..].copy_from_slice(&[0xAA, 0x55]);
    Ok(data)
}

/// Does `reply` acknowledge `frame`?
pub fn is_ack(frame: &[u8; FRAME_LEN], reply: &[u8]) -> bool {
    reply.len() >= 3 && reply[..3] == frame[..3]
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

fn send(device: &HidDevice, frame: &[u8; FRAME_LEN]) -> Result<()> {
    let mut wire = [0u8; FRAME_LEN + 1];
    wire[1..].copy_from_slice(frame);
    for attempt in 1..=WRITE_ATTEMPTS {
        device.write(&wire)?;
        std::thread::sleep(Duration::from_millis(5));
        let mut reply = [0u8; 64];
        for _ in 0..ACK_POLLS {
            let n = device.read_timeout(&mut reply, ACK_POLL_MS)?;
            if n > 0 && is_ack(frame, &reply[..n]) {
                return Ok(());
            }
        }
        debug!(attempt, "receiver did not echo frame");
    }
    Err(Error::UnexpectedResponse(
        "The 2.4 GHz receiver did not acknowledge; is the keyboard on and in 2.4G mode? \
         Press a key to wake it"
            .into(),
    ))
}

/// Set the keyboard clock through the receiver at `path`.
pub fn sync_clock(api: &HidApi, path: &str, now: &TftDateTime) -> Result<()> {
    let device = api
        .open_path(&std::ffi::CString::new(path).unwrap())
        .map_err(|e| crate::error::map_open_error(path, e))?;
    let _guard = crate::legacy::TransactionLock::acquire(RECEIVER_PID)?;
    for frame in frames(CMD_CLOCK, &clock_payload(now)?) {
        send(&device, &frame)?;
    }
    info!(?now, "clock set through the 2.4 GHz receiver");
    Ok(())
}

/// Which link a clock sync went over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockRoute {
    Cable,
    Receiver,
}

/// Set the keyboard clock over the cable (control interface) if the
/// keyboard is attached that way, else through the 2.4 GHz receiver.
pub fn sync_clock_auto(now: &TftDateTime) -> Result<ClockRoute> {
    match crate::Connection::open_control() {
        Ok(connection) => {
            connection.set_tft_datetime(now)?;
            return Ok(ClockRoute::Cable);
        }
        Err(Error::DeviceNotFound { .. }) => {}
        Err(e) => return Err(e),
    }
    sync_clock_receiver_only(now)
}

/// The receiver half of [`sync_clock_auto`], for callers that already
/// tried the cable themselves.
pub fn sync_clock_receiver_only(now: &TftDateTime) -> Result<ClockRoute> {
    let api = HidApi::new()?;
    let path = find(&api).ok_or(Error::DeviceNotFound {
        vid: crate::VENDOR_ID,
        interface: crate::CONTROL_INTERFACE,
    })?;
    sync_clock(&api, &path, now)?;
    Ok(ClockRoute::Receiver)
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[test]
    fn ack_needs_the_first_three_bytes() {
        let frame = frames(CMD_CLOCK, &[0u8; 16])[0];
        assert!(is_ack(&frame, &frame));
        assert!(!is_ack(&frame, &[0x0C, 16]));
        assert!(!is_ack(&frame, &[0x0C, 15, 0, 0]));
    }
}
