use crate::files::error::FileError;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Download,
    Upload,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TransferState {
    Waiting,
    Running,
    Done,
    Interrupted,
    Cancelled,
    Failed { error: FileError },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Failure {
    /// Below the transferred folder, never a full path.
    pub path: String,
    pub error: FileError,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TransferInfo {
    pub id: u32,
    pub direction: Direction,
    pub name: String,
    /// Only on the host.
    pub guest: Option<u32>,
    pub state: TransferState,
    pub done: u64,
    pub total: u64,
    pub speed: u64,
    pub failures: Vec<Failure>,
}
