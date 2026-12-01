use chrono::{Datelike, NaiveDate};
use egui_plot::{GridInput, GridMark};

use crate::weight_series::date_label;

pub(super) fn calendar_grid(input: GridInput) -> Vec<GridMark> {
    // Reserve about 96 screen points per date label using egui_plot's 8-point grid unit.
    let step_days = (input.base_step_size * 12.0).ceil().max(1.0);
    if !step_days.is_finite() {
        return Vec::new();
    }
    let (min, max) = input.bounds;
    let min = min.max(f64::from(NaiveDate::MIN.num_days_from_ce()));
    let max = max.min(f64::from(NaiveDate::MAX.num_days_from_ce()));
    let first = (min / step_days).ceil() as i64;
    let last = (max / step_days).floor() as i64;
    (first..=last)
        .map(|index| GridMark {
            value: index as f64 * step_days,
            step_size: step_days,
        })
        .collect()
}

pub(super) fn date_axis_label(day: f64, visible_days: f64) -> String {
    let format = if visible_days >= 365.0 {
        "%d %b %Y"
    } else {
        "%d %b"
    };
    date_label(day, format)
}
