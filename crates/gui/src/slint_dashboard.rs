#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod dashboard_fixture;
#[cfg(windows)]
mod weight_series;

#[cfg(windows)]
mod dashboard {
    use std::rc::Rc;
    use std::sync::Arc;

    use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
    use slint::{ComponentHandle, ModelRc, VecModel};

    use crate::dashboard_fixture::{self, FirstFrame};
    use crate::weight_series::{GroupBy, WeightEntry, date_label, grouped_points, projected_line};

    slint::slint! {
        #[edition = "1.19"]
        import { ChartLabel, ChartPoint, Dashboard } from "benchmark_dashboard.slint";
        export { ChartLabel, ChartPoint, Dashboard }
    }

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        slint::BackendSelector::new()
            .backend_name(std::env::var("SLINT_BACKEND").unwrap_or_else(|_| "winit-femtovg".into()))
            .select()?;
        let dashboard = Dashboard::new()?;
        let entries = dashboard_fixture::history();
        render_chart(&dashboard, &entries, GroupBy::Day);
        let weak_dashboard = dashboard.as_weak();
        dashboard.on_group_selected(move |index| {
            if let Some(dashboard) = weak_dashboard.upgrade() {
                let grouping = match index {
                    1 => GroupBy::Week,
                    2 => GroupBy::Month,
                    _ => GroupBy::Day,
                };
                dashboard.set_grouping(index);
                render_chart(&dashboard, &entries, grouping);
            }
        });
        let first_frame = Arc::<FirstFrame>::default();
        dashboard.window().on_winit_window_event(move |_, event| {
            if matches!(event, WindowEvent::RedrawRequested) && !first_frame.submitted() {
                let first_frame = Arc::clone(&first_frame);
                // CPU Skia exposes no graphics API to the rendering notifier.
                // The event loop handles this callback after the redraw returns.
                let _ = slint::invoke_from_event_loop(move || first_frame.report());
            }
            EventResult::Propagate
        });
        dashboard.run()?;
        Ok(())
    }

    fn render_chart(dashboard: &Dashboard, entries: &[WeightEntry], grouping: GroupBy) {
        let recorded = grouped_points(entries, grouping);
        let Some([first_day, _]) = recorded.first().copied() else {
            return;
        };
        let forecast = projected_line(entries, &recorded);
        let end = forecast
            .map(|line| line[1])
            .or_else(|| recorded.last().copied());
        let Some([last_day, _]) = end else { return };

        let mut min_kg = f64::INFINITY;
        let mut max_kg = f64::NEG_INFINITY;
        for &[_day, weight] in recorded.iter().chain(forecast.iter().flatten()) {
            min_kg = min_kg.min(weight);
            max_kg = max_kg.max(weight);
        }
        let day_span = (last_day - first_day).max(1.0);
        let padded_min = min_kg - 0.4;
        let padded_max = max_kg + 0.4;
        let kg_span = padded_max - padded_min;
        let position = |[day, weight]: [f64; 2]| {
            [
                0.03 + 0.94 * (day - first_day) / day_span,
                (padded_max - weight) / kg_span,
            ]
        };
        let samples: Vec<_> = recorded.iter().copied().map(position).collect();
        dashboard.set_recorded_label(grouping.series_name().into());
        dashboard.set_recorded_path(path(&samples).into());
        dashboard.set_forecast_path(
            forecast
                .map(|line| path(&line.map(position)))
                .unwrap_or_default()
                .into(),
        );
        dashboard.set_samples(model(
            samples
                .iter()
                .map(|&[x, y]| ChartPoint {
                    x: x as f32,
                    y: y as f32,
                })
                .collect(),
        ));

        dashboard.set_dates(model(
            (0..=6)
                .map(|index| {
                    let fraction = f64::from(index) / 6.0;
                    ChartLabel {
                        fraction: (0.03 + 0.94 * fraction) as f32,
                        title: date_label(first_day + day_span * fraction, "%d %b").into(),
                    }
                })
                .collect(),
        ));
        dashboard.set_weights(model(
            (0..=5)
                .map(|index| {
                    let fraction = f64::from(index) / 5.0;
                    ChartLabel {
                        fraction: fraction as f32,
                        title: format!("{:.1}", padded_max - kg_span * fraction).into(),
                    }
                })
                .collect(),
        ));
    }

    fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
        ModelRc::from(Rc::new(VecModel::from(items)))
    }

    fn path(samples: &[[f64; 2]]) -> String {
        use std::fmt::Write as _;
        let mut commands = String::new();
        for (index, &[x, y]) in samples.iter().enumerate() {
            let operation = if index == 0 { 'M' } else { 'L' };
            let _ = write!(commands, "{operation} {:.2} {:.2} ", x * 1000.0, y * 1000.0);
        }
        commands
    }
}

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    dashboard::run()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("The dashboard benchmark requires Windows.");
    std::process::ExitCode::FAILURE
}
