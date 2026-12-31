use std::{collections::BTreeMap, time::Duration};

/// 3 seconds. Usual recordings hold at least 4, and one whose microphone stopped held 0.1.
const MIN_PACKETS: usize = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Start {
    pub session: u32,
    /// Whether pages were arriving when the recording started.
    pub overlaps: bool,
}

/// What the test saw, from the USB log except where noted.
#[derive(Debug, Default, Clone)]
pub struct Evidence {
    pub required: usize,
    pub starts: Vec<Start>,
    pub is_recording: bool,
    pub microphone_errors: usize,
    pub restarted: bool,
    pub log_lost: bool,
    /// Microphone errors logged into the received pages.
    pub errors_in_pages: usize,
    /// Audio packets per session in the received pages.
    pub audio: BTreeMap<u32, usize>,
}

impl Evidence {
    pub fn overlapping(&self) -> usize {
        self.starts.iter().filter(|start| start.overlaps).count()
    }

    pub fn has_enough_starts(&self) -> bool {
        self.overlapping() >= self.required && !self.is_recording
    }

    /// Whether going on could only lose recordings or prove nothing.
    pub fn must_stop(&self) -> bool {
        self.microphone_errors > 0 || self.errors_in_pages > 0 || self.restarted || self.log_lost
    }

    pub fn shortest_audio(&self) -> Option<Duration> {
        let packets = self.starts.iter().map(|start| self.packets(*start)).min()?;
        Some(Duration::from_millis(20) * packets as u32)
    }

    fn packets(&self, start: Start) -> usize {
        self.audio.get(&start.session).copied().unwrap_or(0)
    }

    /// Why the test did not pass; empty when it passed.
    pub fn failures(&self) -> Vec<String> {
        let mut failures = Vec::new();
        let errors = self.microphone_errors + self.errors_in_pages;
        if errors > 0 {
            failures.push(format!(
                "the Pendant logged {errors} microphone errors: restart it now, because it may \
                 record nothing until then"
            ));
        }
        if self.restarted {
            failures.push("the Pendant restarted".to_owned());
        }
        if self.log_lost {
            failures.push("the USB log ended early, so errors may have gone unseen".to_owned());
        }
        let overlapping = self.overlapping();
        if overlapping < self.required {
            failures.push(format!(
                "only {overlapping} of {} recordings started while pages were arriving",
                self.required
            ));
        }
        let silent = self
            .starts
            .iter()
            .filter(|start| self.packets(**start) < MIN_PACKETS)
            .count();
        if silent > 0 {
            failures.push(format!(
                "{silent} of {} recordings have less than 3 seconds of audio",
                self.starts.len()
            ));
        }
        failures
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passing() -> Evidence {
        Evidence {
            required: 20,
            starts: (1..=20)
                .map(|n| Start {
                    session: 2 * n,
                    overlaps: true,
                })
                .collect(),
            audio: (1..=20).map(|n| (2 * n, 250)).collect(),
            ..Evidence::default()
        }
    }

    #[test]
    fn when_20_recordings_started_without_errors_and_all_have_audio_the_test_passes() {
        // Arrange
        let evidence = passing();

        // Act
        let failures = evidence.failures();

        // Assert
        assert_eq!(failures, Vec::<String>::new());
        assert_eq!(evidence.shortest_audio(), Some(Duration::from_secs(5)));
    }

    #[test]
    fn when_any_single_criterion_is_missed_the_test_fails_for_that_reason_alone() {
        // Arrange
        type Miss = fn(&mut Evidence);
        let missed: [(&str, Miss); 8] = [
            ("microphone errors", |e| e.microphone_errors = 1),
            ("microphone errors", |e| e.errors_in_pages = 1),
            ("restarted", |e| e.restarted = true),
            ("log ended", |e| e.log_lost = true),
            ("only 19 of 20", |e| e.starts.truncate(19)),
            ("only 19 of 20", |e| e.starts[4].overlaps = false),
            ("1 of 20 recordings have less", |e| {
                e.audio.remove(&8);
            }),
            ("1 of 20 recordings have less", |e| {
                e.audio.insert(8, MIN_PACKETS - 1);
            }),
        ];
        for (reason, miss) in missed {
            let mut evidence = passing();
            miss(&mut evidence);

            // Act
            let failures = evidence.failures();

            // Assert
            assert_eq!(failures.len(), 1, "{failures:?}");
            assert!(failures[0].contains(reason), "{failures:?}");
        }
    }
}
