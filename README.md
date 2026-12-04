<div align="center">

# AK820 Pro Modder (Arch)

Arch Linux build of [AK820 Pro Modder](https://github.com/wsclx/ak820pro-modder)
by [@wsclx](https://github.com/wsclx): control software for the
Epomaker / Ajazz AK820 Pro keyboard.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%202-24C8DB)](https://tauri.app)
[![Arch Linux](https://img.shields.io/badge/Arch%20Linux-KDE%20Plasma%20Wayland-1793D1)](packaging/arch/PKGBUILD)

</div>

> **This is a fork.** The original project, its protocol work and most of
> the code are by [wsclx and contributors](https://github.com/wsclx/ak820pro-modder)
> and are MIT-licensed ([LICENSE](LICENSE), unchanged). This branch (`arch`)
> strips the macOS-only parts (Now Playing, audio-reactive lighting, iCloud
> sync, AppleScript automations, Mac-side remapping) and adds Arch Linux
> packaging. Report protocol findings upstream.

## Arch Linux quick start

### Build and install the package

```bash
cd packaging/arch
makepkg -si            # builds the committed `arch` branch of this checkout
```

`makedepends`: `cargo git nodejs pnpm`; runtime: `webkit2gtk-4.1 gtk3
systemd-libs` and friends (see the PKGBUILD). The package installs:

| Path | What |
|---|---|
| `/usr/bin/ak820pro-app` | the desktop app (window class / Wayland app_id `ak820pro-modder`) |
| `/usr/bin/ak820` | the command-line tool |
| `/usr/share/applications/ak820pro-modder.desktop`, `/usr/share/icons/hicolor/*/apps/ak820pro-modder.png` | launcher and icons |
| `/usr/lib/udev/rules.d/70-ak820.rules` | hidraw access for the logged-in user (`uaccess`) and the clock-sync trigger |
| `/usr/lib/systemd/user/ak820-clock-sync.service` | sets the keyboard clock when the keyboard is connected |

### udev: access without root

The rule gives the logged-in user access to the keyboard's `/dev/hidraw*`
nodes for `0c45:8009`, `0c45:800a`, `0c45:fefe` (Bluetooth) and the
2.4 GHz receiver `0c45:fdfd`. After installing, apply it once:

```bash
sudo udevadm control --reload
sudo udevadm trigger --action=change --subsystem-match=hidraw
```

If the app says *"No permission to open /dev/hidrawN"*, the rule is not
active yet (re-plug the keyboard).

### Clock sync on connect

The same rule asks your systemd user instance to start
`ak820-clock-sync.service` (a oneshot running `ak820 clock`) whenever the
keyboard (cable) or its 2.4 GHz receiver (`0c45:fdfd`) is plugged in,
and once at login if it is already connected. Over the receiver the
clock goes through its `0xFF60` interface (32-byte reports, command
`0C`). Nothing needs enabling; re-plug the keyboard after installing.

### Tray

`ak820pro-app --tray` starts with only a tray icon (StatusNotifierItem,
shown by Plasma's system tray). Its menu opens the window, re-applies one
of the last four lighting settings or turns the lighting off, and syncs
the clock; the tooltip shows how the keyboard is connected. While it
runs it re-syncs the clock a few seconds after resume from suspend, once
a day and when the UTC offset changes (DST, time zone). Closing the
window keeps the tray (switch it off under *Aplicación*); the app then
restarts itself without its webview, using about 60 MB.
*Aplicación → Iniciar con la sesión* writes
`~/.config/autostart/ak820pro-modder.desktop` to start it at login.

```bash
systemctl --user daemon-reload                       # pick up the new unit
journalctl --user -u ak820-clock-sync.service        # what it did
systemctl --user start ak820-clock-sync.service      # run it by hand
systemctl --user mask ak820-clock-sync.service       # turn it off
```

### Build without packaging

```bash
pnpm install --frozen-lockfile
pnpm tauri build --no-bundle          # target/release/ak820pro-app
cargo build --release -p ak820-cli    # target/release/ak820
```

See [`docs/INSTALL.md`](docs/INSTALL.md) for details and troubleshooting.

> **Marca / Trademark:** el icono es el logotipo de Ajazz, marca de su titular,
> no cubierta por la licencia MIT; solo identifica el dispositivo compatible.
> Ver [`assets/brand/TRADEMARKS.md`](assets/brand/TRADEMARKS.md).

## Features (this build)

- **Lighting:** all 20 effects of the official driver, with colour,
  second colour, brightness, speed and direction, plus a clickable
  keyboard for per-key colours. On family-B boards changes are written
  only when you press Apply.
- **Display:** twelve generated presets (family A) or your own PNG, JPEG
  or GIF (both families, family B after a confirmation); clock sync for
  the stock clock page.
- **System:** battery, sleep timer, clock; firmware, profile and game
  mode on family A.
- **Themes:** Plasma (default, Breeze Dark with the Arch blue), Panel
  (instrument panel with seven-segment readouts) and Ámbar (warm greys,
  amber accent); switch under *Aplicación*. The UI is in Spanish.
- **Keymap and macros:** stored on the keyboard, family A only. On boards
  that don't support them (family B) the tabs are hidden.
- **Presets:** curated lighting (and, on family A, key-override) bundles.
- **CLI:** everything that talks to the keyboard, scriptable, `--json`.

## Status (upstream)

Version 0.7.0-beta, plus unreleased changes on `main`. Most features have
been tested on one keyboard: an ISO-DE AK820 Pro on firmware 1.07. Anything not tested on hardware is
marked as such below and in the [CHANGELOG](CHANGELOG.md).

This is beta software that writes to the keyboard. Nothing has been
bricked so far, but there is no warranty. [`SECURITY.md`](SECURITY.md)
lists the recovery options.

## Supported keyboards

AK820 Pro boards come in two firmware families. You can't tell them apart
by USB ID or firmware number, only by the HID interfaces they expose. The
app checks this when it connects.

| | Family A | Family B |
|---|---|---|
| How it shows up | `0C45:8009` or `0C45:800A`, control on usage page `0xFF68`, display on `0xFF67` | `0C45:800A` or `0C45:8009`, control on `0xFF13` (feature reports), display on `0xFF68` |
| Seen on | ISO-DE, firmware 1.07 (our test board) | ANSI boards, e.g. firmware 1.10 and 1.14 |
| Lighting, 20 effects | yes | yes, written only when you press Apply |
| Per-key colours | yes | yes, ANSI layout |
| Key remapping, Fn layer | yes, stored on the keyboard | not decoded (tab hidden) |
| Macros | yes, stored on the keyboard | not decoded (tab hidden) |
| Display: presets, images, GIFs | yes | images and GIFs, after a confirmation |
| Clock sync | yes (not yet tested on hardware) | yes |
| Sleep timer, battery | yes | yes |
| Tested on hardware | yes, apart from the newest changes marked in the CHANGELOG | by the contributors who wrote the support, not yet on this build |

On family B every lighting and display change is stored in the
keyboard's flash. Flash survives a limited number of writes, so the app
never writes there on its own: no live preview while dragging a slider,
no automatic re-upload of the display. See
[`docs/MACOS-800A.md`](docs/MACOS-800A.md) (upstream family-B notes,
measured on macOS; the protocol is the same on Linux) for details.

Physical layouts: ISO-DE is verified. ANSI, ISO-UK, ISO-ES and ISO-FR can
be picked in the sidebar but haven't been checked against real keyboards
yet ([#7](https://github.com/wsclx/ak820pro-modder/issues/7)). JIS is not
supported ([#5](https://github.com/wsclx/ak820pro-modder/issues/5)).

## Command line

```bash
cargo build -p ak820-cli --release
./target/release/ak820 clock                      # set the keyboard clock (both families)
./target/release/ak820 list                       # HID interfaces and their roles
./target/release/ak820 capabilities               # what this board's firmware supports
./target/release/ak820 info                       # firmware, battery, profile
./target/release/ak820 lighting set --mode static --color FF00AA
./target/release/ak820 rgb fill --color 00FF80    # all keys one colour
./target/release/ak820 tft sync-time              # set the keyboard clock
./target/release/ak820 tft upload cat.gif --dry-run
```

`ak820 --help` lists every command; add `--json` for machine-readable
output.

## Known issues

- On the upstream test board the display showed a preset only in its upper half ([#1](https://github.com/wsclx/ak820pro-modder/issues/1)), and some animations show horizontal noise lines ([#2](https://github.com/wsclx/ak820pro-modder/issues/2)).
- GIF frame timing may be off: several community projects use 2 ms per unit where we use 5 ms.
- Only one family-B board (ANSI, firmware 1.14, `0c45:8009`) has been used with this Arch build.

## Project layout

```
crates/ak820-protocol/   Protocol library: device detection, both firmware families, all commands
crates/ak820-cli/        The `ak820` command-line tool
src-tauri/               Desktop app backend: Tauri commands, presets, TFT writer
src/                     React + TypeScript frontend, one file per tab in src/views/
packaging/arch/          PKGBUILD, desktop file, udev rule, systemd user unit
docs/                    Protocol, architecture, install notes, upstream engineering log
```

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) explains the layering;
[`docs/HANDOFF.md`](docs/HANDOFF.md) is the long engineering log with
the pitfalls we ran into.

## Hardware notes

| Part | Detail |
|---|---|
| MCU | HFD80CP100 (Sonix SN32F299 clone), 6 × 15 matrix |
| Wireless | WCH CH582F, Bluetooth 5.1 and 2.4 GHz |
| Flash | PY25Q128HA, 16 MB SPI: firmware, settings, display frames |
| Display | NFP085B-10AF, 0.85″, 128 × 128, GC9107 controller |
| Bootloader | hidden pads under the spacebar, ISP mode `0C45:7140` |

Hardware identification is from [fpb/ajazz-ak820-pro](https://github.com/fpb/ajazz-ak820-pro).

## Contributing

Help is welcome, and some of it needs nothing more than a keyboard:

- If you have a family-B board, run the test plan in [#14](https://github.com/wsclx/ak820pro-modder/pull/14) and report what works.
- If you have an ANSI, ISO-UK, ISO-ES, ISO-FR or JIS board, check that the keys in the Keymap view sit where your keycaps are.
- With a Windows machine you can record USB captures of the official tool, especially for the display and the knob.
- For code, the open [issues](https://github.com/wsclx/ak820pro-modder/issues) are a good start.

[`CONTRIBUTING.md`](CONTRIBUTING.md) describes the setup, the checks a PR
has to pass and how to test write paths safely. Please follow the
[Code of Conduct](CODE_OF_CONDUCT.md). Security problems go through a
private advisory, see [`SECURITY.md`](SECURITY.md).

## Credits

The upstream project is maintained by [@wsclx](https://github.com/wsclx).
Contributions so far:

- [@adamauthor](https://github.com/adamauthor) wrote the family-B support (`0C45:800A` / `0xFF13`): the feature-report transport, image and GIF upload, lighting, clock, sleep and battery, and the Mac-side key remapping and macros. Their measurements showed that a write must be committed before it is closed, and that lighting changes survive a power cycle ([#12](https://github.com/wsclx/ak820pro-modder/pull/12)).
- [@vespovios](https://github.com/vespovios) found the display slot that keeps family-B uploads visible and decoded the ANSI per-key colour bank. [`docs/COMPATIBILITY.md`](docs/COMPATIBILITY.md) and [`docs/PER-KEY-RGB.md`](docs/PER-KEY-RGB.md) come from their fork.
- [@0x5k](https://github.com/0x5k) reported the timeout on an ANSI board ([#8](https://github.com/wsclx/ak820pro-modder/issues/8)) that started the family-B work.

Earlier and parallel work we built on or checked against:

- [gohv/EPOMAKER-Ajazz-AK820-Pro](https://github.com/gohv/EPOMAKER-Ajazz-AK820-Pro), a Linux port in Rust. Its encoder layout was our starting point; its lighting packets turned out not to work on our board.
- [TaxMachine/ajazz-keyboard-software-linux](https://github.com/TaxMachine/ajazz-keyboard-software-linux), for its approach to parsing USB captures.
- [fpb/ajazz-ak820-pro](https://github.com/fpb/ajazz-ak820-pro), for the hardware identification above.
- [fromagge/ak820-screen](https://github.com/fromagge/ak820-screen), [gha-projects/ak820-mac](https://github.com/gha-projects/ak820-mac), [allshouldbeready/ak820-pro-macos](https://github.com/allshouldbeready/ak820-pro-macos) and [DarkTiengo/ak820ctl](https://github.com/DarkTiengo/ak820ctl), whose protocol notes we compared ours against (the 35 ms command pause, the display slot, frame timing); see [`docs/research/2026-10-25-board-scan.md`](docs/research/2026-10-25-board-scan.md).
- [SonixQMK](https://github.com/SonixQMK), which keeps the option of QMK firmware for this chip family open.

## License

[MIT](LICENSE) © wsclx
