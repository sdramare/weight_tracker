#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod chart_grid;
#[cfg(all(windows, feature = "slint-benchmark"))]
mod dashboard_fixture;
#[cfg(any(windows, test))]
mod desktop;
#[cfg(any(windows, test))]
mod history;
#[cfg(any(windows, test))]
mod scale_setup;
#[cfg(windows)]
mod tray;
#[cfg(any(windows, test))]
mod weight_plot;
#[cfg(any(windows, test))]
mod weight_series;

#[cfg(windows)]
fn main() -> eframe::Result {
    desktop::run()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("Finding the scale requires Windows 10 or 11.");
    std::process::ExitCode::FAILURE
}
