use std::{fs, path::Path, process::Command};

use sharefolder::files::{error::FileError, guard::ShareRoot, names::RelPath};

fn rel(parts: &[&str]) -> RelPath {
    RelPath::parse(parts.iter().map(|part| part.to_string()).collect()).unwrap()
}

fn junction(link: &Path, target: &Path) {
    let made = Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(link).arg(target).output().unwrap();
    assert!(made.status.success());
}

#[test]
fn dangerous_names_are_refused() {
    let long = "a".repeat(256);
    let names = ["", ".", "..", "a/b", r"a\b", "a:b", "a*", "a?", "a\"", "a<", "a>", "a|", "a\0", "a\n", "a.", "a ", "CON", "con.txt",
        "NUL .txt", "COM1", "com9.log", "COM¹", "LPT0", "CONIN$", "x.ab12.sharefolder-part", "x.SHAREFOLDER-PART", &long];
    for name in names {
        assert_eq!(RelPath::parse(vec![name.to_string()]), Err(FileError::BadName), "{name:?}");
        assert!(serde_json::from_value::<RelPath>(serde_json::json!(["ok", name])).is_err(), "{name:?}");
    }
    assert!(RelPath::parse(vec!["a".into(); 64]).is_ok());
    assert!(RelPath::parse(vec!["a".into(); 65]).is_err());
    assert!(rel(&["a"; 64]).child("b").is_err());
}

#[test]
fn normal_names_are_kept() {
    for name in ["report v1.2.pdf", ".gitignore", "COM10", "console", "naïve 🎉.txt", " leading"] {
        assert!(RelPath::parse(vec![name.to_string()]).is_ok(), "{name:?}");
    }
    assert!(rel(&[]).is_root());
    assert!(rel(&[]).parent_and_name().is_err());
    let path = rel(&["a", "b"]);
    let (parent, name) = path.parent_and_name().unwrap();
    assert_eq!((parent, name), (rel(&["a"]), "b"));
}

#[test]
fn links_are_refused_at_every_depth() {
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.txt"), "x").unwrap();
    let share = tempfile::tempdir().unwrap();
    let inside = share.path().join("real");
    fs::create_dir(&inside).unwrap();
    fs::write(inside.join("a.txt"), "x").unwrap();
    junction(&share.path().join("out"), outside.path());
    junction(&share.path().join("in"), &inside);
    let root = ShareRoot::open(share.path()).unwrap();
    assert!(root.hold(&rel(&[])).is_ok());
    assert!(root.hold(&rel(&["real", "a.txt"])).is_ok());
    for path in [&["out"][..], &["in"], &["out", "secret.txt"], &["in", "a.txt"]] {
        assert_eq!(root.hold(&rel(path)).err(), Some(FileError::Link), "{path:?}");
    }
    assert_eq!(root.hold(&rel(&["none"])).err(), Some(FileError::NotFound));
}

#[test]
fn a_held_item_cannot_be_swapped() {
    let share = tempfile::tempdir().unwrap();
    fs::create_dir_all(share.path().join("a/b")).unwrap();
    fs::write(share.path().join("a/b/c.txt"), "x").unwrap();
    let root = ShareRoot::open(share.path()).unwrap();
    let held = root.hold(&rel(&["a", "b", "c.txt"])).unwrap();
    assert!(fs::rename(share.path().join("a"), share.path().join("z")).is_err());
    assert!(fs::rename(share.path().join("a/b/c.txt"), share.path().join("d")).is_err());
    drop(held);
    assert!(fs::rename(share.path().join("a"), share.path().join("z")).is_ok());
}

#[test]
fn a_file_is_no_share_root() {
    let share = tempfile::tempdir().unwrap();
    fs::write(share.path().join("a"), "x").unwrap();
    assert!(ShareRoot::open(&share.path().join("a")).is_err());
}

#[test]
fn the_shared_folder_cannot_be_renamed() {
    let outer = tempfile::tempdir().unwrap();
    let share = outer.path().join("share");
    fs::create_dir(&share).unwrap();
    let root = ShareRoot::open(&share).unwrap();
    assert!(fs::rename(&share, outer.path().join("other")).is_err());
    fs::write(share.join("a.txt"), "x").unwrap();
    assert!(root.hold(&rel(&["a.txt"])).is_ok());
}
