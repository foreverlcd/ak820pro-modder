# Installing AK820 Pro Modder (Arch)

This branch targets Arch Linux (tested on KDE Plasma 6, Wayland). The
upstream project, which also covers macOS, is
[wsclx/ak820pro-modder](https://github.com/wsclx/ak820pro-modder).

## Package (recommended)

```bash
cd packaging/arch
makepkg -si
```

The PKGBUILD clones the committed `arch` branch of this checkout (set
`_repo` / `_branch` in the environment to build something else), runs
`pnpm install --frozen-lockfile`, `tauri build --no-bundle` and
`cargo build --release -p ak820-cli`, runs the protocol and CLI tests,
and installs:

- `/usr/bin/ak820pro-app` and `/usr/bin/ak820`
- `/usr/share/applications/ak820pro-modder.desktop` and hicolor icons
  named `ak820pro-modder`
- `/usr/lib/udev/rules.d/70-ak820.rules`
- `/usr/lib/systemd/user/ak820-clock-sync.service`
- the MIT license under `/usr/share/licenses/ak820pro-modder/`

After installing:

```bash
sudo udevadm control --reload
sudo udevadm trigger --action=change --subsystem-match=hidraw
systemctl --user daemon-reload
```

Then re-plug the keyboard; that also runs the first clock sync.

## Prerequisites for building by hand

```bash
sudo pacman -S --needed cargo nodejs pnpm git webkit2gtk-4.1 gtk3
```

`rust-toolchain.toml` pins Rust 1.90.0 for upstream CI. The system
`cargo` from the `rust` package ignores it; with rustup, set
`RUSTUP_TOOLCHAIN=stable` to use your stable toolchain instead.

```bash
pnpm install --frozen-lockfile
pnpm tauri build --no-bundle          # target/release/ak820pro-app
cargo build --release -p ak820-cli    # target/release/ak820
```

To get the right icon for a hand-built binary, copy
`packaging/arch/ak820pro-modder.desktop` to `~/.local/share/applications/`
and point `Exec=` and `Icon=` at the binary and `src-tauri/icons/icon.png`.
Keep the file name and `StartupWMClass=ak820pro-modder`: the app sets its
Wayland app_id to `ak820pro-modder`, and that is how KWin finds the icon.

## Keyboard access (udev)

The app and the CLI talk to `/dev/hidraw*`. `70-ak820.rules` tags the
keyboard's hidraw nodes with `uaccess`, which gives the user logged in at
the seat read/write access. IDs covered: `0c45:8009`, `0c45:800a`,
`0c45:fefe` (Bluetooth) and the 2.4 GHz receiver `0c45:fdfd`. The ISP
bootloader `0c45:7140` is deliberately excluded.

Without the rule, opening the keyboard fails with *"No permission to open
/dev/hidrawN. Install the udev rule …"*. Check with `ls -l /dev/hidraw*`
and `getfacl /dev/hidrawN`: your user should be listed.

## Clock sync on connect

The udev rule tags the keyboard's USB device with `TAG+="systemd"` and
`ENV{SYSTEMD_USER_WANTS}+="ak820-clock-sync.service"`. Every user systemd
instance then starts the unit when the keyboard appears, and once at login
when it is already plugged in. The unit waits two seconds for the hidraw
nodes, runs `ak820 clock`, and retries a few times on failure.

```bash
journalctl --user -u ak820-clock-sync.service   # log (stderr, no colours)
systemctl --user start ak820-clock-sync.service # run now
systemctl --user mask ak820-clock-sync.service  # disable
```

`ak820 clock` exits non-zero when the keyboard is missing or can't be
opened, so failures show up in `systemctl --user status`.

## Development mode

```bash
pnpm tauri:dev
```

This builds the frontend into `dist/` and starts the app against those
static files. `pnpm dev` alone is fine for layout work in a browser,
without access to the keyboard.

## Tests

```bash
cargo test --workspace
pnpm build          # tsc -b + vite build
```

## First check with the keyboard

```bash
ak820 list           # interfaces and which one is control / display
ak820 capabilities   # firmware family and supported features
ak820 clock --dry-run
```

## Troubleshooting

| Symptom | Likely cause | Fix |
|---|---|---|
| "No permission to open /dev/hidrawN" | udev rule missing or not applied | install the package, reload udev, re-plug |
| Generic "W" icon in the task bar | desktop file name or `StartupWMClass` doesn't match `ak820pro-modder` | use `packaging/arch/ak820pro-modder.desktop` |
| "Another keyboard operation is running" (family B) | an image upload is still running | wait until it finishes, then retry |
| Remapped F-row keys send media keys (family A) | the Mac / Win switch on the back is on Mac | switch the keyboard to Win, or use the Fn layer |
| Clock sync unit fails right after plugging in | hidraw nodes not ready yet | it retries; check `journalctl --user -u ak820-clock-sync` |

More background is in the upstream engineering log, [`HANDOFF.md`](HANDOFF.md).
