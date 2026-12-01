use std::collections::BTreeMap;

use chrono::{Datelike, Days, Local, NaiveDate, TimeZone};
use xiaomi_s200::Weight;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WeightEntry {
    pub(super) measured_at_ms: i64,
    pub(super) weight: Weight,
}

const FORECAST_DAYS: f64 = 30.0;
const FORECAST_SAMPLES: usize = 30;
const MILLIS_PER_DAY: f64 = 86_400_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum GroupBy {
    #[default]
    Day,
    Week,
    Month,
}

impl GroupBy {
    pub(super) fn series_name(self) -> &'static str {
        match self {
            Self::Day => "Recorded weight",
            Self::Week => "Weekly average",
            Self::Month => "Monthly average",
        }
    }

    fn bucket(self, date: NaiveDate) -> Option<NaiveDate> {
        match self {
            Self::Day => Some(date),
            Self::Week => {
                date.checked_sub_days(Days::new(date.weekday().num_days_from_monday().into()))
            }
            Self::Month => date.with_day(1),
        }
    }
}

#[derive(Default)]
struct Bucket {
    total_kg: f64,
    count: u32,
}

pub(super) fn grouped_points(entries: &[WeightEntry], grouping: GroupBy) -> Vec<[f64; 2]> {
    let mut buckets = BTreeMap::<NaiveDate, (NaiveDate, Bucket)>::new();
    for entry in entries {
        let Some(date) = Local
            .timestamp_millis_opt(entry.measured_at_ms)
            .single()
            .map(|time| time.date_naive())
        else {
            continue;
        };
        let Some(key) = grouping.bucket(date) else {
            continue;
        };
        let (last_date, bucket) = buckets
            .entry(key)
            .or_insert_with(|| (date, Bucket::default()));
        *last_date = (*last_date).max(date);
        bucket.total_kg += kilograms(entry);
        bucket.count += 1;
    }
    buckets
        .into_values()
        .map(|(date, bucket)| {
            [
                f64::from(date.num_days_from_ce()),
                bucket.total_kg / f64::from(bucket.count),
            ]
        })
        .collect()
}

pub(super) fn projected_line(
    entries: &[WeightEntry],
    points: &[[f64; 2]],
) -> Option<[[f64; 2]; 2]> {
    let recent = &entries[entries.len().saturating_sub(FORECAST_SAMPLES)..];
    if recent.len() < 3 {
        return None;
    }
    let anchor = *points.last()?;
    let origin = recent[0].measured_at_ms as f64;
    let days = |entry: &WeightEntry| (entry.measured_at_ms as f64 - origin) / MILLIS_PER_DAY;
    let sample_count = recent.len() as f64;
    let average_day = recent.iter().map(days).sum::<f64>() / sample_count;
    let average_weight = recent.iter().map(kilograms).sum::<f64>() / sample_count;
    let covariance = recent
        .iter()
        .map(|entry| (days(entry) - average_day) * (kilograms(entry) - average_weight))
        .sum::<f64>();
    let variance = recent
        .iter()
        .map(|entry| (days(entry) - average_day).powi(2))
        .sum::<f64>();
    let predicted = anchor[1] + FORECAST_DAYS * (covariance / variance);
    (predicted.is_finite() && predicted > 0.0)
        .then_some([anchor, [anchor[0] + FORECAST_DAYS, predicted]])
}

fn kilograms(entry: &WeightEntry) -> f64 {
    f64::from(entry.weight.hundredths_of_kg()) / 100.0
}

pub(super) fn date_label(value: f64, format: &str) -> String {
    NaiveDate::from_num_days_from_ce_opt(value.round() as i32)
        .map_or_else(String::new, |date| date.format(format).to_string())
}
