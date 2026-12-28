use std::{fs, path::Path};

use sharefolder::{files::{error::FileError, recycle::recycle}, platform::network::{adapters, usable}};

#[test]
fn a_file_and_a_full_folder_go_to_the_bin() {
    let folder = tempfile::Builder::new().prefix("sharefolder-test-").tempdir().unwrap();
    let file = folder.path().join("sharefolder test file.txt");
    fs::write(&file, "x").unwrap();
    assert_eq!(recycle(Path::new(&format!(r"\\?\{}", file.display()))), Ok(()));
    assert!(!file.exists());
    let inner = folder.path().join("sharefolder test folder");
    fs::create_dir(&inner).unwrap();
    fs::write(inner.join("a.txt"), "x").unwrap();
    assert_eq!(recycle(&inner), Ok(()));
    assert!(!inner.exists());
}

#[test]
fn what_cannot_be_recycled_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let long = folder.path().join("a".repeat(250));
    for path in [Path::new(r"\\?\UNC\server\share\a.txt"), Path::new(r"\\server\share\a.txt"), Path::new(r"C:\"), Path::new("a.txt"), &long, &folder.path().join("none.txt")] {
        assert_eq!(recycle(path), Err(FileError::NotRecyclable), "{path:?}");
    }
}

#[test]
fn a_file_in_use_is_kept() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("sharefolder in use.txt");
    fs::write(&file, "x").unwrap();
    let held = { use std::os::windows::fs::OpenOptionsExt; fs::OpenOptions::new().read(true).share_mode(1).open(&file).unwrap() };
    assert_eq!(recycle(&file), Err(FileError::NotRecyclable));
    assert!(file.exists());
    drop(held);
}

#[test]
fn network_connections_are_listed() {
    let found = adapters().unwrap();
    for adapter in &found { println!("{} {:?}", adapter.name, adapter.category); }
    assert!(usable(&found).len() <= found.len());
}
