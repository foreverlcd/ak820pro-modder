//! Explicit feature availability for the two incompatible wire protocols.
use crate::device::DeviceProtocol;
use crate::receiver::Route;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct DeviceCapabilities {
    pub protocol: DeviceProtocol,
    /// How the keyboard is attached: the cable, or the 2.4 GHz receiver.
    pub link: Route,
    pub lighting: bool,
    pub clock_sync: bool,
    pub sleep_timer: bool,
    pub device_info: bool,
    pub game_mode: bool,
    pub keymap: bool,
    pub fn_keymap: bool,
    pub macros: bool,
    pub per_key_rgb: bool,
    pub tft_builtin: bool,
    /// Image/GIF upload to the screen.
    pub tft_upload: bool,
}

impl DeviceCapabilities {
    pub fn for_protocol(protocol: DeviceProtocol) -> Self {
        let web = protocol == DeviceProtocol::WebOutput;
        Self {
            protocol,
            link: Route::Cable,
            lighting: true,
            // Family A via cmd 52, family B via the 04 28 transaction.
            clock_sync: true,
            sleep_timer: true,
            device_info: web,
            game_mode: web,
            keymap: web,
            fn_keymap: web,
            macros: web,
            per_key_rgb: true,
            tft_builtin: web,
            tft_upload: true,
        }
    }

    /// Through the 2.4 GHz receiver: global lighting and the clock (the sleep
    /// timer stays cable-only until its layout is verified), in the feature-report packet layout. Key remapping and
    /// macros exist there (commands 10/12/09) but are not implemented here.
    pub fn for_receiver() -> Self {
        Self {
            protocol: DeviceProtocol::LegacyFeature,
            link: Route::Receiver,
            lighting: true,
            clock_sync: true,
            sleep_timer: false,
            device_info: false,
            game_mode: false,
            keymap: false,
            fn_keymap: false,
            macros: false,
            per_key_rgb: false,
            tft_builtin: false,
            tft_upload: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn web_features_stay_enabled_and_legacy_does_not_invent_support() {
        let web = DeviceCapabilities::for_protocol(DeviceProtocol::WebOutput);
        assert!(
            web.lighting
                && web.clock_sync
                && web.device_info
                && web.game_mode
                && web.keymap
                && web.fn_keymap
                && web.macros
                && web.per_key_rgb
                && web.tft_builtin
        );
        let legacy = DeviceCapabilities::for_protocol(DeviceProtocol::LegacyFeature);
        assert!(legacy.lighting && legacy.clock_sync && legacy.sleep_timer);
        assert!(legacy.per_key_rgb && !legacy.tft_builtin);
        assert!(!legacy.keymap && !legacy.macros && !legacy.game_mode);
        assert!(web.link == Route::Cable && legacy.link == Route::Cable);
        assert!(web.tft_upload && legacy.tft_upload);
    }

    #[test]
    fn receiver_carries_lighting_sleep_and_clock_only() {
        let rx = DeviceCapabilities::for_receiver();
        assert_eq!(rx.link, Route::Receiver);
        assert!(rx.lighting && rx.clock_sync);
        assert!(!rx.sleep_timer, "sleep stays cable-only until verified over the receiver");
        assert!(!rx.per_key_rgb && !rx.tft_upload && !rx.tft_builtin);
        assert!(!rx.keymap && !rx.fn_keymap && !rx.macros && !rx.game_mode && !rx.device_info);
    }
}
