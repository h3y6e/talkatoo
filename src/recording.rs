use std::borrow::Cow;

use jiff::Timestamp;
use ogg::{PacketWriteEndInfo, PacketWriter};

use crate::{
    error::{Code, Error, Result},
    page::FlashPage,
};

/// A longer pause than this starts a new recording. The Pendant also stops and restarts when
/// speech pauses for a second or two, which should not split a conversation.
const MAX_PAUSE_MS: u64 = 5_000;
/// Ogg Opus counts time in 48 kHz samples, whatever the input rate.
const SAMPLES_PER_MS: u64 = 48;
const INPUT_RATE: u32 = 16_000;
const SAMPLES_PER_OGG_PAGE: u64 = 1_000 * SAMPLES_PER_MS;

#[derive(Debug)]
pub struct Recording {
    pub first_page: u32,
    pub last_page: u32,
    pub start_ms: i64,
    end_ms: i64,
    packets: Vec<Vec<u8>>,
}

impl Recording {
    pub fn duration_ms(&self) -> u64 {
        self.packets.iter().map(|p| samples(p)).sum::<u64>() / SAMPLES_PER_MS
    }

    pub fn started_at(&self) -> Result<Timestamp> {
        Timestamp::from_millisecond(self.start_ms)
            .map_err(|cause| Error::unexpected("a recording has an invalid start time", cause))
    }

    pub fn to_ogg(&self) -> Result<Vec<u8>> {
        let failed = |cause| Error::unexpected("cannot write Ogg", cause);
        let serial = self.first_page;
        let mut writer = PacketWriter::new(Vec::new());
        for header in [opus_head(), opus_tags()] {
            writer
                .write_packet(header, serial, PacketWriteEndInfo::EndPage, 0)
                .map_err(failed)?;
        }
        let (mut position, mut page_start) = (0, 0);
        for (i, packet) in self.packets.iter().enumerate() {
            position += samples(packet);
            let end = if i + 1 == self.packets.len() {
                PacketWriteEndInfo::EndStream
            } else if position - page_start >= SAMPLES_PER_OGG_PAGE {
                page_start = position;
                PacketWriteEndInfo::EndPage
            } else {
                PacketWriteEndInfo::NormalPacket
            };
            writer
                .write_packet(Cow::Borrowed(packet.as_slice()), serial, end, position)
                .map_err(failed)?;
        }
        Ok(writer.into_inner())
    }
}

#[derive(Default)]
pub struct Recordings(Vec<Recording>);

impl Recordings {
    pub fn add(&mut self, number: u32, page: FlashPage) -> Result<()> {
        for chunk in page.chunks {
            let Some(audio) = chunk.audio else { continue };
            if audio.encrypted.is_some() {
                return Err(Error::new(
                    Code::EncryptedAudio,
                    format!("page {number} holds encrypted audio, which cannot be converted"),
                ));
            }
            let mut start_ms = page.time_ms.saturating_add(chunk.offset_ms);
            for packet in audio.opus {
                let length = samples(&packet);
                if length == 0 {
                    return Err(Error::new(
                        Code::InvalidPage,
                        format!("page {number} holds an invalid Opus packet"),
                    ));
                }
                let end_ms = start_ms.saturating_add((length / SAMPLES_PER_MS) as i64);
                match self.0.last_mut() {
                    Some(last) if last.end_ms.abs_diff(start_ms) <= MAX_PAUSE_MS => {
                        last.last_page = number;
                        last.end_ms = end_ms;
                        last.packets.push(packet);
                    }
                    _ => self.0.push(Recording {
                        first_page: number,
                        last_page: number,
                        start_ms,
                        end_ms,
                        packets: vec![packet],
                    }),
                }
                start_ms = end_ms;
            }
        }
        Ok(())
    }

    /// Takes the recordings that no later page can continue.
    pub fn take_closed(&mut self) -> Vec<Recording> {
        let closed = self.0.len().saturating_sub(1);
        self.0.drain(..closed).collect()
    }

    pub fn finish(self) -> Vec<Recording> {
        self.0
    }
}

/// The length of an Opus packet, from its table-of-contents byte (RFC 6716, section 3.1).
fn samples(packet: &[u8]) -> u64 {
    let Some(&toc) = packet.first() else { return 0 };
    let config = toc >> 3;
    let frame = match config {
        0..12 => [480, 960, 1920, 2880][config as usize % 4],
        12..16 => [480, 960][config as usize % 2],
        _ => [120, 240, 480, 960][config as usize % 4],
    };
    let frames = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => packet.get(1).map_or(0, |count| u64::from(count & 0x3f)),
    };
    frame * frames
}

/// RFC 7845, section 5.1. The encoder delay is unknown, so nothing is skipped.
fn opus_head() -> Vec<u8> {
    let mut head = b"OpusHead".to_vec();
    head.extend([1, 1]);
    head.extend(0u16.to_le_bytes());
    head.extend(INPUT_RATE.to_le_bytes());
    head.extend([0, 0, 0]);
    head
}

/// RFC 7845, section 5.2.
fn opus_tags() -> Vec<u8> {
    let vendor = b"talkatoo";
    let mut tags = b"OpusTags".to_vec();
    tags.extend((vendor.len() as u32).to_le_bytes());
    tags.extend(vendor);
    tags.extend(0u32.to_le_bytes());
    tags
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use ogg::PacketReader;

    use super::*;
    use crate::page::{Audio, Chunk, fixture::audio};

    fn collect(pages: Vec<(i64, Vec<Chunk>)>) -> Vec<Recording> {
        let mut recordings = Recordings::default();
        for (number, (time_ms, chunks)) in (1..).zip(pages) {
            recordings
                .add(number, FlashPage { time_ms, chunks })
                .unwrap();
        }
        recordings.finish()
    }

    #[test]
    fn when_offsets_are_negative_and_a_page_has_no_audio_the_recording_stays_whole() {
        // Arrange
        let pages = vec![
            (100_000, audio(0, 50)),
            (101_002, audio(-2, 50)),
            (102_000, vec![Chunk::default()]),
            (103_500, audio(0, 50)),
        ];

        // Act
        let recordings = collect(pages);

        // Assert
        assert_eq!(recordings.len(), 1);
        assert_eq!(recordings[0].start_ms, 100_000);
        assert_eq!(recordings[0].duration_ms(), 3_000);
        assert_eq!((recordings[0].first_page, recordings[0].last_page), (1, 4));
    }

    #[test]
    fn when_audio_pauses_or_the_clock_jumps_back_a_new_recording_starts() {
        // Arrange
        let pages = vec![
            (100_000, audio(0, 50)),
            (106_001, audio(0, 50)),
            (841, audio(0, 50)),
        ];

        // Act
        let recordings = collect(pages);

        // Assert
        let starts: Vec<_> = recordings.iter().map(|r| r.start_ms).collect();
        assert_eq!(starts, [100_000, 106_001, 841]);
    }

    #[test]
    fn when_a_recording_is_written_as_ogg_the_opus_packets_are_unchanged() {
        // Arrange
        let recording = collect(vec![(100_000, audio(0, 120))]).remove(0);

        // Act
        let ogg = recording.to_ogg().unwrap();

        // Assert
        let mut reader = PacketReader::new(Cursor::new(ogg));
        let mut packets = Vec::new();
        while let Some(packet) = reader.read_packet().unwrap() {
            packets.push(packet);
        }
        assert!(packets[0].data.starts_with(b"OpusHead"));
        assert!(packets[1].data.starts_with(b"OpusTags"));
        let audio: Vec<_> = packets[2..].iter().map(|p| p.data.clone()).collect();
        assert_eq!(audio, recording.packets);
        assert_eq!(packets.last().unwrap().absgp_page(), 120 * 960);
        assert!(packets.last().unwrap().last_in_stream());
    }

    #[test]
    fn when_a_page_holds_encrypted_audio_adding_it_fails() {
        // Arrange
        let chunk = Chunk {
            offset_ms: 0,
            audio: Some(Audio {
                opus: Vec::new(),
                encrypted: Some(vec![1]),
            }),
        };

        // Act
        let result = Recordings::default().add(
            1,
            FlashPage {
                time_ms: 0,
                chunks: vec![chunk],
            },
        );

        // Assert
        assert_eq!(result.unwrap_err().code, Code::EncryptedAudio);
    }
}
