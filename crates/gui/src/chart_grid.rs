use crate::weight_series::date_label;
use chrono::{Datelike, NaiveDate};

pub(super) struct GridInput {
    pub(super) bounds: (f64, f64),
    pub(super) base_step_size: f64,
}

#[derive(Debug, PartialEq)]
pub(super) struct GridMark {
    pub(super) value: f64,
    pub(super) step_size: f64,
}

pub(super) fn calendar_grid(input: GridInput) -> Vec<GridMark> {
    // Reserve about 96 screen points per date label with an 8-point base grid unit.
    let step_days = (input.base_step_size * 12.0).ceil().max(1.0);
    if !step_days.is_finite() {
        return Vec::new();
    }
    let (min, max) = input.bounds;
    let min = min.max(f64::from(NaiveDate::MIN.num_days_from_ce()));
    let max = max.min(f64::from(NaiveDate::MAX.num_days_from_ce()));
    multiples(min, max, step_days)
        .map(|(_, value)| GridMark {
            value,
            step_size: step_days,
        })
        .collect()
}

pub(super) fn kilogram_grid(input: GridInput) -> Vec<GridMark> {
    if !input.base_step_size.is_finite() || input.base_step_size < f64::EPSILON {
        return Vec::new();
    }
    let step = 10_f64.powf(input.base_step_size.log10().ceil());
    multiples(input.bounds.0, input.bounds.1, step)
        .map(|(index, value)| {
            let step_size = if index % 100 == 0 {
                step * 100.0
            } else if index % 10 == 0 {
                step * 10.0
            } else {
                step
            };
            GridMark { value, step_size }
        })
        .collect()
}

fn multiples(min: f64, max: f64, step: f64) -> impl Iterator<Item = (i64, f64)> {
    let first = (min / step).ceil() as i64;
    let last = (max / step).floor() as i64;
    (first..=last).map(move |index| (index, index as f64 * step))
}

pub(super) fn date_axis_label(day: f64, visible_days: f64) -> String {
    let format = if visible_days >= 365.0 {
        "%d %b %Y"
    } else {
        "%d %b"
    };
    date_label(day, format)
}
