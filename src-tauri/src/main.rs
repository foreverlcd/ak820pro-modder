// Prevents additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    ak820_protocol::legacy_tft::worker_entry();
    // GTK derives the Wayland app_id (and the X11 WM_CLASS) from the program
    // name. Pin it so the compositor matches the window to
    // `ak820pro-modder.desktop` (StartupWMClass=ak820pro-modder) and shows
    // the app icon instead of a generic one, whatever the binary is called.
    #[cfg(target_os = "linux")]
    glib::set_prgname(Some(ak820pro_app_lib::APP_ID));
    ak820pro_app_lib::run()
}
