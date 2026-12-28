use serde::{Deserialize, Serialize};

use crate::files::{error::FileError, list::Page, names::RelPath};

pub const VERSION: u16 = 1;
pub type Bytes32 = [u8; 32];

/// Read before `Hello`, so another version gets a clear refusal.
#[derive(Debug, Deserialize)]
pub struct HelloVersion {
    pub version: u16,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Hello {
    Control { version: u16, commit: Bytes32 },
    Transfer { version: u16, start: TransferStart },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum HostHello {
    Nonce { nonce: Bytes32, name: String, avatar: u8 },
    Refused { why: Refusal },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Reveal {
    pub nonce: Bytes32,
    pub name: String,
    pub avatar: u8,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Decision {
    /// `folder` is its name only, never a path.
    Accepted { folder: String, access: Access },
    Refused { why: Refusal },
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Refusal {
    Version { host: u16 },
    Busy,
    Wait { seconds: u64 },
    Declined,
    Expired,
    Stopped,
    NotAccepted,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ToHost {
    Ask { id: u32, what: Ask },
    Ping,
    Leave,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Ask {
    List { path: RelPath, after: Option<String> },
    CreateFolder { path: RelPath },
    Rename { from: RelPath, to: RelPath },
    Delete { path: RelPath },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ToGuest {
    Answer { id: u32, result: Answer },
    Access { access: Access },
    Ended { why: Ending },
    Ping,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Answer {
    Page(Page),
    Done,
    Failed { error: FileError },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Ending {
    Stopped,
    Disconnected,
    FolderGone,
    NetworkPublic,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Access {
    ViewOnly,
    Full,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Stamp {
    pub size: u64,
    pub modified: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TransferStart {
    Download { path: RelPath, from: u64, expect: Option<Stamp> },
    Upload { path: RelPath, size: u64, exists: IfExists },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum IfExists {
    Refuse,
    Replace,
    KeepBoth,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Ready {
    Go { stamp: Stamp },
    Failed { error: FileError },
    Refused { why: Refusal },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum End {
    Complete { sha256: Bytes32 },
    Failed { error: FileError },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Stored {
    Done { name: String },
    Failed { error: FileError },
}
