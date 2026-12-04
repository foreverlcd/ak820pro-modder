//! "Iniciar con la sesión": an XDG autostart entry in
//! `$XDG_CONFIG_HOME/autostart/ak820pro-modder.desktop` that starts the app
//! hidden in the tray. Plasma, GNOME and most other desktops honour it.

use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "ak820pro-modder.desktop";

/// Contents of the autostart entry. `exec` is the binary to run (the
/// packaged `ak820pro-app` is on PATH; a development build passes its
/// absolute path).
pub fn desktop_entry(exec: &str) -> String {
    let exec = if exec.contains(' ') {
        format!("\"{exec}\"")
    } else {
        exec.to_string()
    };
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=AK820 Pro Modder (bandeja)\n\
         Comment=Sincroniza la hora del teclado AK820 Pro y ofrece accesos rápidos en la bandeja\n\
         Exec={exec} --tray\n\
         Icon={icon}\n\
         Terminal=false\n\
         NoDisplay=true\n\
         X-GNOME-Autostart-enabled=true\n\
         X-KDE-autostart-phase=2\n",
        icon = crate::APP_ID,
    )
}

pub fn path_in(config_home: &Path) -> PathBuf {
    config_home.join("autostart").join(FILE_NAME)
}

pub fn default_path() -> Option<PathBuf> {
    crate::settings::config_home().map(|c| path_in(&c))
}

/// Enabled when our entry exists and is not switched off with `Hidden=true`
/// (how desktops record "disabled" when the user toggles it in their own
/// autostart settings).
pub fn is_enabled_at(path: &Path) -> bool {
    match std::fs::read_to_string(path) {
        Ok(text) => !text
            .lines()
            .any(|l| l.trim().eq_ignore_ascii_case("hidden=true")),
        Err(_) => false,
    }
}

pub fn set_enabled_at(path: &Path, enabled: bool, exec: &str) -> std::io::Result<()> {
    if enabled {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, desktop_entry(exec))
    } else {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}

/// The command for `Exec=`: the installed name when this binary is the
/// one on PATH (`/usr/bin`), else this binary's absolute path.
pub fn exec_command() -> String {
    let installed = Path::new("/usr/bin/ak820pro-app");
    match std::env::current_exe() {
        Ok(exe) if exe != installed => exe.to_string_lossy().into_owned(),
        _ => "ak820pro-app".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_starts_in_tray() {
        let entry = desktop_entry("ak820pro-app");
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("\nExec=ak820pro-app --tray\n"));
        assert!(entry.contains("\nType=Application\n"));
        assert!(entry.contains("\nIcon=ak820pro-modder\n"));
        assert!(desktop_entry("/opt/my app/ak820pro-app")
            .contains("Exec=\"/opt/my app/ak820pro-app\" --tray"));
    }

    #[test]
    fn enable_disable_round_trip() {
        let home = std::env::temp_dir().join(format!("ak820-autostart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let path = path_in(&home);
        assert_eq!(path, home.join("autostart/ak820pro-modder.desktop"));
        assert!(!is_enabled_at(&path));
        set_enabled_at(&path, true, "ak820pro-app").unwrap();
        assert!(is_enabled_at(&path));
        // A desktop that disables the entry in place.
        std::fs::write(&path, desktop_entry("ak820pro-app") + "Hidden=true\n").unwrap();
        assert!(!is_enabled_at(&path));
        set_enabled_at(&path, false, "ak820pro-app").unwrap();
        assert!(!path.exists());
        // Disabling twice is fine.
        set_enabled_at(&path, false, "ak820pro-app").unwrap();
        std::fs::remove_dir_all(&home).unwrap();
    }
}
