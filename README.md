# MOMENTUM 4 Control

[Russian version](README.ru.md)

An unofficial desktop control app for the **Sennheiser MOMENTUM 4** over Classic
Bluetooth SPP (RFCOMM) and the GAIA3 protocol. Native **Rust** core, **Tauri**
interface, one codebase for **Windows, macOS and Linux**.

No cloud, no account, no telemetry. The app talks to the headset directly.

## Download — v1.1.1

Get the latest files from the
[releases page](https://github.com/flyingmetaspace/m4-ctl/releases/latest).

| Platform | Files |
| --- | --- |
| Windows 10/11 x64 | `MOMENTUM-4-Control-1.1.1-windows-x64-setup.exe` (installer), `…-m4ctl.exe` |
| macOS 12+ Apple Silicon | `MOMENTUM-4-Control-1.1.1-macos-arm64.dmg` |
| macOS 12+ Intel | `MOMENTUM-4-Control-1.1.1-macos-x64.dmg` |
| Linux x64 | `MOMENTUM-4-Control-1.1.1-linux-x64.AppImage`, `…-linux-x64.tar.gz` (portable) |
| Linux arm64 | `MOMENTUM-4-Control-1.1.1-linux-arm64.AppImage`, `…-linux-arm64.tar.gz` (portable) |

The builds are unsigned. Windows SmartScreen warns on first start; on macOS use
right-click → **Open** (or `xattr -dr com.apple.quarantine "/Applications/MOMENTUM 4 Control.app"`).
macOS asks for Bluetooth permission on first launch — allow it.

## Features

- Automatic connection to paired Sennheiser headphones.
- Noise control: Adaptive, Custom and Off, ANC strength, anti-wind (off, max,
  auto), transparency and auto-pause on transparency.
- Equalizer: 5 bands at the headset's own frequencies, bass boost, sound mode and
  EQ presets (built-in and your own).
- Sound check: A/B compare ±2 dB per range with your own music.
- Behavior: on-head detection, smart pause, touch controls, auto-answer,
  comfort call, tones/voice prompts, auto power-off.
- Multipoint device list and connecting a paired device.
- Rename the headset.
- Sound zones: apply an EQ preset when you arrive at a saved place (local only).
- Tray controls, close-to-tray, single instance, automatic recovery after sleep.
- Diagnostics export with Bluetooth addresses redacted.
- `m4ctl` command line for scripts and hotkeys.

Everything you change is stored in the headset and mostly survives a power cycle.

## Platform support

| Platform | Discovery | Transport |
| --- | --- | --- |
| Windows | WinRT Bluetooth enumeration | WinRT RFCOMM (`Devices.Bluetooth.Rfcomm`) |
| macOS | `IOBluetoothDevice.pairedDevices` (with a recent-devices fallback) | `IOBluetooth` RFCOMM channel opened on a dedicated run-loop thread |
| Linux | BlueZ D-Bus `org.bluez.Device1` | BlueZ `org.bluez.Profile1` client profile for the GAIA UUID |

The GAIA service UUID (`a2129ff3-081b-4c45-8afe-469d9c4842ec`) is resolved by the
platform, so no hard-coded RFCOMM channel is used.

## Requirements

- The headset paired in the system Bluetooth settings.
- Windows 10/11, macOS 12+ or Linux with BlueZ 5 and `bluetoothd` running.
- Linux needs WebKitGTK 4.1 and GTK 3 from the distribution; neither the
  AppImage nor the portable archive bundles them. The Linux builds target
  glibc 2.39 (Ubuntu 24.04), so an older distribution has to build from source.
- To build: Rust 1.89+, Node.js 20+, and the platform webview toolchain.

## Installing

**Windows.** Run the installer. It installs per user without administrator rights
and creates a Start-menu shortcut and an uninstaller.

**macOS.** Open the `.dmg`, drag **MOMENTUM 4 Control** to Applications and launch
it. Allow Bluetooth access when asked.

**Linux (AppImage).**

```bash
chmod +x MOMENTUM-4-Control-1.1.1-linux-x64.AppImage
./MOMENTUM-4-Control-1.1.1-linux-x64.AppImage
```

The AppImage needs FUSE 2. If it is missing, install `libfuse2t64` (Ubuntu 24.04)
or `libfuse2`, or run the file with `--appimage-extract-and-run`. It is built on
Ubuntu 24.04 and needs glibc 2.39 or newer.

**Linux (portable archive).**

```bash
tar -xzf MOMENTUM-4-Control-1.1.1-linux-x64.tar.gz
cd MOMENTUM-4-Control-1.1.1-linux-x64
./momentum-control
```

Put `momentum-control` and `m4ctl` somewhere on `PATH` and install
`momentum-control.desktop` and `momentum-control.png` if you want a menu entry.

Runtime packages: `libwebkit2gtk-4.1-0`, `libgtk-3-0t64`, `libsoup-3.0-0`,
`libayatana-appindicator3-1`. For builds add:
`libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev
libayatana-appindicator3-dev pkg-config build-essential`.

Pair the headphones first (desktop Bluetooth settings or `bluetoothctl`); the app
does not put the headset into pairing mode.

## Command line

`m4ctl` ships with the app (on Windows it is next to the installer output).

```bash
m4ctl status
m4ctl status --json
m4ctl battery
m4ctl mode toggle          # Transparency <-> ANC, handy for a hotkey
m4ctl strength 80          # ANC strength, 100 = strongest
m4ctl antiwind auto
m4ctl preset Music
m4ctl eq 3.5,1,0,2,1.5
m4ctl bass on
m4ctl onhead on
m4ctl autooff 30
m4ctl rename "My headphones"
m4ctl peers --json
```

`m4ctl help` lists every command.

## Development

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

cd ui
npm install
npm run tauri:dev
```

`npm run tauri:dev` compiles the Rust host, starts Vite and opens the window.

### Linux build dependencies

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  librsvg2-dev libayatana-appindicator3-dev patchelf file pkg-config build-essential
cargo build -p m4-cli          # CLI only, no GUI dependencies
cd ui && npm install && npm run tauri:build
```

## Releases

Pushing a tag like `v1.1.1` runs `.github/workflows/build.yml` on Blacksmith
runners and publishes a GitHub release with:

- the Windows NSIS installer and `m4ctl.exe`;
- a macOS `.dmg` built natively on Apple Silicon and on Intel;
- Linux `AppImage` and portable `tar.gz` for x64 and arm64.

The same workflow runs the Rust and UI test suite on every push and pull request.

## Project layout

```
crates/
  m4-protocol/   GAIA framing, command catalog, payload codecs (no I/O)
  m4-transport/  SPP transports (WinRT, IOBluetooth, BlueZ) + discovery + mock
  m4-core/       queue, state, verified transaction service, presets, zones
  m4-cli/        m4ctl
ui/              React frontend + src-tauri host (Tauri v2)
docs/            protocol notes
```

The official app's device model (`app/src/main/assets/app/m4.json`) was used as
the protocol reference; see [`docs/protocol.md`](docs/protocol.md).

## Tests

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd ui; npm run typecheck; npm run build
```

The core tests run against a scripted mock transport, so they are deterministic
and need no headset.

## Limitations

- Written and tested for firmware 3.37.3/3.38.3; other versions are read-only
  until their features are verified.
- Destructive commands (firmware update, factory reset, deleting pairings) are
  blocked on purpose.
- One headset at a time. The phone's Smart Control app uses the same channel.
- Sound zones need a location provider; it is available on Windows only.
- macOS and Linux builds are unsigned in this release.

## Privacy

The app talks to the headset over Bluetooth and writes settings, presets and logs
to the platform application-data directory. Diagnostics exports have Bluetooth
addresses and device names redacted before saving. Nothing is sent over the
network.

## Disclaimer

This project is not affiliated with Sennheiser or Sonova. The protocol was
reconstructed empirically and may differ between firmware versions. Use at your
own risk.

## License

[MIT License](LICENSE)
