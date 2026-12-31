//! What the Pendant sends, as recovered from the official app by pendant-cli.

use prost::Message;

#[derive(Clone, PartialEq, Message)]
pub struct Reply {
    #[prost(message, optional, tag = "1")]
    pub info: Option<DeviceInfo>,
    #[prost(message, optional, tag = "2")]
    pub page: Option<StoredPage>,
    #[prost(message, optional, tag = "5")]
    pub status: Option<DeviceStatus>,
    #[prost(message, optional, tag = "6")]
    pub answer: Option<Answer>,
}

#[derive(Clone, PartialEq, Message)]
pub struct DeviceInfo {
    #[prost(string, tag = "3")]
    pub firmware: String,
    #[prost(uint64, tag = "5")]
    pub storage: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct DeviceStatus {
    #[prost(message, optional, tag = "5")]
    pub storage: Option<StorageState>,
}

#[derive(Clone, Copy, PartialEq, Eq, Message)]
pub struct StorageState {
    #[prost(uint32, tag = "1")]
    pub oldest: u32,
    /// -1 when nothing is stored.
    #[prost(int32, tag = "2")]
    pub newest: i32,
    #[prost(uint32, tag = "3")]
    pub session: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Answer {
    #[prost(int64, tag = "1")]
    pub request: i64,
    #[prost(message, optional, tag = "2")]
    pub error: Option<RequestError>,
}

#[derive(Clone, PartialEq, Message)]
pub struct RequestError {
    #[prost(int32, tag = "1")]
    pub category: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct StoredPage {
    /// 1 for live audio and 3 for command output, which are not stored pages.
    #[prost(int32, tag = "1")]
    pub source: i32,
    #[prost(int32, tag = "2")]
    pub session: i32,
    #[prost(int32, tag = "3")]
    pub run: i32,
    #[prost(int64, tag = "4")]
    pub counter: i64,
    #[prost(int32, tag = "5")]
    pub number: i32,
    #[prost(bytes = "vec", tag = "6")]
    pub payload: Vec<u8>,
    /// Why the Pendant could not read the page; it then sends no payload.
    #[prost(int32, tag = "7")]
    pub error: i32,
}

impl StoredPage {
    pub fn is_stored(&self) -> bool {
        !matches!(self.source, 1 | 3)
    }
}
