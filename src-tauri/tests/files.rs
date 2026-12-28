use std::{fs, os::windows::fs::OpenOptionsExt, process::Command};

use sharefolder::{
    files::{change::{create_folder, delete, rename}, error::FileError, guard::ShareRoot, list::{list, Kind}, names::RelPath},
    transfer::place::{free_name, free_space, mark_from_internet, part_name, show, PartFile},
};

fn rel(parts: &[&str]) -> RelPath {
    RelPath::parse(parts.iter().map(|part| part.to_string()).collect()).unwrap()
}

#[test]
fn a_large_folder_comes_in_pages_without_gaps() {
    let dir = tempfile::tempdir().unwrap();
    for index in 0..1203 {
        fs::write(dir.path().join(format!("{}{index:04}.txt", if index % 2 == 0 { "File" } else { "file" })), "x").unwrap();
    }
    let root = ShareRoot::open(dir.path()).unwrap();
    let (mut names, mut after, mut sizes) = (Vec::new(), None, Vec::new());
    loop {
        let page = list(&root, &rel(&[]), after.as_deref()).unwrap();
        sizes.push(page.entries.len());
        names.extend(page.entries.into_iter().map(|entry| entry.name));
        after = page.next;
        if after.is_none() { break }
    }
    assert_eq!(sizes, [500, 500, 203]);
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 1203);
}

#[test]
fn links_locked_and_unfinished_items_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    fs::create_dir(at("folder")).unwrap();
    fs::write(at("a.txt"), "12345").unwrap();
    fs::write(at("locked.txt"), "x").unwrap();
    fs::write(at("b.txt.12ab34cd.sharefolder-part"), "x").unwrap();
    let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at("link")).arg(outside.path()).output().unwrap();
    assert!(made.status.success());
    let _lock = fs::OpenOptions::new().read(true).share_mode(0).open(at("locked.txt")).unwrap();
    let page = list(&ShareRoot::open(dir.path()).unwrap(), &rel(&[]), None).unwrap();
    let seen: Vec<_> = page.entries.iter().map(|entry| (entry.name.as_str(), entry.kind, entry.size)).collect();
    assert_eq!(seen, [("a.txt", Kind::File, 5), ("folder", Kind::Folder, 0), ("link", Kind::Link, 0), ("locked.txt", Kind::Unavailable, 0)]);
    assert!(page.entries[0].modified > 1_600_000_000_000);
}

#[test]
fn changes_never_replace_and_never_touch_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let root = ShareRoot::open(dir.path()).unwrap();
    create_folder(&root, &rel(&["one"])).unwrap();
    assert_eq!(create_folder(&root, &rel(&["ONE"])), Err(FileError::Exists));
    assert_eq!(create_folder(&root, &rel(&["none", "x"])), Err(FileError::NotFound));
    fs::write(dir.path().join("a.txt"), "a").unwrap();
    fs::write(dir.path().join("b.txt"), "b").unwrap();
    assert_eq!(rename(&root, &rel(&["a.txt"]), &rel(&["b.txt"])), Err(FileError::Exists));
    assert_eq!(fs::read_to_string(dir.path().join("b.txt")).unwrap(), "b");
    rename(&root, &rel(&["a.txt"]), &rel(&["A.txt"])).unwrap();
    rename(&root, &rel(&["A.txt"]), &rel(&["one", "c.txt"])).unwrap();
    assert!(dir.path().join("one/c.txt").exists());
    assert_eq!(rename(&root, &rel(&["one"]), &rel(&["One", "inside"])), Err(FileError::NotAllowed));
    assert_eq!(rename(&root, &rel(&[]), &rel(&["x"])), Err(FileError::NotAllowed));
    assert_eq!(delete(&root, &rel(&[])), Err(FileError::NotAllowed));
    assert_eq!(delete(&root, &rel(&["gone.txt"])), Err(FileError::NotFound));
}

#[test]
fn a_taken_name_gets_a_number() {
    let cases = [("report.pdf", "report (2).pdf"), ("README", "README (2)"), (".gitignore", ".gitignore (2)"), ("a.tar.gz", "a.tar (2).gz")];
    for (name, wanted) in cases {
        assert_eq!(free_name(name, |other| other == name), wanted);
    }
    assert_eq!(free_name("a.txt", |_| false), "a.txt");
    assert_eq!(free_name("a.txt", |name| ["a.txt", "a (2).txt"].contains(&name)), "a (3).txt");
    let long = format!("{}.txt", "🎉".repeat(125));
    let free = free_name(&long, |name| name == long);
    assert!(free.encode_utf16().count() <= 255 && free.ends_with(" (2).txt"), "{free}");
    assert!(part_name(&long).unwrap().encode_utf16().count() <= 255);
}

#[test]
fn a_part_file_is_hidden_and_goes_away_unless_kept() {
    use std::os::windows::fs::MetadataExt;
    let dir = tempfile::tempdir().unwrap();
    let (part, file) = PartFile::create(dir.path(), "a.txt").unwrap();
    let path = part.path.clone();
    assert_eq!(fs::metadata(&path).unwrap().file_attributes() & 2, 2);
    drop(file);
    drop(part);
    assert!(!path.exists());
    let (mut part, file) = PartFile::create(dir.path(), "a.txt").unwrap();
    part.keep();
    let path = part.path.clone();
    drop((file, part));
    show(&path);
    mark_from_internet(&path);
    assert_eq!(fs::metadata(&path).unwrap().file_attributes() & 2, 0);
    let mut stream = path.into_os_string();
    stream.push(":Zone.Identifier");
    assert!(fs::read_to_string(stream).unwrap().contains("ZoneId=3"));
    assert!(free_space(dir.path()).unwrap() > 0);
}
