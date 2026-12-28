use std::{
    os::windows::ffi::OsStrExt,
    path::{Component, Path, Prefix},
};

use windows::Win32::Foundation::MAX_PATH;

use crate::files::error::FileError;

/// For Windows calls: ends with a zero, and long paths get the `\\?\` form.
pub fn wide_path(path: &Path) -> Result<Vec<u16>, FileError> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.is_empty() || wide.contains(&0) {
        return Err(FileError::BadName);
    }
    if wide.len() >= MAX_PATH as usize {
        let absolute = std::path::absolute(path)?;
        let (prefix, skip) = match absolute.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(_) => (r"\\?\", 0),
                Prefix::UNC(..) => (r"\\?\UNC\", 2),
                _ => ("", 0),
            },
            _ => ("", 0),
        };
        wide.clear();
        wide.extend(prefix.encode_utf16());
        wide.extend(absolute.as_os_str().encode_wide().skip(skip));
    }
    wide.push(0);
    Ok(wide)
}
