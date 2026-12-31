# Changelog

## v0.7.2 — modern task editor, media auto-expand and launch video

- Rebuilt the Add/Edit Task dialog with a rounded, borderless dark layout, native Unicode text input, an interactive monthly calendar, direct 24-hour time entry, 15-minute controls, and quick presets.
- Added first/new-media auto-expand for approximately 3.2 seconds, without reopening on pause/resume of the same media; the tray checkbox persists the setting and respects manual hide/fullscreen.
- Replaced the README demo with a 20-second product launch video using synthetic UI data and native rendered animation frames.
- Updated both READMEs, task previews and development guide. The documented RAM/CPU baseline remains explicitly measured on v0.7.1.
- 30 unit tests and native smoke checks.

## v0.7.1 — clearer tasks and measurable performance

- Redesigned the native Add/Edit Task dialog with a consistent light palette, easier-to-read date and time fields, a standard All day checkbox and clearer reminder feedback.
- Added a Vietnamese README with language links and performance results in both languages.
- Added a repeatable process benchmark script, isolated synthetic renderer benchmark and documented RAM/CPU measurements.
- 25 unit tests and native smoke checks passed on Windows 10.

## v0.7.0 — first public release

- Native Rust Windows 10 x64 overlay with Media, Pomodoro, System, Apps and Today.
- Icon navigation, keyboard-independent drag and reset position, Unicode marquee and bidirectional tab transitions with guarded interactions.
- Read-only Windows Calendar integration and local to-do list.
- Portable launcher defaults; optional SplitPair shortcut can be configured locally.
- Standalone embedded tray icon plus Windows executable resource when the resource compiler is available.
- Synthetic screenshots/demo, MIT license, build instructions and release checks.

Earlier development was local; the Git history begins with the first public snapshot and subsequent packaging/documentation tasks, rather than fabricated historical commits.
