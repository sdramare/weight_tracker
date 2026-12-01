use crate::chart_grid::{GridInput, calendar_grid, date_axis_label, kilogram_grid};
use crate::weight_series::{GroupBy, WeightEntry, date_label, grouped_points, projected_line};

pub(super) enum ChartAction {
    Resize,
    Pan,
    Zoom,
    Reset,
}

pub(super) struct Tick {
    pub(super) fraction: f64,
    pub(super) title: String,
    pub(super) major: bool,
}

pub(super) struct PlotView {
    pub(super) samples: Vec<[f64; 2]>,
    pub(super) forecast: Option<[[f64; 2]; 2]>,
    pub(super) dates: Vec<Tick>,
    pub(super) weights: Vec<Tick>,
    pub(super) series_name: &'static str,
    pub(super) needs_forecast: bool,
}

#[derive(Clone, Copy, PartialEq)]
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

pub(super) struct Chart {
    entries: Vec<WeightEntry>,
    grouping: GroupBy,
    recorded: Vec<[f64; 2]>,
    forecast: Option<[[f64; 2]; 2]>,
    initial: [Axis; 2],
    visible: [Axis; 2],
}

impl Chart {
    pub(super) fn new(entries: Vec<WeightEntry>) -> Self {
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

    pub(super) fn group(&mut self, grouping: GroupBy) {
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

    pub(super) fn navigate(&mut self, action: ChartAction, x: f64, y: f64, wheel: f64) {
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
                let max_days = 3650.0_f64.max(self.initial[0].span());
                let factor = requested.clamp(1.0 / days.span(), max_days / days.span());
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

    pub(super) fn replace_history(&mut self, entries: &[WeightEntry]) {
        let visible = self.visible;
        let follow = visible == self.initial || entries.is_empty() || self.entries.is_empty();
        self.entries = entries.to_vec();
        self.group(self.grouping);
        if !follow {
            self.visible = visible;
        }
    }

    pub(super) fn plot(&self, width: f64, height: f64) -> PlotView {
        let [days, weights] = self.visible;
        let samples: Vec<_> = self
            .recorded
            .iter()
            .map(|&point| self.position(point))
            .collect();
        let forecast = self
            .forecast
            .map(|line| line.map(|point| self.position(point)));
        let dates = calendar_grid(days.grid_input(width.max(1.0)))
            .into_iter()
            .map(|tick| Tick {
                fraction: days.fraction_at(tick.value),
                title: date_axis_label(tick.value, days.span()),
                major: true,
            })
            .collect();
        let weight_marks = kilogram_grid(weights.grid_input(height.max(1.0)));
        let points_per_kg = height / weights.span();
        let is_labeled = |step: f64| step * points_per_kg > 20.0;
        // A stronger grid line can have a larger step than the adjacent labels.
        // Format every label at the precision of the finest labeled step.
        let precision = weight_marks
            .iter()
            .map(|tick| tick.step_size)
            .filter(|&step| is_labeled(step))
            .min_by(f64::total_cmp)
            .map_or(0, |step| (-step.log10()).ceil().max(0.0) as usize);
        let weights = weight_marks
            .into_iter()
            .map(|tick| {
                let major = is_labeled(tick.step_size);
                let title = if major {
                    format!("{:.*}", precision, tick.value)
                } else {
                    String::new()
                };
                Tick {
                    fraction: 1.0 - weights.fraction_at(tick.value),
                    title,
                    major,
                }
            })
            .collect();
        PlotView {
            samples,
            forecast,
            dates,
            weights,
            series_name: self.grouping.series_name(),
            needs_forecast: self.entries.len() < 3,
        }
    }

    pub(super) fn hover_label(&self, x: f64, y: f64) -> String {
        let [days, weights] = self.visible;
        format!(
            "{}\n{:.2} kg",
            date_label(days.value_at(x), "%d %b %Y"),
            weights.value_at(1.0 - y),
        )
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Datelike, Local, NaiveDate, TimeZone};
    use xiaomi_s200::Weight;

    use super::*;
    use crate::chart_grid::GridMark;

    fn entry(year: i32, day: u32, weight: u32) -> WeightEntry {
        WeightEntry {
            measured_at_ms: Local
                .with_ymd_and_hms(year, 11, day, 12, 0, 0)
                .single()
                .unwrap()
                .timestamp_millis(),
            weight: Weight::from_hundredths_of_kg(weight),
        }
    }

    #[test]
    fn plots_measured_and_forecast_series_and_uses_years_for_long_histories() {
        let chart = Chart::new(vec![
            entry(2023, 26, 7400),
            entry(2024, 26, 7300),
            entry(2025, 26, 7200),
        ]);
        let view = chart.plot(688.0, 386.0);
        assert_eq!(view.series_name, "Recorded weight");
        assert_eq!(view.samples.len(), 3);
        assert!(view.forecast.is_some());
        assert!(!view.needs_forecast);
        assert!(
            view.dates
                .iter()
                .any(|tick| tick.title.ends_with(" 2024") || tick.title.ends_with(" 2025"))
        );
        assert!(view.weights.iter().any(|tick| tick.major));
        assert!(view.weights.iter().any(|tick| !tick.major));
        assert!(
            view.dates
                .iter()
                .chain(&view.weights)
                .all(|tick| (0.0..=1.0).contains(&tick.fraction))
        );
    }

    #[test]
    fn hover_labels_show_the_calendar_date_and_weight_to_two_decimal_places() {
        let chart = Chart::new(vec![entry(2026, 26, 7255)]);
        assert_eq!(chart.hover_label(0.5, 0.5), "26 Nov 2026\n72.55 kg");
        assert!(
            calendar_grid(GridInput {
                base_step_size: f64::INFINITY,
                bounds: (0.0, 12.0)
            })
            .is_empty()
        );
    }

    #[test]
    fn plots_one_date_label_for_one_weigh_in_in_every_group() {
        let mut chart = Chart::new(vec![entry(2026, 26, 8440)]);
        for grouping in [GroupBy::Day, GroupBy::Week, GroupBy::Month] {
            chart.group(grouping);
            let plot = chart.plot(688.0, 386.0);
            assert_eq!(
                plot.dates
                    .iter()
                    .map(|tick| tick.title.as_str())
                    .collect::<Vec<_>>(),
                ["26 Nov"]
            );
            assert!(plot.forecast.is_none());
            assert!(plot.needs_forecast);
        }
    }

    #[test]
    fn narrow_weight_range_has_distinct_decimal_tick_labels() {
        let chart = Chart::new(vec![entry(2026, 26, 8450)]);
        let view = chart.plot(440.0, 350.0);
        let labels: Vec<_> = view
            .weights
            .iter()
            .filter(|tick| tick.major)
            .map(|tick| tick.title.as_str())
            .collect();
        assert!(labels.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(labels.contains(&"84.49"));
        assert!(labels.contains(&"84.50"));
        assert!(labels.contains(&"84.51"));
    }

    #[test]
    fn dates_stay_on_whole_days_at_different_zoom_levels() {
        let close = calendar_grid(GridInput {
            bounds: (100.8, 101.2),
            base_step_size: 0.01,
        });
        assert_eq!(
            close,
            [GridMark {
                value: 101.0,
                step_size: 1.0
            }]
        );
        let wide = calendar_grid(GridInput {
            bounds: (100.8, 200.2),
            base_step_size: 1.68,
        });
        assert_eq!(
            wide.iter().map(|mark| mark.value).collect::<Vec<_>>(),
            [105.0, 126.0, 147.0, 168.0, 189.0]
        );
    }

    #[test]
    fn groups_by_calendar_period_and_forecasts_past_the_last_point() {
        let entries = [
            entry(2026, 23, 7200),
            entry(2026, 24, 7190),
            entry(2026, 25, 7180),
        ];
        let daily = grouped_points(&entries, GroupBy::Day);
        let weekly = grouped_points(&entries, GroupBy::Week);
        let monthly = grouped_points(&entries, GroupBy::Month);
        assert_eq!(daily.len(), 3);
        assert_eq!(weekly.len(), 1);
        assert_eq!(weekly, monthly);
        assert!((weekly[0][1] - 71.9).abs() < 0.001);
        assert!(projected_line(&entries[..2], &daily).is_none());
        let line = projected_line(&entries, &daily).unwrap();
        assert_eq!(line[0], daily[2]);
        assert_eq!(line[1][0] - line[0][0], 30.0);
        assert!((line[1][1] - 68.8).abs() < 0.001);
    }

    #[test]
    fn refreshing_history_preserves_a_manual_view_and_reset_follows_new_entries() {
        let entries = [
            entry(2026, 23, 7200),
            entry(2026, 24, 7190),
            entry(2026, 25, 7180),
        ];
        let mut chart = Chart::new(entries[..2].to_vec());
        chart.navigate(ChartAction::Resize, 0.0, 0.0, 0.0);
        chart.navigate(ChartAction::Zoom, 0.5, 0.5, 120.0);
        chart.navigate(ChartAction::Pan, 0.1, 0.1, 0.0);
        let visible = chart.visible;
        chart.replace_history(&entries);
        assert!(chart.visible == visible);
        chart.navigate(ChartAction::Reset, 0.0, 0.0, 0.0);
        assert!(chart.visible == chart.initial);
        let last = f64::from(
            NaiveDate::from_ymd_opt(2026, 11, 25)
                .unwrap()
                .num_days_from_ce(),
        );
        assert!(chart.visible[0].max > last + 30.0);
    }
}
