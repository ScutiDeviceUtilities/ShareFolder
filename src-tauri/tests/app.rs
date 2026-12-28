use std::{collections::HashMap, fs, net::{Ipv4Addr, SocketAddrV4, TcpListener}, sync::Arc, time::Duration};

use sharefolder::{
    app::{files::{Conflict, DownloadItem}, snapshot::{SessionView, TransferView}, state::{App, Event}},
    files::list::Kind,
    link::{identity::Identity, message::Access},
    storage::settings::{Settings, Store},
};
use tokio::{sync::mpsc, time::{sleep, timeout}};

struct Side { app: Arc<App>, events: mpsc::UnboundedReceiver<Event>, dir: tempfile::TempDir }

async fn side(name: &str) -> Side {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings { name: name.into(), avatar: 3, downloads: dir.path().join("Downloads") };
    let store = Store::open(&dir.path().join("settings.db"), settings).unwrap();
    let (send, events) = mpsc::unbounded_channel();
    let app = App::start(Arc::new(store), Identity::new().unwrap(), false, move |event| { let _ = send.send(event); }).await;
    Side { app, events, dir }
}

async fn until<T>(what: &str, read: impl Fn() -> Option<T>) -> T {
    timeout(Duration::from_secs(10), async {
        loop {
            if let Some(found) = read() { return found }
            sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap_or_else(|_| panic!("waited too long for: {what}"))
}

struct Pair { host: Side, guest: Side, at: String, id: String }

async fn hosting(host: &Side) -> String {
    fs::create_dir_all(host.dir.path().join("share")).unwrap();
    fs::write(host.dir.path().join("share/a.txt"), "a").unwrap();
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let at = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    host.app.host(&host.dir.path().join("share"), vec![at], false).await.unwrap();
    at.to_string()
}

async fn ask(host: &Side, guest: &Side, at: &str) -> String {
    guest.app.join_address(at).unwrap();
    let request = until("a request", || match host.app.session() {
        SessionView::Hosting { requests, .. } => requests.into_iter().next(),
        _ => None,
    }).await;
    let code = until("the code", || match guest.app.session() { SessionView::Waiting { code, .. } => code, _ => None }).await;
    assert_eq!((request.person.name.as_str(), &request.code), ("Guest", &code));
    request.person.id
}

async fn pair(access: Access) -> Pair {
    let (host, guest) = (side("Host").await, side("Guest").await);
    let at = hosting(&host).await;
    guest.app.start_looking().await;
    let id = ask(&host, &guest, &at).await;
    host.app.answer(&id, Some(access));
    let (person, folder) = until("joined", || match guest.app.session() {
        SessionView::Joined { host, folder, access: now } if now == access => Some((host, folder)),
        _ => None,
    }).await;
    assert_eq!((person.name.as_str(), person.avatar, folder.as_str()), ("Host", 3, "share"));
    until("the guest in the list", || matches!(host.app.session(), SessionView::Hosting { requests, guests, .. } if requests.is_empty() && guests.len() == 1).then_some(())).await;
    Pair { host, guest, at, id }
}

fn path(name: &str) -> Vec<String> { vec![name.into()] }

async fn ended(app: &App, name: &str) -> TransferView {
    until(name, || app.transfers().into_iter().rev().find(|row| row.name == name && !matches!(row.state, "Waiting" | "Running"))).await
}

fn reason(app: &App) -> Option<String> {
    match app.session() { SessionView::Looking { reason, .. } | SessionView::Idle { reason } => reason, _ => None }
}

#[tokio::test]
async fn two_apps_join_share_and_leave() {
    let Pair { host, mut guest, .. } = pair(Access::Full).await;
    assert!(host.app.busy() && guest.app.busy());
    assert_eq!(guest.app.list(vec![], None).await.unwrap().entries.len(), 1);

    guest.app.download(vec![DownloadItem { path: path("a.txt"), kind: Kind::File }], true).unwrap();
    assert_eq!(ended(&guest.app, "a.txt").await.state, "Done");
    let opened = timeout(Duration::from_secs(5), async {
        loop { if let Some(Event::Open(file)) = guest.events.recv().await { return file } }
    }).await.unwrap();
    assert_eq!(opened, guest.dir.path().join("Downloads/a.txt"));
    let row = ended(&host.app, "a.txt").await;
    assert!(row.guest.is_some() && row.id >= 1 << 31);

    fs::write(guest.dir.path().join("A.txt"), "new").unwrap();
    fs::write(guest.dir.path().join("b.txt"), "b").unwrap();
    let plan = guest.app.plan_upload(vec![guest.dir.path().join("A.txt"), guest.dir.path().join("b.txt")], vec![]).await.unwrap();
    assert_eq!((plan.names.len(), &plan.conflicts), (2, &vec!["A.txt".to_string()]));
    guest.app.upload(plan.id, &HashMap::from([("A.txt".into(), Conflict::Skip)])).unwrap();
    assert!(guest.app.upload(plan.id, &HashMap::new()).is_err());
    assert_eq!(ended(&guest.app, "b.txt").await.state, "Done");
    assert_eq!(fs::read(host.dir.path().join("share/a.txt")).unwrap(), b"a");

    guest.app.leave().await;
    assert_eq!(guest.app.session(), SessionView::Idle { reason: None });
    until("the guest to leave", || (!host.app.busy()).then_some(())).await;
    assert!(guest.app.list(vec![], None).await.is_err());
    assert!(!guest.app.transfers().is_empty());
}

#[tokio::test]
async fn the_host_changes_access_and_ends() {
    let Pair { host, guest, at, id } = pair(Access::ViewOnly).await;
    assert_eq!(guest.app.create_folder(path("New")).await.unwrap_err(), "The host allows viewing only.");
    host.app.set_access(&id, Access::Full);
    until("full access", || matches!(guest.app.session(), SessionView::Joined { access: Access::Full, .. }).then_some(())).await;
    guest.app.create_folder(path("New")).await.unwrap();
    assert!(guest.app.create_folder(vec!["..".into()]).await.is_err());
    host.app.disconnect(&id);
    until("the reason", || reason(&guest.app)).await;

    let id = ask(&host, &guest, &at).await;
    host.app.answer(&id, Some(Access::ViewOnly));
    until("joined again", || guest.app.busy().then_some(())).await;
    host.app.stop_hosting().await;
    assert_eq!(host.app.session(), SessionView::Idle { reason: None });
    let told = until("the reason", || reason(&guest.app)).await;
    assert_eq!(told, "The host stopped sharing.");
    assert!(std::net::TcpStream::connect(&at).is_err());
    hosting(&host).await;
}

#[tokio::test]
async fn a_request_can_be_cancelled_and_declined() {
    let (host, guest) = (side("Host").await, side("Guest").await);
    let at = hosting(&host).await;
    assert!(guest.app.join_address(&at).is_err());
    guest.app.start_looking().await;
    assert!(guest.app.join_address("nonsense").is_err());
    ask(&host, &guest, &at).await;
    guest.app.cancel_join();
    until("the request to go", || matches!(host.app.session(), SessionView::Hosting { requests, .. } if requests.is_empty()).then_some(())).await;
    assert_eq!(reason(&guest.app), None);
    let id = ask(&host, &guest, &at).await;
    host.app.answer(&id, None);
    assert!(until("the reason", || reason(&guest.app)).await.starts_with("The host declined"));
    guest.app.leave().await;
    assert_eq!(guest.app.session(), SessionView::Idle { reason: None });
}

#[tokio::test]
async fn an_interrupted_download_stays_and_goes_on_later() {
    let Pair { host, guest, at, .. } = pair(Access::ViewOnly).await;
    fs::File::create(host.dir.path().join("share/big")).unwrap().set_len(400 << 20).unwrap();
    guest.app.download(vec![DownloadItem { path: path("big"), kind: Kind::File }], false).unwrap();
    until("some progress", || guest.app.transfers().iter().any(|row| row.done > 0).then_some(())).await;
    guest.app.quit().await;
    let row = ended(&guest.app, "big").await;
    assert_eq!(row.state, "Interrupted");
    assert!(guest.app.resume_transfer(row.id).await.unwrap_err().contains("Join the host again"));

    // A new start of the app has only the database.
    let store = Store::open(&guest.dir.path().join("settings.db"), guest.app.store.settings()).unwrap();
    let app = App::start(Arc::new(store), Identity::new().unwrap(), false, |_| ()).await;
    let row = app.transfers().remove(0);
    assert_eq!((row.name.as_str(), row.state), ("big", "Interrupted"));
    let again = Side { app, events: mpsc::unbounded_channel().1, dir: guest.dir };
    again.app.start_looking().await;
    let id = ask(&host, &again, &at).await;
    host.app.answer(&id, Some(Access::ViewOnly));
    until("joined", || again.app.busy().then_some(())).await;
    let row = again.app.transfers().remove(0);
    again.app.resume_transfer(row.id).await.unwrap();
    until("the end", || again.app.transfers().iter().any(|row| row.state == "Done").then_some(())).await;
    assert_eq!(fs::metadata(again.dir.path().join("Downloads/big")).unwrap().len(), 400 << 20);
}
