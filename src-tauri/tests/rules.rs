use std::{fs, net::{IpAddr, Ipv4Addr}, path::{Path, PathBuf}, time::{Duration, Instant}};

use sharefolder::{
    files::names::RelPath,
    host::{access::allowed, guests::GuestBook, requests::RequestBook},
    link::{message::{Access, Ask, Refusal, Stamp}, person::Person},
    platform::folders::{warning, Special},
    storage::settings::{Interrupted, Settings, Store},
};
use tokio_util::sync::CancellationToken;

fn ip(last: u8) -> IpAddr { IpAddr::V4(Ipv4Addr::new(10, 0, 0, last)) }

#[test]
fn requests_are_limited_and_a_decline_makes_the_address_wait() {
    let (mut book, now) = (RequestBook::new(), Instant::now());
    let first = book.open(ip(1), now).unwrap();
    assert_eq!(book.open(ip(1), now), Err(Refusal::Busy));
    for last in 2..=8 { book.open(ip(last), now).unwrap(); }
    assert_eq!(book.open(ip(9), now), Err(Refusal::Busy));
    book.close(first, true, now);
    assert_eq!(book.open(ip(1), now + Duration::from_secs(10)), Err(Refusal::Wait { seconds: 20 }));
    let again = book.open(ip(1), now + Duration::from_secs(30)).unwrap();
    book.close(again, false, now + Duration::from_secs(31));
    assert!(book.open(ip(1), now + Duration::from_secs(31)).is_ok());
}

#[test]
fn view_only_can_only_list() {
    let path = RelPath::parse(vec!["a".into()]).unwrap();
    let asks = [
        (Ask::List { path: path.clone(), after: None }, true),
        (Ask::CreateFolder { path: path.clone() }, false),
        (Ask::Rename { from: path.clone(), to: path.clone() }, false),
        (Ask::Delete { path }, false),
    ];
    for (ask, viewer) in asks {
        assert_eq!(allowed(Access::ViewOnly, &ask), viewer, "{ask:?}");
        assert!(allowed(Access::Full, &ask));
    }
}

#[test]
fn a_disconnected_guest_is_not_found_any_more() {
    let book = GuestBook::new();
    let person = Person { name: "Kim".into(), avatar: 1 };
    let stop = CancellationToken::new();
    assert!(book.add([1; 32], 7, person.clone(), Ipv4Addr::LOCALHOST, Access::ViewOnly, stop.clone()));
    assert!(!book.add([1; 32], 8, person, Ipv4Addr::LOCALHOST, Access::Full, CancellationToken::new()));
    let ticket = book.find(&[1; 32]).unwrap();
    assert!(book.set_access(7, Access::Full));
    assert_eq!(*ticket.access.borrow(), Access::Full);
    assert!(book.find(&[2; 32]).is_none());
    assert!(book.disconnect(7) && stop.is_cancelled());
    assert!(book.find(&[1; 32]).is_none() && book.list().is_empty());
}

#[test]
fn wide_folders_get_a_warning() {
    let special = Special { windows: r"C:\Windows".into(), programs: vec![r"C:\Program Files".into()], profile: r"C:\Users\Me".into() };
    let cases = [
        (r"D:\", true), (r"\\?\D:\", true), (r"C:\Windows", true), (r"c:\windows\System32", true), (r"C:\Program Files\App", true),
        (r"C:\Users", true), (r"C:\Users\ME", true), (r"C:\Users\Me\Music", false), (r"C:\Users\Melanie", false), (r"D:\Projects", false),
    ];
    for (folder, warned) in cases {
        assert_eq!(warning(Path::new(folder), &special).is_some(), warned, "{folder}");
    }
}

#[test]
fn settings_survive_a_restart_and_a_damaged_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.db");
    let defaults = Settings { name: "Laptop".into(), avatar: 0, downloads: PathBuf::from(r"C:\Down") };
    let part = PathBuf::from(r"D:\x\a.part");
    {
        let store = Store::open(&file, defaults.clone()).unwrap();
        assert_eq!(store.settings(), defaults);
        store.save_person("Kim", 3).unwrap();
        store.save_downloads(Path::new(r"D:\x")).unwrap();
        assert!(store.save_downloads(Path::new("relative")).is_err());
        store.keep_interrupted(&Interrupted {
            path: RelPath::parse(vec!["a".into()]).unwrap(), part: part.clone(), target: r"D:\x\a".into(), stamp: Stamp { size: 5, modified: 9 },
        }).unwrap();
    }
    let store = Store::open(&file, defaults.clone()).unwrap();
    assert_eq!(store.settings(), Settings { name: "Kim".into(), avatar: 3, downloads: r"D:\x".into() });
    assert_eq!(store.interrupted()[0].stamp, Stamp { size: 5, modified: 9 });
    store.forget_interrupted(&part).unwrap();
    assert!(store.clear_interrupted().is_empty());
    drop(store);
    fs::write(&file, "not a database, but long enough to be read as one".repeat(100)).unwrap();
    assert_eq!(Store::open(&file, defaults.clone()).unwrap().settings(), defaults);
    assert!(dir.path().join("settings.broken.db").exists());
}
