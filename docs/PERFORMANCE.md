# Performance measurements

Measured on **2026-12-31** using the optimized Windows x64 release build of Dynamic Island **v0.7.1**.

- Windows 10 Pro (build 19045)
- Intel Core i5-6300U (2 physical cores / 4 logical processors)
- 15.88 GiB visible system RAM

## Results

| Scenario | Measured window | Working set avg / peak | Private bytes avg | CPU (all logical CPUs) |
| --- | ---: | ---: | ---: | ---: |
| Synthetic compact idle | 15.23 s | 29.13 / 29.13 MiB | 22.46 MiB | 0.000% |
| Synthetic expanded media, overflowing title (16 ms timer) | 15.20 s | 29.66 / 29.66 MiB | 22.93 MiB | 9.457% |
| Full live application (observational, uncontrolled state) | 20.37 s | 39.27 / 39.29 MiB | 23.55 MiB | 0.134% |

The full-app observation sampled the already-running v0.7.1 deployment without interacting with it (21 samples, one second apart; no enforced UI or media state). The synthetic benchmark warms up for 4 seconds, samples memory once per second (16 samples including the initial sample), and measures cumulative CPU time across the measured interval. The 0.000% idle result means no CPU-time increase was measurable during this particular interval, not that the application never uses CPU. The 16 ms timer is a requested redraw interval, not a measured frame rate.

## Measurement procedure

From the repository root, build a separate release executable if the normal app is running:

```powershell
cargo build --release --locked --target-dir target/bench-release
.\scripts\measure-performance.ps1 -Exe .\target\bench-release\release\dynamic-island.exe -Seconds 15 -Warmup 4
```

The script launches a separate bounded benchmark process for each scenario, sequentially. It uses the production renderer, Windows timers, and layered-window presentation code on a **hidden window**. Idle paints the compact pill on launch and requests a minute-resolution redraw. Active mode uses in-memory synthetic artwork and a deliberately overflowing song title, with the expanded media renderer on a 16 ms timer. No playback, audio capture, personal task/calendar data, local configuration, tray icon, or real integration hooks are used. The hidden window excludes visible desktop compositor work.

For the actual running application, pass its existing process ID instead:

```powershell
Get-Process dynamic-island | Select-Object Id, Path
.\scripts\measure-performance.ps1 -ProcessId 1234 -Label "Compact idle" -Seconds 20 -Warmup 4
```

Replace 1234 with the intended process ID, and manually choose the state represented by the label. Live mode only queries the process: it never changes the active media, UI or tasks and never stops that process.

## What the figures mean

- **Working set**: resident physical pages of the process (can include shared pages).
- **Private bytes**: committed memory allocated exclusively to the process; not necessarily resident physical RAM.
- **CPU percent**: 100 × delta process CPU seconds / (measured wall seconds × logical processor count). A fully occupied single logical processor would be approximately 25% on the measured machine.
- Average CPU is wall-time weighted; average/peak RAM are based on the sampled points.
- These are single-machine observations, not universal guarantees. Results vary by CPU, DPI, rendering state, Windows services and concurrent load. Synthetic renderer figures exclude live integration overhead; the full application can use more memory and CPU.

The idle event-driven path can avoid continuous redraws, while an expanded, scrolling marquee requests frequent complete repaints. The active figure exposes this cost rather than hiding it in an idle average.
