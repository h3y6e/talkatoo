use prost::Message;

/// Every command this program can send. None of them deletes, erases, unpairs, sets the clock,
/// or stops recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    DeviceInfo,
    DeviceStatus,
    /// Makes the Pendant send its stored pages, beginning at the oldest one each time.
    StartTransfer,
    StopTransfer,
}

#[derive(Clone, PartialEq, Message)]
struct Packet {
    #[prost(uint32, tag = "1")]
    message: u32,
    #[prost(uint32, tag = "3")]
    fragments: u32,
    #[prost(bytes = "vec", tag = "4")]
    payload: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
struct Request {
    #[prost(message, optional, tag = "8")]
    transfer: Option<Transfer>,
    #[prost(message, optional, tag = "14")]
    device_info: Option<Empty>,
    #[prost(message, optional, tag = "21")]
    device_status: Option<Empty>,
    #[prost(message, optional, tag = "30")]
    trailer: Option<Trailer>,
}

#[derive(Clone, PartialEq, Message)]
struct Transfer {
    #[prost(bool, tag = "1")]
    stored_pages: bool,
}

#[derive(Clone, PartialEq, Message)]
struct Empty {}

#[derive(Clone, PartialEq, Message)]
struct Trailer {
    #[prost(int64, tag = "1")]
    request: i64,
}

impl Command {
    /// The bytes of one write. `number` identifies both the message and the request.
    pub fn encode(self, number: u32) -> Vec<u8> {
        let mut request = Request {
            trailer: Some(Trailer {
                request: i64::from(number),
            }),
            ..Request::default()
        };
        match self {
            Self::DeviceInfo => request.device_info = Some(Empty {}),
            Self::DeviceStatus => request.device_status = Some(Empty {}),
            Self::StartTransfer => request.transfer = Some(Transfer { stored_pages: true }),
            Self::StopTransfer => {
                request.transfer = Some(Transfer {
                    stored_pages: false,
                });
            }
        }
        Packet {
            message: number,
            fragments: 1,
            payload: request.encode_to_vec(),
        }
        .encode_to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_each_command_is_encoded_its_bytes_hold_only_fields_8_14_or_21_and_the_request_number() {
        // Arrange
        let commands = [
            Command::DeviceInfo,
            Command::DeviceStatus,
            Command::StartTransfer,
            Command::StopTransfer,
        ];

        // Act
        let encoded = commands.map(|command| command.encode(5));

        // Assert
        let wrapped = |payload: &[u8]| {
            let header = [0x08, 5, 0x18, 1, 0x22, payload.len() as u8];
            [&header, payload].concat()
        };
        let trailer = [0xf2, 0x01, 2, 0x08, 5];
        assert_eq!(encoded[0], wrapped(&[&[0x72, 0][..], &trailer].concat()));
        assert_eq!(
            encoded[1],
            wrapped(&[&[0xaa, 0x01, 0][..], &trailer].concat())
        );
        assert_eq!(
            encoded[2],
            wrapped(&[&[0x42, 2, 0x08, 1][..], &trailer].concat())
        );
        assert_eq!(encoded[3], wrapped(&[&[0x42, 0][..], &trailer].concat()));
    }
}
