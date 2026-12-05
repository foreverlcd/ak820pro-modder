use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("HID error: {0}")]
    Hid(#[from] hidapi::HidError),

    #[error(
        "No permission to open {path}. Install the udev rule shipped in \
         packaging/arch/70-ak820.rules (the ak820pro-modder package puts it in \
         /usr/lib/udev/rules.d/), then run `sudo udevadm control --reload` and \
         `sudo udevadm trigger`, or re-plug the keyboard"
    )]
    PermissionDenied { path: String },

    #[error("Device not found (VID=0x{vid:04x}, interface={interface})")]
    DeviceNotFound { vid: u16, interface: i32 },

    #[error("Frame too long: {len} bytes (max {max})")]
    FrameTooLong { len: usize, max: usize },

    #[error("Unexpected response: {0}")]
    UnexpectedResponse(String),

    /// The 2.4 GHz receiver did not echo a frame. Shown to the user as is,
    /// hence Spanish: a sleeping keyboard is the usual cause.
    #[error(
        "El receptor 2.4G no confirmó la orden. El teclado puede estar dormido: \
         pulse una tecla e inténtelo de nuevo."
    )]
    ReceiverNoAck,

    /// A feature the 2.4 GHz receiver cannot carry (the vendor software
    /// can't either). Shown to the user as is.
    #[error("{0}: disponible solo con cable USB")]
    CableOnly(&'static str),

    #[error("Feature not yet implemented: {0}")]
    NotImplemented(&'static str),

    #[error("Value out of range for {field}: {value} (max {max})")]
    OutOfRange {
        field: &'static str,
        value: i64,
        max: i64,
    },

    #[error("Macro {macro_id} is too large: {size} bytes (limit {limit})")]
    MacroTooLarge {
        macro_id: u8,
        size: usize,
        limit: usize,
    },
}

pub type Result<T> = std::result::Result<T, Error>;

/// Map a failed `open_path` on `path` to [`Error::PermissionDenied`] when the
/// OS refused access (hidraw node without a `uaccess` udev rule), so callers
/// get an actionable message instead of a bare hidapi string.
pub(crate) fn map_open_error(path: &str, err: hidapi::HidError) -> Error {
    if err
        .to_string()
        .to_ascii_lowercase()
        .contains("permission denied")
    {
        Error::PermissionDenied {
            path: path.to_string(),
        }
    } else {
        Error::Hid(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_denied_open_mentions_udev_rule() {
        let err = map_open_error(
            "/dev/hidraw4",
            hidapi::HidError::HidApiError {
                message: "Failed to open a device with path '/dev/hidraw4': Permission denied"
                    .into(),
            },
        );
        let text = err.to_string();
        assert!(matches!(err, Error::PermissionDenied { .. }));
        assert!(text.contains("/dev/hidraw4") && text.contains("70-ak820.rules"));
    }

    #[test]
    fn other_open_errors_stay_hid_errors() {
        let err = map_open_error(
            "/dev/hidraw4",
            hidapi::HidError::HidApiError {
                message: "No such file or directory".into(),
            },
        );
        assert!(matches!(err, Error::Hid(_)));
    }
}
