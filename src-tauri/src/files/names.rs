use serde::{Deserialize, Serialize};

use super::error::FileError;

/// Names below the share root. Empty is the root itself.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "Vec<String>", into = "Vec<String>")]
pub struct RelPath(Vec<String>);

const MAX_PARTS: usize = 64;

impl RelPath {
    pub fn parse(parts: Vec<String>) -> Result<Self, FileError> {
        if parts.len() > MAX_PARTS {
            return Err(FileError::BadName);
        }
        for part in &parts {
            check_name(part)?;
        }
        Ok(Self(parts))
    }

    pub fn root() -> Self {
        Self(Vec::new())
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    pub fn parts(&self) -> &[String] {
        &self.0
    }

    pub fn parent_and_name(&self) -> Result<(RelPath, &str), FileError> {
        let (name, parent) = self.0.split_last().ok_or(FileError::BadName)?;
        Ok((Self(parent.to_vec()), name))
    }

    pub fn child(&self, name: &str) -> Result<RelPath, FileError> {
        check_name(name)?;
        let mut parts = self.0.clone();
        parts.push(name.to_string());
        if parts.len() > MAX_PARTS {
            return Err(FileError::BadName);
        }
        Ok(Self(parts))
    }
}

pub const PART: &str = ".sharefolder-part";

pub fn check_name(name: &str) -> Result<(), FileError> {
    let bad = name.is_empty()
        || name == "." || name == ".."
        || name.encode_utf16().count() > 255
        || name.ends_with('.') || name.ends_with(' ')
        || name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        || name.to_ascii_lowercase().ends_with(PART)
        || is_device(name);
    if bad {
        Err(FileError::BadName)
    } else {
        Ok(())
    }
}

fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        return true;
    }
    let Some(rest) = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")) else {
        return false;
    };
    let mut digits = rest.chars();
    matches!((digits.next(), digits.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
}

impl TryFrom<Vec<String>> for RelPath {
    type Error = FileError;

    fn try_from(parts: Vec<String>) -> Result<Self, FileError> {
        Self::parse(parts)
    }
}

impl From<RelPath> for Vec<String> {
    fn from(path: RelPath) -> Self {
        path.0
    }
}
