use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use ring::rand::{SecureRandom, SystemRandom};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES, INVALID_FILE_ATTRIBUTES,
};
use windows_core::PCWSTR;

use crate::files::change::move_new;
use crate::files::error::FileError;
use crate::files::names::{check_name, PART};
use crate::platform::path::wide_path;

const NAME_LIMIT: usize = 255;

fn shorten(text: &str, mut units: usize) -> &str {
    for (index, ch) in text.char_indices() {
        let width = ch.len_utf16();
        if width > units {
            return &text[..index];
        }
        units -= width;
    }
    text
}

pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if name.encode_utf16().count() <= NAME_LIMIT && !taken(name) {
        return name.to_owned();
    }

    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    let extension_units = extension.encode_utf16().count();
    let mut number = 2_u64;
    loop {
        let suffix = format!(" ({number})");
        let budget = NAME_LIMIT - suffix.len();
        let candidate = match budget.checked_sub(extension_units) {
            Some(stem_budget) => format!("{}{suffix}{extension}", shorten(stem, stem_budget)),
            None => format!("{}{suffix}", shorten(name, budget)),
        };
        if !taken(&candidate) {
            return candidate;
        }
        number += 1;
    }
}

pub fn part_name(name: &str) -> Result<String, FileError> {
    check_name(name)?;
    let mut random = [0; 4];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| FileError::Other)?;
    let tag = format!(".{:08x}", u32::from_be_bytes(random));
    let stem = shorten(name, NAME_LIMIT - tag.len() - PART.len());
    let mut name = format!("{stem}{tag}");
    if check_name(&name).is_err() {
        // Truncation can leave a reserved DOS device stem.
        name = format!("{}{tag}", shorten(stem, 2));
        check_name(&name)?;
    }
    name.push_str(PART);
    Ok(name)
}

pub fn free_space(folder: &Path) -> Result<u64, FileError> {
    // UNC roots need the trailing separator.
    let wide = wide_path(&folder.join(""))?;
    let mut available = 0_u64;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut available), None, None) }
        .map_err(|error| {
            let code = error.code().0 as u32;
            if code >> 16 == 0x8007 {
                io::Error::from_raw_os_error((code & 0xffff) as i32).into()
            } else {
                FileError::Other
            }
        })?;
    Ok(available)
}

pub fn mark_from_internet(file: &Path) {
    let mut stream = file.as_os_str().to_os_string();
    stream.push(":Zone.Identifier");
    let _ = fs::write(PathBuf::from(stream), b"[ZoneTransfer]\r\nZoneId=3\r\n");
}

/// Makes a complete part file ready for its real name.
pub fn reveal(part: &Path) {
    show(part);
    mark_from_internet(part);
}

/// Moves the file into `folder` under `name`, or that name with a number. Returns the name.
pub fn move_free(from: &Path, folder: &Path, name: &str) -> Result<String, FileError> {
    for _ in 0..20 {
        let free = free_name(name, |name| match fs::symlink_metadata(folder.join(name)) {
            Err(error) => error.kind() != io::ErrorKind::NotFound,
            Ok(_) => true,
        });
        match move_new(from, &folder.join(&free)) {
            Err(FileError::Exists) => continue,
            result => return result.map(|()| free),
        }
    }
    Err(FileError::Exists)
}

pub struct PartFile {
    pub path: PathBuf,
    keep: bool,
}

impl PartFile {
    pub fn create(folder: &Path, name: &str) -> Result<(Self, File), FileError> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true).attributes(FILE_ATTRIBUTE_HIDDEN.0);
        for _ in 0..4 {
            let path = folder.join(part_name(name)?);
            match options.open(&path) {
                Ok(file) => return Ok((Self { path, keep: false }, file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        }
        Err(FileError::Exists)
    }

    pub fn keep(&mut self) {
        self.keep = true;
    }
}

impl Drop for PartFile {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub fn show(path: &Path) {
    let Ok(wide) = wide_path(path) else { return };
    let attributes = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
    if attributes == INVALID_FILE_ATTRIBUTES || attributes & FILE_ATTRIBUTE_HIDDEN.0 == 0 {
        return;
    }
    let visible = attributes & !FILE_ATTRIBUTE_HIDDEN.0;
    let flags = if visible == 0 {
        FILE_ATTRIBUTE_NORMAL
    } else {
        FILE_FLAGS_AND_ATTRIBUTES(visible)
    };
    let _ = unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), flags) };
}
