use std::env;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf, Prefix};

pub struct Special {
    pub windows: PathBuf,
    pub programs: Vec<PathBuf>,
    pub profile: PathBuf,
}

impl Special {
    pub fn of_this_pc() -> Self {
        Self {
            windows: env_path("SystemRoot"),
            programs: ["ProgramFiles", "ProgramFiles(x86)"]
                .into_iter()
                .map(env_path)
                .filter(|path| !path.as_os_str().is_empty())
                .collect(),
            profile: env_path("USERPROFILE"),
        }
    }
}

pub fn warning(folder: &Path, special: &Special) -> Option<String> {
    let folder = Folder::from_path(folder)?;
    if let (Root::Drive(drive), true) = (&folder.root, folder.parts.is_empty()) {
        return Some(format!("This shares the whole drive {}:.", char::from(*drive)));
    }
    folder
        .warning_for(&special.windows, "the Windows folder", true)
        .or_else(|| {
            special
                .programs
                .iter()
                .find_map(|path| folder.warning_for(path, "the Program Files folder", true))
        })
        .or_else(|| folder.warning_for(&special.profile, "your profile folder", false))
}

pub fn computer_name() -> String {
    env::var("COMPUTERNAME")
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Laptop".to_owned())
}

pub fn default_downloads() -> PathBuf {
    env_path("USERPROFILE").join("Downloads").join("ShareFolder")
}

fn env_path(key: &str) -> PathBuf {
    env::var_os(key).map(PathBuf::from).unwrap_or_default()
}

#[derive(PartialEq, Eq)]
enum Root {
    Drive(u8),
    Unc(Vec<u32>, Vec<u32>),
}

#[derive(PartialEq, Eq)]
struct Folder {
    root: Root,
    parts: Vec<Vec<u32>>,
}

impl Folder {
    fn from_path(path: &Path) -> Option<Self> {
        let mut components = path.components();
        let Some(Component::Prefix(prefix)) = components.next() else {
            return None;
        };
        let root = match prefix.kind() {
            Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                if !matches!(components.next(), Some(Component::RootDir)) {
                    return None;
                }
                Root::Drive(drive.to_ascii_uppercase())
            }
            Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share)
                if !server.is_empty() && !share.is_empty() =>
            {
                Root::Unc(folded(server), folded(share))
            }
            Prefix::Verbatim(namespace) if namespace.eq_ignore_ascii_case(OsStr::new("UNC")) => {
                let (
                    Some(Component::RootDir),
                    Some(Component::Normal(server)),
                    Some(Component::Normal(share)),
                ) = (components.next(), components.next(), components.next())
                else {
                    return None;
                };
                Root::Unc(folded(server), folded(share))
            }
            _ => return None,
        };
        let mut parts = Vec::new();
        for component in components {
            match component {
                Component::Normal(name) => parts.push(folded(name)),
                Component::ParentDir => {
                    let _ = parts.pop();
                }
                _ => {}
            }
        }
        Some(Self { root, parts })
    }

    fn contains(&self, other: &Self) -> bool {
        self.root == other.root && other.parts.starts_with(&self.parts)
    }

    fn warning_for(&self, path: &Path, label: &str, include_subfolders: bool) -> Option<String> {
        let special = Self::from_path(path)?;
        if self == &special {
            Some(format!("This shares {label}."))
        } else if self.contains(&special) {
            Some(format!("This shares a folder that contains {label}."))
        } else if include_subfolders && special.contains(self) {
            Some(format!("This shares a folder inside {label}."))
        } else {
            None
        }
    }
}

fn folded(name: &OsStr) -> Vec<u32> {
    char::decode_utf16(name.encode_wide())
        .map(|scalar| match scalar {
            Ok(ch) => {
                let mut upper = ch.to_uppercase();
                match (upper.next(), upper.next()) {
                    (Some(ch), None) => u32::from(ch),
                    _ => u32::from(ch),
                }
            }
            Err(error) => u32::from(error.unpaired_surrogate()),
        })
        .collect()
}
