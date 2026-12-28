mod common;

use std::{fs::{self, File, OpenOptions}, os::windows::fs::OpenOptionsExt, path::{Path, PathBuf}, sync::Arc, time::Duration};

use common::{join_again, joined, rel, Host};
use ring::digest::{digest, SHA256};
use sharefolder::{
    files::{error::FileError, list::{stamp, Kind}, names::{RelPath, PART}},
    guest::client::{GuestSession, TransferStream},
    host::server::HostEvent,
    link::{frame::{read_message, write_chunk, write_message}, message::*},
    storage::settings::{Interrupted, Settings, Store},
    transfer::{info::{TransferInfo, TransferState}, queue::{Queue, UploadItem}},
};
use tokio::{sync::mpsc, time::timeout};

struct Side { queue: Queue, lists: mpsc::UnboundedReceiver<Vec<TransferInfo>>, store: Arc<Store>, dir: tempfile::TempDir }

fn queue(session: &GuestSession, store: Arc<Store>) -> (Queue, mpsc::UnboundedReceiver<Vec<TransferInfo>>) {
    let (send, lists) = mpsc::unbounded_channel();
    (Queue::start(Some(session.clone()), store, move |list| { let _ = send.send(list); }), lists)
}

fn side(session: &GuestSession) -> Side {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings { name: "Guest".into(), avatar: 1, downloads: dir.path().join("Downloads") };
    let store = Arc::new(Store::open(&dir.path().join("settings.db"), settings).unwrap());
    let (queue, lists) = queue(session, store.clone());
    Side { queue, lists, store, dir }
}

impl Side {
    async fn until(&mut self, id: u32, ok: impl Fn(&TransferInfo) -> bool) -> TransferInfo {
        timeout(Duration::from_secs(20), async {
            loop {
                let list = self.lists.recv().await.unwrap();
                if let Some(info) = list.into_iter().find(|info| info.id == id && ok(info)) { return info }
            }
        }).await.unwrap()
    }
    async fn end(&mut self, id: u32) -> TransferInfo { self.until(id, |info| !matches!(info.state, TransferState::Waiting | TransferState::Running)).await }
    async fn get(&mut self, name: &str) -> TransferInfo { let id = self.queue.download(vec![(rel(name), Kind::File)])[0]; self.end(id).await }
    async fn put(&mut self, source: &Path, name: &str, exists: IfExists) -> TransferInfo {
        let item = UploadItem { source: source.into(), name: name.into(), exists };
        let id = self.queue.upload(vec![item], RelPath::root())[0];
        self.end(id).await
    }
    fn downloads(&self) -> PathBuf { self.dir.path().join("Downloads") }
}

fn failed(error: FileError) -> TransferState { TransferState::Failed { error } }
fn parts(folder: &Path) -> usize { fs::read_dir(folder).unwrap().filter(|item| item.as_ref().unwrap().file_name().to_string_lossy().ends_with(PART)).count() }

#[tokio::test]
async fn files_arrive_complete_and_replace_nothing() {
    let (host, guest, _) = joined(Access::Full).await;
    let mut side = side(&guest);
    let big: Vec<u8> = (0..900_001u32).map(|i| (i * 7 % 251) as u8).collect();
    fs::write(host.dir.path().join("big.bin"), &big).unwrap();
    fs::write(host.dir.path().join("empty"), "").unwrap();
    fs::create_dir(side.downloads()).unwrap();
    fs::write(side.downloads().join("big.bin"), "mine").unwrap();

    let info = side.get("big.bin").await;
    assert_eq!((info.state, info.done, info.total), (TransferState::Done, 900_001, 900_001));
    let file = side.queue.finished_file(info.id).unwrap();
    assert_eq!(file.file_name().unwrap(), "big (2).bin");
    assert_eq!(fs::read(&file).unwrap(), big);
    assert_eq!(fs::read(side.downloads().join("big.bin")).unwrap(), b"mine");
    assert!(fs::read_to_string(format!("{}:Zone.Identifier", file.display())).unwrap().contains("ZoneId=3"));
    assert_eq!(side.get("empty").await.state, TransferState::Done);
    assert_eq!(fs::read(side.downloads().join("empty")).unwrap(), b"");
    assert_eq!(side.get("gone").await.state, failed(FileError::NotFound));

    assert_eq!(side.put(&file, "a.txt", IfExists::Refuse).await.state, failed(FileError::Exists));
    assert_eq!(fs::read(host.dir.path().join("a.txt")).unwrap(), b"a");
    assert_eq!(side.put(&file, "a.txt", IfExists::KeepBoth).await.state, TransferState::Done);
    assert_eq!(fs::read(host.dir.path().join("a (2).txt")).unwrap(), big);
    assert_eq!(side.put(&file, "new.bin", IfExists::Refuse).await.state, TransferState::Done);
    assert_eq!((parts(host.dir.path()), parts(&side.downloads())), (0, 0));
    assert!(side.store.interrupted().is_empty());
}

#[tokio::test]
async fn replace_puts_the_old_file_in_the_bin_and_never_touches_a_folder() {
    let (host, guest, _) = joined(Access::Full).await;
    let mut side = side(&guest);
    let source = side.dir.path().join("source");
    fs::write(&source, "new").unwrap();
    fs::create_dir(host.dir.path().join("folder")).unwrap();
    assert_eq!(side.put(&source, "a.txt", IfExists::Replace).await.state, TransferState::Done);
    assert_eq!(fs::read(host.dir.path().join("a.txt")).unwrap(), b"new");
    assert_eq!(side.put(&source, "folder", IfExists::Replace).await.state, failed(FileError::Exists));
    let locked = OpenOptions::new().read(true).share_mode(3).open(host.dir.path().join("a.txt")).unwrap();
    fs::write(&source, "newer").unwrap();
    assert!(matches!(side.put(&source, "a.txt", IfExists::Replace).await.state, TransferState::Failed { .. }));
    drop(locked);
    assert_eq!(fs::read(host.dir.path().join("a.txt")).unwrap(), b"new");
    assert_eq!(parts(host.dir.path()), 0);
}

#[tokio::test]
async fn folders_go_both_ways_and_list_what_failed() {
    let (host, guest, _) = joined(Access::Full).await;
    let mut side = side(&guest);
    let top = host.dir.path().join("Photos");
    fs::create_dir_all(top.join("May/Empty")).unwrap();
    fs::write(top.join("one"), "1").unwrap();
    fs::write(top.join("May/two"), "22").unwrap();
    fs::write(top.join("May/locked"), "x").unwrap();
    let locked = OpenOptions::new().read(true).share_mode(0).open(top.join("May/locked")).unwrap();
    let id = side.queue.download(vec![(rel("Photos"), Kind::Folder)])[0];
    let info = side.end(id).await;
    drop(locked);
    assert_eq!(info.state, TransferState::Done);
    assert_eq!(info.failures.iter().map(|failure| failure.path.as_str()).collect::<Vec<_>>(), ["May/locked"]);
    let got = side.downloads().join("Photos");
    assert_eq!(fs::read(got.join("May/two")).unwrap(), b"22");
    assert!(got.join("May/Empty").is_dir());

    assert_eq!(side.put(&got, "Photos", IfExists::Refuse).await.state, failed(FileError::Exists));
    assert_eq!(side.put(&got, "Photos", IfExists::KeepBoth).await.state, TransferState::Done);
    assert_eq!(fs::read(host.dir.path().join("Photos (2)/May/two")).unwrap(), b"22");
    fs::write(got.join("one"), "changed").unwrap();
    let info = side.put(&got, "Photos", IfExists::Replace).await;
    assert_eq!((info.state, info.failures.len()), (TransferState::Done, 0));
    assert_eq!(fs::read(top.join("one")).unwrap(), b"changed");
    assert!(top.join("May/locked").exists());
}

fn left_over(host: &Host, side: &Side, begin: &str, whole: &str) -> Interrupted {
    fs::write(host.dir.path().join("film"), whole).unwrap();
    fs::create_dir_all(side.downloads()).unwrap();
    let part = side.downloads().join(format!("film.00000001{PART}"));
    fs::write(&part, begin).unwrap();
    let stamp = stamp(&fs::metadata(host.dir.path().join("film")).unwrap()).unwrap();
    Interrupted { path: rel("film"), part, target: side.downloads().join("film"), stamp }
}

#[tokio::test]
async fn resume_goes_on_only_when_the_file_is_the_same() {
    let (host, guest, _) = joined(Access::ViewOnly).await;
    let mut side = side(&guest);
    // (start on the disk, same stamp, result)
    for (begin, same, state) in [("abc", true, TransferState::Done), ("xyz", true, failed(FileError::Damaged)), ("xyz", false, TransferState::Done), ("too long for it", true, TransferState::Done)] {
        let mut record = left_over(&host, &side, begin, "abcdef");
        if !same { record.stamp.modified -= 5000; }
        side.store.keep_interrupted(&record).unwrap();
        side.queue.restore();
        side.queue.restore();
        let rows: Vec<_> = side.queue.list().into_iter().filter(|info| info.state == TransferState::Interrupted).collect();
        assert_eq!(rows.len(), 1);
        side.queue.resume(rows[0].id);
        assert_eq!(side.end_now(rows[0].id).await.state, state, "{begin} {same}");
        if state == TransferState::Done {
            let file = side.queue.finished_file(rows[0].id).unwrap();
            assert_eq!(fs::read(&file).unwrap(), b"abcdef");
            fs::remove_file(file).unwrap();
        }
        assert_eq!((parts(&side.downloads()), side.store.interrupted().len()), (0, 0));
    }

    let mut record = left_over(&host, &side, "abc", "abcdef");
    record.path = rel("not here");
    side.store.keep_interrupted(&record).unwrap();
    side.queue.restore();
    let id = side.queue.list().last().unwrap().id;
    side.queue.resume(id);
    assert_eq!(side.end_now(id).await.state, failed(FileError::NotFound));
    assert_eq!((parts(&side.downloads()), side.store.interrupted().len()), (1, 1));
    side.queue.clear_interrupted();
    assert_eq!((parts(&side.downloads()), side.store.interrupted().len()), (0, 0));
}

impl Side {
    /// Skips the lists from before the last call.
    async fn end_now(&mut self, id: u32) -> TransferInfo {
        self.until(id, |info| info.state == TransferState::Running).await;
        self.end(id).await
    }
}

#[tokio::test]
async fn a_lost_connection_is_continued_in_the_next_session() {
    let (mut host, guest, id) = joined(Access::Full).await;
    let mut side = side(&guest);
    let size = 700 * 1024 * 1024;
    File::create(host.dir.path().join("film")).unwrap().set_len(size).unwrap();
    let source = side.dir.path().join("source");
    fs::write(&source, "x").unwrap();
    let ids = side.queue.download(vec![(rel("film"), Kind::File), (rel("a.txt"), Kind::File)]);
    let up = side.queue.upload(vec![UploadItem { source, name: "up".into(), exists: IfExists::Refuse }], RelPath::root())[0];
    side.until(ids[0], |info| info.state == TransferState::Running && info.done > 0).await;
    assert!(side.queue.active());
    host.session.disconnect(id);
    host.left().await;
    let last = side.until(up, |info| info.state == failed(FileError::Lost)).await;
    assert_eq!(last.id, up);
    let list = side.queue.list();
    assert!(list[..2].iter().all(|info| info.state == TransferState::Interrupted), "{list:?}");
    assert!(list[0].done > 0 && list[0].done < size);
    assert!(!side.queue.active());

    let (guest, _) = join_again(&mut host, Access::ViewOnly).await;
    let (next, lists) = queue(&guest, side.store.clone());
    (side.queue, side.lists) = (next, lists);
    side.queue.restore();
    let rows = side.queue.list();
    assert_eq!(rows.len(), 2);
    for row in &rows { side.queue.resume(row.id); }
    for row in &rows { side.until(row.id, |info| info.state == TransferState::Done).await; }
    assert_eq!(fs::metadata(side.downloads().join("film")).unwrap().len(), size);
    assert_eq!(fs::read(side.downloads().join("a.txt")).unwrap(), b"a");
    assert_eq!(parts(&side.downloads()), 0);
}

#[tokio::test]
async fn cancel_leaves_nothing() {
    let (host, guest, _) = joined(Access::Full).await;
    let mut side = side(&guest);
    let film = host.dir.path().join("film");
    File::create(&film).unwrap().set_len(700 * 1024 * 1024).unwrap();
    let ids = side.queue.download(vec![(rel("film"), Kind::File), (rel("a.txt"), Kind::File)]);
    side.until(ids[0], |info| info.done > 0).await;
    side.queue.cancel(ids[1]);
    side.queue.cancel(ids[0]);
    side.until(ids[0], |info| info.state == TransferState::Cancelled).await;
    assert_eq!(side.queue.list()[1].state, TransferState::Cancelled);
    assert_eq!((parts(&side.downloads()), side.store.interrupted().len()), (0, 0));
    let up = side.queue.upload(vec![UploadItem { source: film, name: "copy".into(), exists: IfExists::Refuse }], RelPath::root())[0];
    side.until(up, |info| info.done > 0).await;
    side.queue.cancel(up);
    side.until(up, |info| info.state == TransferState::Cancelled).await;
    side.queue.retry(ids[1]);
    side.until(ids[1], |info| info.state == TransferState::Done).await;
    assert_eq!(parts(host.dir.path()), 0);
    assert!(!host.dir.path().join("copy").exists());
}

async fn begin(guest: &GuestSession, size: u64) -> TransferStream {
    let start = TransferStart::Upload { path: rel("up"), size, exists: IfExists::Refuse };
    let mut stream = guest.open_transfer(start).await.unwrap();
    assert!(matches!(read_message(&mut stream).await.unwrap(), Ready::Go { .. }));
    stream
}

async fn answer(stream: &mut TransferStream) -> Option<FileError> {
    match read_message(stream).await.unwrap() { Stored::Failed { error } => Some(error), Stored::Done { .. } => None }
}

async fn finish(stream: &mut TransferStream, sent: &[u8]) {
    write_chunk(stream, &[]).await.unwrap();
    let sha256 = digest(&SHA256, sent).as_ref().try_into().unwrap();
    write_message(stream, &End::Complete { sha256 }).await.unwrap();
}

#[tokio::test]
async fn the_host_trusts_nothing_a_guest_sends() {
    let (mut host, guest, id) = joined(Access::Full).await;
    let up = host.dir.path().join("up");

    let mut stream = begin(&guest, 4).await;
    write_chunk(&mut stream, b"good").await.unwrap();
    finish(&mut stream, b"bad!").await;
    assert_eq!(answer(&mut stream).await, Some(FileError::Damaged));
    drop(stream);
    settle(&mut host).await;

    let mut stream = begin(&guest, 4).await;
    write_chunk(&mut stream, b"too much").await.unwrap();
    write_message(&mut stream, &0).await.unwrap();
    assert_eq!(answer(&mut stream).await, Some(FileError::Damaged));
    drop(stream);
    settle(&mut host).await;

    let mut stream = begin(&guest, 8).await;
    write_chunk(&mut stream, b"good").await.unwrap();
    finish(&mut stream, b"good").await;
    assert_eq!(answer(&mut stream).await, Some(FileError::Damaged));
    drop(stream);
    settle(&mut host).await;

    let mut stream = begin(&guest, 8).await;
    write_chunk(&mut stream, b"good").await.unwrap();
    assert_eq!(parts(host.dir.path()), 1);
    host.session.set_access(id, Access::ViewOnly);
    write_chunk(&mut stream, b"more").await.unwrap();
    finish(&mut stream, b"goodmore").await;
    assert_eq!(answer(&mut stream).await, Some(FileError::NotAllowed));
    drop(stream);
    settle(&mut host).await;
    assert_eq!(parts(host.dir.path()), 0);
    assert!(!up.exists());

    let start = TransferStart::Upload { path: rel("up"), size: 1, exists: IfExists::KeepBoth };
    let mut stream = guest.open_transfer(start).await.unwrap();
    assert!(matches!(read_message(&mut stream).await.unwrap(), Ready::Failed { error: FileError::NotAllowed }));
}

/// The host has reported the end and freed the one transfer place of this guest.
async fn settle(host: &mut Host) {
    while !matches!(host.next().await, HostEvent::Transfer(info) if info.state != TransferState::Running) {}
    tokio::time::sleep(Duration::from_millis(150)).await;
}
