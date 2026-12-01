# Slint and egui on Windows

Slint with CPU Skia started fastest and used the least process memory on this PC. Compared with egui, its median warm startup time was 43% shorter and its working set was 62% smaller.

| Metric | egui 0.37 / Glow | Slint 1.19.1 / FemtoVG | Slint 1.19.1 / Skia CPU |
|---|---:|---:|---:|
| Warm startup median | 232.0 ms | 285.3 ms | 131.8 ms |
| Warm startup range | 208.0–282.5 ms | 247.1–351.6 ms | 76.4–204.9 ms |
| Warm working set median | 65.55 MiB | 74.81 MiB | 24.60 MiB |
| Warm private memory median | 69.43 MiB | 79.64 MiB | 6.99 MiB |
| First startup in this run | 816.7 ms | 736.1 ms | 137.7 ms |

The harness ran 12 warm launches per configuration and rotated which configuration launched first. Windows caches were left in their existing state. A separate diagnostic launch reported `skia backend software` and recorded a frame.

## What was measured

- Windows 11 build 26300, Intel Core i7-12700F, Rust 1.100.0, and MSVC 14.44. The two dashboard executables were built together in release mode.
- egui used eframe/Glow on OpenGL. The Slint executable ran once per renderer in each round. The harness selects Winit/FemtoVG on OpenGL with `winit-femtovg` and CPU Skia with `winit-skia-software`. [Slint Winit renderer documentation](https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_winit/)
- All configurations drew a 780 × 640 dashboard with the same 12 sample weights and 30-day forecast. The Slint prototype implements day, week, and month grouping. The egui chart also has hover and zoom. Bluetooth, SQLite, setup, and the system tray were outside the benchmark workload.
- The timer starts immediately before process launch and ends when the harness receives the first-frame marker. Both Slint renderers mark the first completed Winit redraw. egui marks its first paint before swapping buffers. Windows compositor presentation is outside the measurement.
- The harness sampled process memory 1.5 seconds after it received the marker. Working set is resident physical memory, including shared pages. Private memory is the committed memory allocated for the process's exclusive use.

## Reproduce the comparison

Run these commands from the `codex/slint-benchmark` branch on Windows with a current x64 MSVC toolset. The prebuilt Skia library linked with MSVC 14.44 on this PC. MSVC 14.36 failed with unresolved C++ standard library symbols. [Rust Skia Windows build requirements](https://github.com/rust-skia/rust-skia/blob/0.157.0/README.md#on-windows)

```powershell
cargo +stable build --locked --release -p blt_unlock_gui --features slint-skia-benchmark --bins
.\benchmarks\measure-ui.ps1 -IncludeSkia -OutputDirectory target/ui-benchmark/skia
```

The harness starts and closes each benchmark process and writes the individual readings to `target/ui-benchmark/skia/samples.csv`. To launch the CPU dashboard directly, set `$env:SLINT_BACKEND = 'winit-skia-software'` and run `.\target\release\blt_unlock_slint.exe`.
