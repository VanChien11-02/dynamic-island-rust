<div align="center">

# Dynamic Island Rust

**English** · [Tiếng Việt](README.vi.md)

**A lightweight, native desktop companion for Windows 10.**

Media controls · Pomodoro · System monitor · Daily agenda · Bluetooth

[![Rust](https://img.shields.io/badge/Rust-native-orange?logo=rust)](https://www.rust-lang.org/)
[![Windows](https://img.shields.io/badge/Windows-10%20x64-0078D4?logo=windows)](https://www.microsoft.com/windows)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/VanChien11-02/dynamic-island-rust)](https://github.com/VanChien11-02/dynamic-island-rust/releases/latest)
[![CI](https://github.com/VanChien11-02/dynamic-island-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/VanChien11-02/dynamic-island-rust/actions/workflows/ci.yml)

[Download for Windows](https://github.com/VanChien11-02/dynamic-island-rust/releases/latest) · [Features](#features) · [Build from source](#build-from-source)

</div>

A Dynamic Island-inspired overlay built from scratch in Rust and Win32. It stays compact when idle and expands on hover, bringing useful controls into one unobtrusive place without a heavyweight browser UI.

## Demo

![20-second Dynamic Island launch video](images/demo.gif)

[Watch or download the MP4 demo](images/demo.mp4).

The launch video shows the v0.7.2 release. The screenshots below show the current development branch, including the adaptive album backdrop, clock-style Pomodoro, four core tabs and contextual Bluetooth tab. Build from source for these unreleased changes. The demo uses illustrative media, tasks, calendar entries and system statistics; no personal desktop data is included.

## Features

| | |
| --- | --- |
| **Media** | Square artwork and an album-derived diagonal gradient in compact and expanded modes; fixed compact title with ellipsis and marquee for long titles only in expanded Media, playback controls, seeking when supported by the Windows media session and volume controls. |
| **Pomodoro** | A circular countdown dial with remaining-time ring, tick marks, exact time, distinct Focus/Break colors and separate play/pause and reset controls. Configurable durations, compact live countdown and completion notification. |
| **System** | CPU, RAM and disk usage; samples only while the panel is open. |
| **Today** | Daily agenda, local tasks, dates and optional reminders, direct delete/Undo for completed tasks, read-only Windows Calendar integration where available. |
| **Bluetooth** | A contextual tab appears only while a device is connected; shows connected names and battery percentages when Windows reports them. Manual refresh, with a 30-second refresh only while the tab is open. |
| **Desktop experience** | Drag the overlay, reset its position, pin it open, hide it in fullscreen and use the system tray to show/hide or exit. |

Compact live activities show media, focus or the clock. First playback and a new media title automatically expand the panel briefly; pausing and resuming the same content does not. The tray checkbox **Auto-expand new media** enables/disables this behavior and saves the preference. Four core icon-only tabs (plus Bluetooth when connected) use a short slide/fade transition; controls are guarded until the animation settles. Power, USB, Bluetooth connection/disconnection (including device name when available), volume and default audio-output changes can trigger transient notifications.

## Screenshots

| Media | Pomodoro |
| :---: | :---: |
| ![Media player](images/preview-expanded.png) | ![Focus timer](images/preview-tools.png) |
| **System monitor** | **Today agenda** |
| ![System monitor](images/preview-system.png) | ![Today agenda](images/preview-today.png) |
| **Compact media** | **Add task** |
| ![Compact media](images/preview-compact.png) | ![New task form](images/preview-task-form.png) |

| Contextual Bluetooth | Warm album theme |
| :---: | :---: |
| ![Bluetooth device and battery](images/preview-bluetooth.png) | ![Warm gradient in expanded media](images/preview-expanded-warm.png) |
| **Warm compact island** | **Paused Pomodoro** |
| ![Warm compact gradient](images/preview-compact-warm.png) | ![Paused focus dial and duration controls](images/preview-tools-edit.png) |

[All-day task form preview](images/preview-task-form-all-day.png).

## Quick start

1. Download **dynamic-island.exe** from the [latest release](https://github.com/VanChien11-02/dynamic-island-rust/releases/latest).
2. Save it in a folder of your choice and run it on Windows 10 x64. No installer, Electron, WebView2 or administrator privileges required.
3. Hover to expand. Click a blank area to pin/unpin, drag it to reposition, and click the navigation icons to navigate.
4. Open the tray icon menu to show/hide, reset the position, edit configuration or exit.
5. Optional: add a shortcut to the EXE in the Windows `shell:startup` folder to start it after signing in. This is not enabled automatically on other machines.

### First launch and SmartScreen

The published EXE is unsigned. Windows may show **Windows protected your PC** for a new/unrecognized download; this is a SmartScreen reputation warning, not proof of malware or a Windows 11 compatibility failure. Automatic startup is optional and unrelated to this warning.

Download from the official GitHub release only. In the folder containing the download, compare the returned hash with that release's `SHA256SUMS.txt`:

```powershell
Get-FileHash .\dynamic-island.exe -Algorithm SHA256
```

Scan the EXE with Microsoft Defender. Only if the checksum matches, the scan is clean and you trust the source, choose **More info → Run anyway** if Windows offers it. Do not disable SmartScreen or Defender. See [Microsoft's SmartScreen guidance](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation). You can also build from source.

When switching versions, exit the currently running Island from its tray menu first, then launch the intended EXE; a second launch normally brings the existing instance forward. Settings and tasks are shared under `%LOCALAPPDATA%\DynamicIsland`.

## Build from source

Requirements: Windows, a stable Rust toolchain, Cargo, and a compatible Windows linker (MSVC Build Tools or GNU/MinGW-w64). The published binary is built for `x86_64-pc-windows-gnu`; `windres` embeds the Explorer icon when available.

```powershell
git clone https://github.com/VanChien11-02/dynamic-island-rust.git
cd dynamic-island-rust
cargo build --locked --release
.\target\release\dynamic-island.exe
```

Development checks:

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo run --locked -- --check
cargo run --locked -- --preview
```

The native smoke check uses isolated test tasks and configuration; the preview command renders synthetic examples into `images/`.

## Architecture

- **Native Win32 overlay:** layered window, alpha rendering and DPI-aware layout.
- **Tiny-skia + fontdue:** custom vector UI and Windows-linked font fallback, with no webview.
- **Windows APIs:** media session (GSMTC), Core Audio, battery/device notifications (including Bluetooth Classic and BLE), cached Bluetooth battery properties, system statistics and read-only appointments.
- **Event-driven:** Windows message loop; animation and sampling timers run only when needed.
- **Local state:** task storage, configuration and the saved position live under `%LOCALAPPDATA%\DynamicIsland` and are not tracked by Git.

Read the [detailed development and usage guide (Vietnamese)](docs/DEVELOPMENT.md) for configuration, shortcuts, limitations and test procedures. See [CHANGELOG](docs/CHANGELOG.md) for release notes.

## Performance

Measured with **v0.7.1 (release)** on Windows 10 Pro (build 19045), Intel Core i5-6300U (2 cores / 4 logical processors), and 16 GiB RAM.

| Scenario | Sample | RAM working set (avg.) | Private bytes (avg.) | CPU (avg.) |
| --- | ---: | ---: | ---: | ---: |
| Full application, observed normal use | 20.37 s | 39.27 MiB | 23.55 MiB | 0.134% |
| Synthetic compact idle | 15.23 s | 29.13 MiB | 22.46 MiB | 0.000% |
| Synthetic expanded media, long-title marquee | 15.20 s | 29.66 MiB | 22.93 MiB | 9.457% |

CPU is normalized across all four logical processors. Idle/active synthetic tests use the same renderer and timer path in a hidden window, without live integrations or visible compositor work. The full-app sample is observational, not a controlled idle test. Continuous full-frame redraws at a requested 16 ms interval are materially more expensive than idle. In the current development branch, compact playback requests a 125 ms timer even for long titles; scrolling is limited to expanded Media. This is a timer change, not a new CPU/RAM benchmark; 0.000% means no measurable CPU-time increase over that sample.

Reproduce the measurements with [the performance script](scripts/measure-performance.ps1); see [methodology and detailed results](docs/PERFORMANCE.md). Values vary by machine, DPI and workload.

## Privacy and limitations

- Windows Calendar syncing is opt-in and read-only; it reads event title/time/all-day state where the OS permits. Local tasks remain offline and do not modify Windows Calendar.
- Playback seeking depends on the active Windows media session. The small equalizer is decorative, not an audio capture or spectrum analysis.
- Reminders work while the tool is running. Device notifications depend on what Windows reports. Bluetooth battery data comes from Windows/driver properties for connected devices only; unsupported values display `--%`, never an estimate. No active Bluetooth scans or background battery polling.
- Windows 10 x64 is the tested target; other Windows versions are not claimed to be tested.

## License

[MIT](LICENSE) for the project code. Third-party dependencies retain their own licenses. This project is inspired by Dynamic Island, independently developed and not affiliated with Apple or Microsoft.
