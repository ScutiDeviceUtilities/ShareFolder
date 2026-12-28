use crate::link::message::{Access, Ask};

pub fn allowed(access: Access, ask: &Ask) -> bool {
    match ask {
        Ask::List { .. } => true,
        Ask::CreateFolder { .. } | Ask::Rename { .. } | Ask::Delete { .. } => {
            access == Access::Full
        }
    }
}
