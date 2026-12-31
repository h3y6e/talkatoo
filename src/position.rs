use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

/// How far one flash storage was imported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    /// Counts up when the Pendant reuses page numbers that were already imported.
    pub series: u32,
    /// The device run that wrote or confirmed the imported pages.
    pub run: u64,
    pub first: u32,
    /// Pages from `first` up to this one are copied or listed in `skipped`.
    pub next: u32,
    pub skipped: Vec<u32>,
    /// Copied pages with audio that cannot be converted.
    pub unconverted: Vec<u32>,
    /// Pages before this one are converted.
    pub converted: u32,
    /// The first page of the last recording, which the next page may continue.
    pub open: Option<u32>,
}

impl Position {
    pub fn new(series: u32, run: u64, first: u32) -> Self {
        Self {
            series,
            run,
            first,
            next: first,
            skipped: Vec::new(),
            unconverted: Vec::new(),
            converted: first,
            open: None,
        }
    }

    /// Makes the pages passed over at the end pending again: after a restart the device can
    /// write under their numbers.
    pub fn reopen_skipped_tail(&mut self) {
        while self.next > self.first && self.skipped.contains(&(self.next - 1)) {
            self.next -= 1;
        }
        self.skipped.retain(|page| *page < self.next);
        self.converted = self.converted.min(self.next);
    }
}

/// The pages of `held` from `next` on.
pub fn pending(next: u32, held: Option<RangeInclusive<u32>>) -> RangeInclusive<u32> {
    held.map_or(RangeInclusive::new(1, 0), |held| {
        next.max(*held.start())..=*held.end()
    })
}

#[derive(Debug, Serialize)]
pub struct Pending {
    pub pending_pages: usize,
    /// False when the device restarted since: it may have used imported page numbers again,
    /// which only reading the pages can tell.
    pub pending_pages_exact: bool,
}

impl Pending {
    pub fn count(position: Option<&Position>, run: u64, held: Option<RangeInclusive<u32>>) -> Self {
        Self {
            pending_pages: pending(position.map_or(0, |position| position.next), held).count(),
            pending_pages_exact: position.is_none_or(|position| position.run == run),
        }
    }
}
