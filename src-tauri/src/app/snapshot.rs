//! What the page gets. The field names are those of `src/api/api.ts`.
use serde::Serialize;

use crate::{
    host::server::{GuestInfo, RequestInfo},
    link::message::Access,
    transfer::info::{Direction, TransferInfo, TransferState},
};

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct PersonView {
    pub id: String,
    pub name: String,
    pub avatar: u8,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct RequestView {
    #[serde(flatten)]
    pub person: PersonView,
    pub address: String,
    pub code: String,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct GuestView {
    #[serde(flatten)]
    pub person: PersonView,
    pub address: String,
    pub access: Access,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(tag = "mode", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum SessionView {
    Idle {
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    Hosting { folder: String, addresses: Vec<String>, requests: Vec<RequestView>, guests: Vec<GuestView> },
    Looking {
        hosts: Vec<PersonView>,
        public_network: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    Waiting {
        host: PersonView,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<String>,
    },
    Joined { host: PersonView, folder: String, access: Access },
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct FailureView {
    path: String,
    error: String,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct TransferView {
    pub id: u32,
    pub direction: &'static str,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guest: Option<String>,
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub done: u64,
    pub total: u64,
    pub speed: u64,
    pub failures: Vec<FailureView>,
}

impl From<&RequestInfo> for RequestView {
    fn from(request: &RequestInfo) -> Self {
        let person = PersonView { id: request.id.to_string(), name: request.name.clone(), avatar: request.avatar };
        Self { person, address: request.address.to_string(), code: spaced(&request.code) }
    }
}

impl From<&GuestInfo> for GuestView {
    fn from(guest: &GuestInfo) -> Self {
        let person = PersonView { id: guest.id.to_string(), name: guest.name.clone(), avatar: guest.avatar };
        Self { person, address: guest.address.to_string(), access: guest.access }
    }
}

impl From<TransferInfo> for TransferView {
    fn from(info: TransferInfo) -> Self {
        let (state, error) = match info.state {
            TransferState::Waiting => ("Waiting", None),
            TransferState::Running => ("Running", None),
            TransferState::Done => ("Done", None),
            TransferState::Interrupted => ("Interrupted", None),
            TransferState::Cancelled => ("Cancelled", None),
            TransferState::Failed { error } => ("Failed", Some(error.to_string())),
        };
        Self {
            id: info.id,
            direction: match info.direction {
                Direction::Download => "Download",
                Direction::Upload => "Upload",
            },
            name: info.name,
            guest: info.guest.map(|id| id.to_string()),
            state,
            error,
            done: info.done,
            total: info.total,
            speed: info.speed,
            failures: info.failures.into_iter().map(|one| FailureView { path: one.path, error: one.error.to_string() }).collect(),
        }
    }
}

/// `482915` as `482 915`, easier to compare.
pub fn spaced(code: &str) -> String {
    let (first, last) = code.split_at_checked(3).unwrap_or((code, ""));
    format!("{first} {last}").trim_end().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    #[test]
    fn json_has_the_names_of_the_page() {
        let person = PersonView { id: "7".into(), name: "Kim".into(), avatar: 2 };
        let kim = json!({ "id": "7", "name": "Kim", "avatar": 2 });
        let guest = GuestView { person: person.clone(), address: "10.0.0.2".into(), access: Access::ViewOnly };
        let cases = [
            (SessionView::Idle { reason: None }, json!({ "mode": "idle" })),
            (
                SessionView::Hosting { folder: "D:\\A".into(), addresses: vec!["10.0.0.1".into()], requests: vec![], guests: vec![guest] },
                json!({ "mode": "hosting", "folder": "D:\\A", "addresses": ["10.0.0.1"], "requests": [],
                    "guests": [{ "id": "7", "name": "Kim", "avatar": 2, "address": "10.0.0.2", "access": "ViewOnly" }] }),
            ),
            (
                SessionView::Looking { hosts: vec![person.clone()], public_network: true, reason: Some("x".into()) },
                json!({ "mode": "looking", "hosts": [kim], "publicNetwork": true, "reason": "x" }),
            ),
            (SessionView::Waiting { host: person.clone(), code: None }, json!({ "mode": "waiting", "host": kim })),
            (
                SessionView::Joined { host: person, folder: "A".into(), access: Access::Full },
                json!({ "mode": "joined", "host": kim, "folder": "A", "access": "Full" }),
            ),
        ];
        for (view, expected) in cases {
            assert_eq!(to_value(view).unwrap(), expected);
        }
        assert_eq!(spaced("076331"), "076 331");
    }
}
