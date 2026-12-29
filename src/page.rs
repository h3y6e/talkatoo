use std::fmt;

use prost::Message;

pub const SECTOR_SIZE: usize = 4096;
const BYTES_PER_LINE: usize = 16;
const PAGE_NUMBER_AT: usize = 0x12;
/// Unix seconds, taken when the page was written.
const WRITTEN_AT: usize = 0x16;
const LENGTH_AT: usize = 0x38;
const PAYLOAD_AT: usize = 0x3C;
const CHECKSUM_AT: usize = SECTOR_SIZE - 4;
const ERASED: u32 = u32::MAX;
/// Earlier times count from the start of the device, whose clock was not yet set: 2020-01-01.
const CLOCK_SET_MS: i64 = 1_577_836_800_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalid {
    Line(usize),
    LineCount(usize),
    Size(usize),
    Erased,
    Checksum { stored: u32, computed: u32 },
    PageNumber { expected: u32, found: u32 },
    Length(u32),
    Payload(String),
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line(line) => write!(f, "line {line} is not the expected hex dump line"),
            Self::LineCount(count) => write!(f, "the hex dump has {count} lines"),
            Self::Size(size) => write!(f, "the sector has {size} bytes"),
            Self::Erased => write!(f, "the sector is erased"),
            Self::Checksum { stored, computed } => {
                write!(f, "checksum {computed:08x} does not match {stored:08x}")
            }
            Self::PageNumber { expected, found } => {
                write!(f, "the sector holds page {found}, not {expected}")
            }
            Self::Length(length) => write!(f, "a payload of {length} bytes does not fit"),
            Self::Payload(cause) => write!(f, "the payload does not decode: {cause}"),
        }
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct FlashPage {
    #[prost(int64, tag = "1")]
    pub time_ms: i64,
    #[prost(message, repeated, tag = "3")]
    pub chunks: Vec<Chunk>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Chunk {
    /// Can be negative: a chunk may start just before its page.
    #[prost(int64, tag = "1")]
    pub offset_ms: i64,
    #[prost(message, optional, tag = "2")]
    pub audio: Option<Audio>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Audio {
    #[prost(bytes = "vec", repeated, tag = "4")]
    pub opus: Vec<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "13")]
    pub encrypted: Option<Vec<u8>>,
}

pub fn parse_dump(dump: &str) -> Result<Vec<u8>, Invalid> {
    let mut sector = Vec::with_capacity(SECTOR_SIZE);
    let mut count = 0;
    for line in dump.split_terminator("\r\n") {
        let bytes = parse_line(line).ok_or(Invalid::Line(count))?;
        if line != format_line(count * BYTES_PER_LINE, &bytes) {
            return Err(Invalid::Line(count));
        }
        sector.extend(bytes);
        count += 1;
    }
    if sector.len() != SECTOR_SIZE {
        return Err(Invalid::LineCount(count));
    }
    Ok(sector)
}

fn parse_line(line: &str) -> Option<[u8; BYTES_PER_LINE]> {
    let mut bytes = [0; BYTES_PER_LINE];
    let mut words = line.get(10..59)?.split_ascii_whitespace();
    for byte in &mut bytes {
        *byte = u8::from_str_radix(words.next()?, 16).ok()?;
    }
    Some(bytes)
}

/// Formats a line as the device does, so that parsing can require an exact match.
fn format_line(offset: usize, bytes: &[u8; BYTES_PER_LINE]) -> String {
    let hex = |half: &[u8]| -> String { half.iter().map(|b| format!("{b:02x} ")).collect() };
    let text = |half: &[u8]| -> String {
        half.iter()
            .map(|&b| {
                if b == b' ' || b.is_ascii_graphic() {
                    b as char
                } else {
                    '.'
                }
            })
            .collect()
    };
    let (left, right) = bytes.split_at(BYTES_PER_LINE / 2);
    format!(
        "{offset:08X}: {} {}|{} {}|",
        hex(left),
        hex(right),
        text(left),
        text(right)
    )
}

pub fn decode(sector: &[u8], expected: u32) -> Result<FlashPage, Invalid> {
    if sector.len() != SECTOR_SIZE {
        return Err(Invalid::Size(sector.len()));
    }
    let length = u32_at(sector, LENGTH_AT);
    if length == ERASED {
        return Err(Invalid::Erased);
    }
    let stored = u32_at(sector, CHECKSUM_AT);
    let computed = crc32fast::hash(&sector[..CHECKSUM_AT]);
    if stored != computed {
        return Err(Invalid::Checksum { stored, computed });
    }
    let found = u32_at(sector, PAGE_NUMBER_AT);
    if found != expected {
        return Err(Invalid::PageNumber { expected, found });
    }
    let payload = sector[PAYLOAD_AT..CHECKSUM_AT]
        .get(..length as usize)
        .ok_or(Invalid::Length(length))?;
    let mut page =
        FlashPage::decode(payload).map_err(|cause| Invalid::Payload(cause.to_string()))?;
    if page.time_ms < CLOCK_SET_MS {
        let written_ms = i64::from(u32_at(sector, WRITTEN_AT)) * 1000;
        let last_offset_ms = page.chunks.last().map_or(0, |chunk| chunk.offset_ms);
        page.time_ms = written_ms.saturating_sub(last_offset_ms);
    }
    Ok(page)
}

fn u32_at(sector: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(sector[at..at + 4].try_into().expect("the slice is 4 bytes"))
}

#[cfg(test)]
pub mod fixture {
    use super::*;

    /// Counts prepared pages, so it runs ahead of the page number once a write is dropped.
    const COUNTER_AT: usize = 0x0A;

    pub fn sector(number: u32, page: &FlashPage) -> Vec<u8> {
        sector_counted(u64::from(number), number, page)
    }

    pub fn sector_counted(counter: u64, number: u32, page: &FlashPage) -> Vec<u8> {
        let payload = page.encode_to_vec();
        let mut sector = vec![0; SECTOR_SIZE];
        sector[COUNTER_AT..][..8].copy_from_slice(&counter.to_le_bytes());
        sector[PAGE_NUMBER_AT..][..4].copy_from_slice(&number.to_le_bytes());
        sector[LENGTH_AT..][..4].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        sector[PAYLOAD_AT..][..payload.len()].copy_from_slice(&payload);
        let checksum = crc32fast::hash(&sector[..CHECKSUM_AT]);
        sector[CHECKSUM_AT..].copy_from_slice(&checksum.to_le_bytes());
        sector
    }

    pub fn sector_written_at(seconds: u32, number: u32, page: &FlashPage) -> Vec<u8> {
        let mut sector = sector(number, page);
        sector[WRITTEN_AT..][..4].copy_from_slice(&seconds.to_le_bytes());
        let checksum = crc32fast::hash(&sector[..CHECKSUM_AT]);
        sector[CHECKSUM_AT..].copy_from_slice(&checksum.to_le_bytes());
        sector
    }

    pub fn dump(sector: &[u8]) -> String {
        sector
            .as_chunks()
            .0
            .iter()
            .enumerate()
            .map(|(i, line)| format_line(i * BYTES_PER_LINE, line) + "\r\n")
            .collect()
    }

    /// `count` packets of synthetic 20 ms mono Opus, the first one at `offset_ms`.
    pub fn audio(offset_ms: i64, count: usize) -> Vec<Chunk> {
        (0..count)
            .map(|i| Chunk {
                offset_ms: offset_ms + 20 * i as i64,
                audio: Some(Audio {
                    opus: vec![vec![0xb8, 0xff, 0xfe, i as u8]],
                    encrypted: None,
                }),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{fixture::*, *};

    fn page() -> FlashPage {
        FlashPage {
            time_ms: 1_700_000_000_000,
            chunks: audio(-2, 3),
        }
    }

    #[test]
    fn when_a_clean_dump_has_negative_offsets_decoding_it_restores_the_page() {
        // Arrange
        let dump = dump(&sector(7, &page()));

        // Act
        let decoded = decode(&parse_dump(&dump).unwrap(), 7);

        // Assert
        assert_eq!(decoded, Ok(page()));
    }

    #[test]
    fn when_the_layout_is_a_known_device_line_parsing_it_yields_its_bytes() {
        // Arrange
        let line = "00000030: 00 00 00 00 00 00 00 00  61 0f 00 00 08 20 7e 7f |........ a.... ~.|";

        // Act
        let bytes = parse_line(line).unwrap();

        // Assert
        assert_eq!(bytes[8..], [0x61, 0x0f, 0, 0, 8, 0x20, 0x7e, 0x7f]);
        assert_eq!(format_line(0x30, &bytes), line);
    }

    #[test]
    fn when_log_output_is_mixed_into_a_dump_parsing_it_fails() {
        // Arrange
        let clean = dump(&sector(7, &page()));
        let log = "[00:19:18.546,752] <inf> storage: Session num:1 started with err:0\r\n";
        let at = clean.match_indices("\r\n").nth(99).unwrap().0;
        let between_lines = format!("{}{log}{}", &clean[..at + 2], &clean[at + 2..]);
        let inside_a_line = format!("{}{log}{}", &clean[..at - 30], &clean[at - 30..]);
        let line_lost = format!("{}{}", &clean[..at], &clean[at + 80..]);

        // Act
        let results = [between_lines, inside_a_line, line_lost].map(|d| parse_dump(&d));

        // Assert
        assert_eq!(results[0], Err(Invalid::Line(100)));
        assert_eq!(results[1], Err(Invalid::Line(99)));
        assert!(results[2].is_err());
    }

    #[test]
    fn when_two_dump_lines_are_swapped_parsing_it_fails() {
        // Arrange
        let clean = dump(&sector(7, &page()));
        let mut lines: Vec<_> = clean.split_inclusive("\r\n").collect();
        lines.swap(98, 99);

        // Act
        let result = parse_dump(&lines.concat());

        // Assert
        assert_eq!(result, Err(Invalid::Line(98)));
    }

    #[test]
    fn when_a_byte_changed_but_the_dump_is_well_formed_decoding_it_fails() {
        // Arrange
        let mut sector = sector(7, &page());
        sector[0x40] ^= 1;

        // Act
        let decoded = decode(&parse_dump(&dump(&sector)).unwrap(), 7);

        // Assert
        assert!(matches!(decoded, Err(Invalid::Checksum { .. })));
    }

    #[test]
    fn when_the_counter_differs_from_the_page_number_decoding_matches_only_the_page_number() {
        // Arrange
        let requested = sector_counted(8, 7, &page());
        let another = sector_counted(7, 6, &page());

        // Act
        let results = [requested, another].map(|sector| decode(&sector, 7));

        // Assert
        assert_eq!(results[0], Ok(page()));
        assert_eq!(
            results[1],
            Err(Invalid::PageNumber {
                expected: 7,
                found: 6
            })
        );
    }

    #[test]
    fn when_a_page_began_before_the_clock_was_set_decoding_it_dates_it_from_the_time_of_writing() {
        // Arrange
        let page = FlashPage {
            time_ms: 841,
            chunks: audio(0, 51),
        };
        let sector = sector_written_at(1_700_000_001, 7, &page);

        // Act
        let decoded = decode(&sector, 7).unwrap();

        // Assert
        assert_eq!(decoded.time_ms, 1_700_000_000_000);
    }

    #[test]
    fn when_the_sector_is_erased_decoding_it_reports_that() {
        // Arrange
        let sector = vec![0xff; SECTOR_SIZE];

        // Act
        let decoded = decode(&sector, 7);

        // Assert
        assert_eq!(decoded, Err(Invalid::Erased));
    }
}
