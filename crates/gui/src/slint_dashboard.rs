#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod chart_grid;
#[cfg(windows)]
mod dashboard_fixture;
#[cfg(windows)]
mod weight_series;

#[cfg(windows)]
mod dashboard {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use egui_plot::{GridInput, log_grid_spacer};
    use slint::fontique_012::{fontique, shared_collection};
    use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
    use slint::{ComponentHandle, ModelRc, VecModel};

    use crate::chart_grid::{calendar_grid, date_axis_label};
    use crate::dashboard_fixture::{self, FirstFrame};
    use crate::weight_series::{GroupBy, WeightEntry, date_label, grouped_points, projected_line};

    slint::slint! {
        #[edition = "1.19"]
        import { ChartAction, ChartLabel, ChartPoint, Dashboard } from "benchmark_dashboard.slint";
        export { ChartAction, ChartLabel, ChartPoint, Dashboard }
    }

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        slint::BackendSelector::new()
            .backend_name("winit-skia-software".into())
            .select()?;
        shared_collection().register_fonts(
            fontique::Blob::new(Arc::new(epaint_default_fonts::UBUNTU_LIGHT)),
            None,
        );
        let dashboard = Dashboard::new()?;
        let chart = Rc::new(RefCell::new(Chart::new(dashboard_fixture::history())));
        chart.borrow().render(&dashboard);

        let weak = dashboard.as_weak();
        let grouped_chart = Rc::clone(&chart);
        dashboard.on_group_selected(move |index| {
            if let Some(dashboard) = weak.upgrade()
                && dashboard.get_grouping() != index
            {
                let grouping = match index {
                    1 => GroupBy::Week,
                    2 => GroupBy::Month,
                    _ => GroupBy::Day,
                };
                dashboard.set_grouping(index);
                let mut chart = grouped_chart.borrow_mut();
                chart.group(grouping);
                chart.render(&dashboard);
            }
        });

        let weak = dashboard.as_weak();
        let navigated_chart = Rc::clone(&chart);
        dashboard.on_navigate(move |action, x, y, scroll| {
            if let Some(dashboard) = weak.upgrade() {
                let mut chart = navigated_chart.borrow_mut();
                chart.navigate(action, f64::from(x), f64::from(y), f64::from(scroll));
                chart.render(&dashboard);
            }
        });
        dashboard.on_hover_label(move |x, y, _| {
            chart
                .borrow()
                .hover_label(f64::from(x), f64::from(y))
                .into()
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

    #[derive(Clone, Copy)]
    struct Axis {
        min: f64,
        max: f64,
    }

    impl Axis {
        fn span(self) -> f64 {
            self.max - self.min
        }

        fn value_at(self, fraction: f64) -> f64 {
            self.min + fraction * self.span()
        }

        fn fraction_at(self, value: f64) -> f64 {
            (value - self.min) / self.span()
        }

        fn grid_input(self, points: f64) -> GridInput {
            GridInput {
                bounds: (self.min, self.max),
                base_step_size: self.span() * 8.0 / points,
            }
        }

        fn pan(&mut self, fraction: f64) {
            let shift = fraction * self.span();
            self.min += shift;
            self.max += shift;
        }

        fn zoom(&mut self, fraction: f64, factor: f64) {
            let anchor = self.value_at(fraction);
            self.min = anchor + (self.min - anchor) * factor;
            self.max = anchor + (self.max - anchor) * factor;
        }
    }

    struct Chart {
        entries: Vec<WeightEntry>,
        grouping: GroupBy,
        recorded: Vec<[f64; 2]>,
        forecast: Option<[[f64; 2]; 2]>,
        initial: [Axis; 2],
        visible: [Axis; 2],
    }

    impl Chart {
        fn new(entries: Vec<WeightEntry>) -> Self {
            let fallback = [Axis { min: 0.0, max: 1.0 }; 2];
            let mut chart = Self {
                entries,
                grouping: GroupBy::Day,
                recorded: Vec::new(),
                forecast: None,
                initial: fallback,
                visible: fallback,
            };
            chart.group(GroupBy::Day);
            chart
        }

        fn group(&mut self, grouping: GroupBy) {
            self.grouping = grouping;
            self.recorded = grouped_points(&self.entries, grouping);
            self.forecast = projected_line(&self.entries, &self.recorded);
            if let Some(&[day, weight]) = self.recorded.first() {
                let mut bounds = [
                    Axis { min: day, max: day },
                    Axis {
                        min: weight,
                        max: weight,
                    },
                ];
                for point in self.recorded.iter().chain(self.forecast.iter().flatten()) {
                    for (axis, &value) in bounds.iter_mut().zip(point) {
                        axis.min = axis.min.min(value);
                        axis.max = axis.max.max(value);
                    }
                }
                for axis in &mut bounds {
                    let padding = axis.span().max(1.0) * 0.05;
                    axis.min -= padding;
                    axis.max += padding;
                }
                self.initial = bounds;
            }
            self.visible = self.initial;
        }

        fn navigate(&mut self, action: ChartAction, x: f64, y: f64, wheel: f64) {
            let [days, weights] = &mut self.visible;
            match action {
                ChartAction::Resize => {}
                ChartAction::Reset => self.visible = self.initial,
                ChartAction::Pan => {
                    days.pan(-x);
                    weights.pan(y);
                }
                ChartAction::Zoom => {
                    let requested = (-wheel / 400.0).exp().clamp(0.5, 2.0);
                    let factor = requested.clamp(1.0 / days.span(), 3650.0 / days.span());
                    days.zoom(x, factor);
                    weights.zoom(1.0 - y, factor);
                }
            }
        }

        fn position(&self, [day, weight]: [f64; 2]) -> [f64; 2] {
            [
                self.visible[0].fraction_at(day),
                1.0 - self.visible[1].fraction_at(weight),
            ]
        }

        fn render(&self, dashboard: &Dashboard) {
            let [days, weights] = self.visible;
            let width = f64::from(dashboard.get_plot_width()).max(1.0);
            let height = f64::from(dashboard.get_plot_height()).max(1.0);
            let samples: Vec<_> = self
                .recorded
                .iter()
                .map(|&point| self.position(point))
                .collect();
            dashboard.set_recorded_label(self.grouping.series_name().into());
            dashboard.set_recorded_path(path(&samples).into());
            dashboard.set_forecast_path(
                self.forecast
                    .map(|line| path(&line.map(|point| self.position(point))))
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
                calendar_grid(days.grid_input(width))
                    .into_iter()
                    .map(|tick| ChartLabel {
                        fraction: days.fraction_at(tick.value) as f32,
                        title: date_axis_label(tick.value, days.span()).into(),
                        major: true,
                    })
                    .collect(),
            ));
            dashboard.set_weights(model(
                log_grid_spacer(10)(weights.grid_input(height))
                    .into_iter()
                    .map(|tick| {
                        let major = tick.step_size / weights.span() * height > 20.0;
                        let title = if major {
                            let precision = (-tick.step_size.log10()).ceil().max(0.0) as usize;
                            format!("{:.*}", precision, tick.value).into()
                        } else {
                            slint::SharedString::default()
                        };
                        ChartLabel {
                            fraction: (1.0 - weights.fraction_at(tick.value)) as f32,
                            title,
                            major,
                        }
                    })
                    .collect(),
            ));
            dashboard.set_chart_revision(dashboard.get_chart_revision().wrapping_add(1));
        }

        fn hover_label(&self, x: f64, y: f64) -> String {
            let [days, weights] = self.visible;
            format!(
                "{}\n{:.2} kg",
                date_label(days.value_at(x), "%d %b %Y"),
                weights.value_at(1.0 - y),
            )
        }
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
