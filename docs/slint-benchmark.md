# Slint and egui on Windows

The existing egui dashboard submitted its first frame sooner on warm launches and used less process memory than the Slint prototype on this PC.

| Metric | egui 0.37 | Slint 1.19.1 | Slint increase |
|---|---:|---:|---:|
| Startup median | 212.7 ms | 244.0 ms | 31.3 ms (14.7%) |
| Startup range | 204.3–239.7 ms | 225.0–333.7 ms | |
| Working set median | 65.85 MiB | 74.31 MiB | 8.46 MiB (12.8%) |
| Private memory median | 68.88 MiB | 79.72 MiB | 10.84 MiB (15.7%) |

The harness ran 12 warm launches per frontend with alternating launch order. The first launch of each executable in this run is shown separately. egui took 910 ms with a 65.91 MiB working set. Slint took 663 ms with a 74.31 MiB working set. Windows caches were left in their existing state.

## What was measured

- Windows 11 build 26300, Intel Core i7-12700F, and Rust 1.100.0. Both dashboard executables were built together in release mode.
- egui used the existing eframe/Glow path. Slint used Winit/FemtoVG so both frontends rendered through OpenGL. [Slint renderer documentation](https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/)
- Both frontends drew a 780 × 640 dashboard with the same 12 sample weights and 30-day forecast. The Slint prototype implements day, week, and month grouping. The egui chart also has hover and zoom. Bluetooth, SQLite, setup, and the system tray were outside the benchmark workload.
- The harness starts the timer immediately before launching each process and reads it upon receiving the first-frame marker. Each renderer sends that marker after submitting draw commands and before swapping buffers.
- The harness sampled process memory 1.5 seconds after it received the marker. Working set is resident physical memory, including shared pages. Private memory is the committed memory allocated for the process's exclusive use.

## Reproduce the comparison

From the `codex/slint-benchmark` branch on Windows, run PowerShell commands below.

```powershell
cargo +stable build --locked --release -p blt_unlock_gui --features slint-benchmark --bins
.\benchmarks\measure-ui.ps1
```

The harness starts and closes each benchmark process and writes the individual readings to `target/ui-benchmark/samples.csv`.
