# Slint and egui on Windows

The comparison at commit `a504bed` informed the switch to Slint with CPU Skia. In those dashboard-only runs, Slint had a 69% shorter median warm startup and a 63% smaller working set than egui on this PC.

| Metric | egui 0.37 / Glow | Slint 1.19.1 / CPU Skia |
|---|---:|---:|
| Warm startup median | 189.1 ms | 58.3 ms |
| Warm startup range | 174.3–226.9 ms | 53.1–116.0 ms |
| Warm working set median | 65.64 MiB | 23.98 MiB |
| Warm private memory median | 69.45 MiB | 6.93 MiB |
| First startup in this run | 694.6 ms | 413.8 ms |

The harness ran 12 warm launches per configuration and alternated which configuration launched first. Windows caches were left in their existing state.

## What was measured

- Windows 11 build 26300, Intel Core i7-12700F, Rust 1.100.0, and MSVC 14.44. The two dashboard executables were built together in release mode.
- egui used eframe/Glow on OpenGL. Slint uses Winit with CPU Skia and selects `winit-skia-software` at startup. [Slint Winit renderer documentation](https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_winit/)
- Both frontends drew a 780 × 640 dashboard using the same font, 12 sample weights, and 30-day forecast. The Slint dashboard mirrors the egui setup and grouping buttons, calendar and kilogram grid, legend toggles, and chart navigation with drag, scroll, and double-click to reset. The setup button opens the fixture’s unavailable-worker dialog. Bluetooth, SQLite, and the system tray were outside the benchmark workload.
- The timer starts immediately before process launch and ends when the harness receives the first-frame marker. Slint marks the first completed Winit redraw. egui marks its first paint before swapping buffers. Windows compositor presentation is outside the measurement.
- The harness sampled process memory 1.5 seconds after it received the marker. Working set is resident physical memory, including shared pages. Private memory is the committed memory allocated for the process's exclusive use.

## Reproduce the comparison

Run these commands from a checkout of commit `a504bed` on Windows with a current x64 MSVC toolset. The prebuilt Skia library linked with MSVC 14.44 on this PC. MSVC 14.36 failed with unresolved C++ standard library symbols. [Rust Skia Windows build requirements](https://github.com/rust-skia/rust-skia/blob/0.157.0/README.md#on-windows)

```powershell
cargo +stable build --locked --release -p blt_unlock_gui --features slint-benchmark --bins
.\benchmarks\measure-ui.ps1 -OutputDirectory target/ui-benchmark/parity
```

The harness starts and closes each benchmark process and writes the individual readings to `target/ui-benchmark/parity/samples.csv`. To launch the CPU dashboard directly, run `.\target\release\blt_unlock_slint.exe`.
