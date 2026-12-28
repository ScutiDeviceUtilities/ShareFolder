mod common;

use std::time::Duration;

use common::{guest, host, joined, rel};

use sharefolder::{
    files::{error::FileError, names::RelPath},
    guest::{client::GuestEvent, join::{parse_address, JoinError}},
    host::server::HostEvent,
    link::{frame::{read_message, write_message}, identity::{server_name, Identity}, message::*},
};
use tokio::{net::TcpStream, time::sleep};
use tokio_util::sync::CancellationToken;

fn listing() -> Ask { Ask::List { path: RelPath::root(), after: None } }
fn refused(answer: Answer) -> bool { answer == Answer::Failed { error: FileError::NotAllowed } }

#[tokio::test]
async fn a_viewer_lists_and_changes_nothing_until_allowed() {
    let (mut host, guest, id) = joined(Access::ViewOnly).await;
    let Answer::Page(page) = guest.ask(listing()).await.unwrap() else { panic!() };
    assert_eq!(page.entries[0].name, "a.txt");
    for ask in [Ask::CreateFolder { path: rel("new") }, Ask::Rename { from: rel("a.txt"), to: rel("b.txt") }, Ask::Delete { path: rel("a.txt") }] {
        assert!(refused(guest.ask(ask).await.unwrap()));
    }
    let mut events = guest.events();
    host.session.set_access(id, Access::Full);
    assert!(matches!(events.recv().await.unwrap(), GuestEvent::Access(Access::Full)));
    assert_eq!(guest.ask(Ask::CreateFolder { path: rel("new") }).await.unwrap(), Answer::Done);
    assert!(host.dir.path().join("new").is_dir());
    host.session.set_access(id, Access::ViewOnly);
    assert!(refused(guest.ask(Ask::CreateFolder { path: rel("more") }).await.unwrap()));
    sleep(Duration::from_secs(1)).await; // Longer than `lost`: pings keep it alive.
    assert!(guest.ask(listing()).await.is_ok());
    guest.leave().await;
    host.left().await;
}

#[tokio::test]
async fn decline_expiry_cancel_and_leaving_the_queue() {
    let mut host = host().await;
    let (joining, _code) = guest(host.at, CancellationToken::new());
    let (id, _) = host.asked().await;
    let (second, _) = guest(host.at, CancellationToken::new());
    assert!(matches!(second.await.unwrap(), Err(JoinError::Refused(Refusal::Busy))));
    host.session.answer(id, None);
    assert!(matches!(joining.await.unwrap(), Err(JoinError::Refused(Refusal::Declined))));
    let (again, _) = guest(host.at, CancellationToken::new());
    assert!(matches!(again.await.unwrap(), Err(JoinError::Refused(Refusal::Wait { .. }))));

    let mut host = common::host().await;
    let cancel = CancellationToken::new();
    let (joining, _code) = guest(host.at, cancel.clone());
    let (id, _) = host.asked().await;
    cancel.cancel();
    assert!(matches!(joining.await.unwrap(), Err(JoinError::Cancelled)));
    assert!(matches!(host.next().await, HostEvent::Gone(gone) if gone == id));
    let (joining, _code) = guest(host.at, CancellationToken::new());
    host.asked().await;
    assert!(matches!(joining.await.unwrap(), Err(JoinError::Refused(Refusal::Expired))));
}

#[tokio::test]
async fn the_end_tells_the_guest_why() {
    let (host, guest, _) = joined(Access::Full).await;
    let mut events = guest.events();
    host.session.stop(Ending::FolderGone).await;
    assert!(matches!(events.recv().await.unwrap(), GuestEvent::Ended(Some(Ending::FolderGone))));
    assert!(guest.ask(listing()).await.is_err());

    let (mut host, guest, id) = joined(Access::Full).await;
    let mut events = guest.events();
    host.session.disconnect(id);
    assert!(matches!(events.recv().await.unwrap(), GuestEvent::Ended(Some(Ending::Disconnected))));
    host.left().await;
}

#[tokio::test]
async fn only_an_accepted_certificate_opens_a_transfer() {
    let (mut host, guest, id) = joined(Access::Full).await;
    let start = || TransferStart::Download { path: rel("a.txt"), from: 0, expect: None };
    let stranger = Identity::new().unwrap();
    let tcp = TcpStream::connect(host.at).await.unwrap();
    let mut stream = stranger.connector().connect(server_name(), tcp).await.unwrap();
    write_message(&mut stream, &Hello::Transfer { version: VERSION, start: start() }).await.unwrap();
    assert!(matches!(read_message(&mut stream).await.unwrap(), Ready::Refused { why: Refusal::NotAccepted }));

    let mut stream = guest.open_transfer(start()).await.unwrap();
    assert!(!matches!(read_message(&mut stream).await.unwrap(), Ready::Refused { .. }));
    host.session.disconnect(id);
    host.left().await;
    assert!(guest.open_transfer(start()).await.is_err());
}

#[tokio::test]
async fn another_version_is_told_so() {
    let host = host().await;
    let tcp = TcpStream::connect(host.at).await.unwrap();
    let mut stream = Identity::new().unwrap().connector().connect(server_name(), tcp).await.unwrap();
    write_message(&mut stream, &serde_json::json!({ "type": "Control", "version": 9, "new": true })).await.unwrap();
    assert!(matches!(read_message(&mut stream).await.unwrap(), HostHello::Refused { why: Refusal::Version { host: VERSION } }));
}

#[test]
fn addresses() {
    assert_eq!(parse_address(" 192.168.1.5 ").unwrap().to_string(), "192.168.1.5:26517");
    assert_eq!(parse_address("192.168.1.5:80").unwrap().port(), 80);
    for bad in ["", "laptop", "192.168.1", "192.168.1.5:0", "192.168.1.5:99999", "::1", "http://192.168.1.5"] { assert!(parse_address(bad).is_none(), "{bad}"); }
}
