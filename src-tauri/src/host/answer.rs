use super::access::allowed;
use crate::{
    files::{change, error::FileError, guard::ShareRoot, list::list},
    link::message::{Access, Answer, Ask},
};

pub fn answer(root: &ShareRoot, access: Access, ask: Ask) -> Answer {
    if !allowed(access, &ask) {
        return Answer::Failed { error: FileError::NotAllowed };
    }
    let result = match ask {
        Ask::List { path, after } => list(root, &path, after.as_deref()).map(Answer::Page),
        Ask::CreateFolder { path } => change::create_folder(root, &path).map(|()| Answer::Done),
        Ask::Rename { from, to } => change::rename(root, &from, &to).map(|()| Answer::Done),
        Ask::Delete { path } => change::delete(root, &path).map(|()| Answer::Done),
    };
    match result {
        Ok(answer) => answer,
        Err(error) => Answer::Failed { error },
    }
}
