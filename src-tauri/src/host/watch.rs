use std::{
    net::SocketAddrV4,
    sync::Arc,
    time::{Duration, SystemTime},
};

use tokio::{
    task::spawn_blocking,
    time::{interval_at, sleep, Instant, Interval, MissedTickBehavior},
};

use crate::{
    files::guard::ShareRoot,
    link::message::Ending,
    platform::network::{adapters, Category},
};

const CHECK: Duration = Duration::from_secs(5);
const JUMP: Duration = Duration::from_secs(15);

pub(super) async fn network_ok(addresses: &[SocketAddrV4]) -> bool {
    let addresses = addresses.to_vec();
    let check = spawn_blocking(move || {
        let Ok(found) = adapters() else { return false };
        addresses.iter().all(|address| {
            let mut matching = found.iter().filter(|adapter| adapter.ip == *address.ip()).peekable();
            matching.peek().is_some() && matching.all(|adapter| {
                matches!(adapter.category, Category::Private | Category::Domain)
            })
        })
    });
    matches!(check.await, Ok(true))
}

pub(super) async fn monitor(root: Arc<ShareRoot>, addresses: &[SocketAddrV4], watch_network: bool) -> Ending {
    tokio::select! {
        _ = clock_jump() => Ending::Stopped,
        _ = folder_gone(root) => Ending::FolderGone,
        _ = network_changed(addresses), if watch_network => Ending::NetworkPublic,
    }
}

async fn clock_jump() {
    let mut last = SystemTime::now();
    loop {
        sleep(Duration::from_secs(1)).await;
        let now = SystemTime::now();
        let elapsed = match now.duration_since(last) {
            Ok(forward) => forward,
            Err(backward) => backward.duration(),
        };
        if elapsed > JUMP {
            return;
        }
        last = now;
    }
}

fn checks() -> Interval {
    let mut checks = interval_at(Instant::now() + CHECK, CHECK);
    checks.set_missed_tick_behavior(MissedTickBehavior::Skip);
    checks
}

async fn folder_gone(root: Arc<ShareRoot>) {
    let mut checks = checks();
    loop {
        checks.tick().await;
        let folder = root.clone();
        if !matches!(spawn_blocking(move || folder.is_there()).await, Ok(true)) {
            return;
        }
    }
}

async fn network_changed(addresses: &[SocketAddrV4]) {
    let mut checks = checks();
    loop {
        checks.tick().await;
        if !network_ok(addresses).await {
            return;
        }
    }
}
