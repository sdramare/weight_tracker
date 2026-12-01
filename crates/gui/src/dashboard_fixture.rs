use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use xiaomi_s200::Weight;

use crate::weight_series::WeightEntry;

#[derive(Default)]
pub(super) struct FirstFrame(AtomicBool);

impl FirstFrame {
    pub(super) fn submitted(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(super) fn report(&self) {
        if self.0.swap(true, Ordering::Relaxed) {
            return;
        }
        let mut stdout = io::stdout().lock();
        let _ = writeln!(stdout, "dashboard-frame-submitted");
        let _ = stdout.flush();
    }
}

pub(super) fn history() -> Vec<WeightEntry> {
    const FIRST_DAY_MS: i64 = 1_735_732_800_000;
    const DAY_MS: i64 = 86_400_000;
    let weights = [
        8360, 8310, 8335, 8270, 8260, 8295, 8235, 8210, 8225, 8190, 8165, 8155,
    ];
    (0..)
        .zip(weights)
        .map(|(index, weight)| WeightEntry {
            measured_at_ms: FIRST_DAY_MS + index * 3 * DAY_MS,
            weight: Weight::from_hundredths_of_kg(weight),
        })
        .collect()
}
