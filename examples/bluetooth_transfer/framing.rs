use std::collections::BTreeMap;

use prost::Message;

/// More messages than the Pendant interleaves; older unfinished ones lost a fragment.
const MAX_UNFINISHED: usize = 8;

/// The value of one notification. Zero numbers are left out on the wire.
#[derive(Clone, PartialEq, Message)]
pub struct Fragment {
    #[prost(uint32, tag = "1")]
    pub message: u32,
    #[prost(uint32, tag = "2")]
    pub sequence: u32,
    #[prost(uint32, tag = "3")]
    pub count: u32,
    #[prost(bytes = "vec", tag = "4")]
    pub payload: Vec<u8>,
}

/// Joins fragments into messages. Bluetooth keeps notifications in order, and the Pendant uses
/// message numbers again, so a fragment that does not continue its message ends that message.
#[derive(Default)]
pub struct Reassembler {
    unfinished: BTreeMap<u32, Unfinished>,
    arrivals: u64,
    /// Messages that lost a fragment, and notifications that are not a fragment.
    pub lost: usize,
}

struct Unfinished {
    fragments: Vec<Vec<u8>>,
    count: u32,
    arrived: u64,
}

impl Reassembler {
    pub fn push(&mut self, notification: &[u8]) -> Option<Vec<u8>> {
        let Ok(fragment) = Fragment::decode(notification) else {
            self.lost += 1;
            return None;
        };
        if fragment.sequence >= fragment.count {
            self.lost += 1;
            return None;
        }
        let expected = self.unfinished.get(&fragment.message);
        if let Some(message) = expected
            && message.count == fragment.count
            && message.fragments.len() == fragment.sequence as usize + 1
            && message.fragments.last() == Some(&fragment.payload)
        {
            return None;
        }
        let continues = expected.is_some_and(|message| {
            message.count == fragment.count && message.fragments.len() == fragment.sequence as usize
        });
        if !continues {
            if self.unfinished.remove(&fragment.message).is_some() {
                self.lost += 1;
            }
            if fragment.sequence > 0 {
                self.lost += 1;
                return None;
            }
        }
        self.arrivals += 1;
        let message = self
            .unfinished
            .entry(fragment.message)
            .or_insert(Unfinished {
                fragments: Vec::new(),
                count: fragment.count,
                arrived: 0,
            });
        message.arrived = self.arrivals;
        message.fragments.push(fragment.payload);
        if message.fragments.len() == fragment.count as usize {
            return self
                .unfinished
                .remove(&fragment.message)
                .map(|message| message.fragments.concat());
        }
        self.forget_oldest();
        None
    }

    fn forget_oldest(&mut self) {
        if self.unfinished.len() <= MAX_UNFINISHED {
            return;
        }
        let oldest = self
            .unfinished
            .iter()
            .min_by_key(|(_, message)| message.arrived)
            .map(|(&number, _)| number);
        if let Some(number) = oldest {
            self.unfinished.remove(&number);
            self.lost += 1;
        }
    }
}

#[cfg(test)]
pub mod fixture {
    use super::*;

    pub fn split(message: u32, payload: &[u8], count: usize) -> Vec<Vec<u8>> {
        let size = payload.len().div_ceil(count).max(1);
        (0..count)
            .map(|sequence| {
                Fragment {
                    message,
                    sequence: sequence as u32,
                    count: count as u32,
                    payload: payload
                        .iter()
                        .skip(sequence * size)
                        .take(size)
                        .copied()
                        .collect(),
                }
                .encode_to_vec()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{fixture::split, *};

    fn push_all(reassembler: &mut Reassembler, fragments: &[&Vec<u8>]) -> Vec<Vec<u8>> {
        fragments
            .iter()
            .filter_map(|fragment| reassembler.push(fragment))
            .collect()
    }

    #[test]
    fn when_the_fragments_of_two_messages_are_interleaved_joining_them_restores_both() {
        // Arrange
        let page = split(0, b"a synthetic page", 3);
        let reply = split(1, b"reply", 2);
        let mut reassembler = Reassembler::default();

        // Act
        let messages = push_all(
            &mut reassembler,
            &[&page[0], &reply[0], &page[1], &reply[1], &page[2]],
        );

        // Assert
        assert_eq!(messages, [&b"reply"[..], b"a synthetic page"]);
        assert_eq!(reassembler.lost, 0);
    }

    #[test]
    fn when_a_fragment_arrives_twice_joining_them_uses_it_once() {
        // Arrange
        let page = split(4, b"a synthetic page", 3);
        let mut reassembler = Reassembler::default();

        // Act
        let messages = push_all(&mut reassembler, &[&page[0], &page[1], &page[1], &page[2]]);

        // Assert
        assert_eq!(messages, [b"a synthetic page"]);
        assert_eq!(reassembler.lost, 0);
    }

    #[test]
    fn when_a_fragment_is_missing_and_the_number_is_used_again_only_the_later_message_is_restored()
    {
        // Arrange
        let cut = split(4, b"the first message", 3);
        let whole = split(4, b"the other message", 3);
        for lost in 0..3 {
            let mut reassembler = Reassembler::default();
            let mut fragments: Vec<_> = cut.iter().collect();
            fragments.remove(lost);
            fragments.extend(&whole);

            // Act
            let messages = push_all(&mut reassembler, &fragments);

            // Assert
            assert_eq!(messages, [b"the other message"], "without fragment {lost}");
            assert!(reassembler.lost > 0, "without fragment {lost}");
        }
    }

    #[test]
    fn when_many_messages_never_end_joining_them_keeps_only_the_latest() {
        // Arrange
        let mut reassembler = Reassembler::default();

        // Act
        for message in 0..20 {
            reassembler.push(&split(message, b"never finished", 2)[0]);
        }

        // Assert
        assert_eq!(reassembler.unfinished.len(), MAX_UNFINISHED);
        assert_eq!(reassembler.lost, 20 - MAX_UNFINISHED);
    }

    #[test]
    fn when_a_notification_is_not_a_fragment_joining_it_counts_it_as_lost() {
        // Arrange
        let mut reassembler = Reassembler::default();

        // Act
        let message = reassembler.push(&[0xff; 5]);

        // Assert
        assert_eq!(message, None);
        assert_eq!(reassembler.lost, 1);
    }
}
