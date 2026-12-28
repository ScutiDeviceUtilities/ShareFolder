use std::{net::Ipv4Addr, time::{Duration, Instant}};

use sharefolder::discovery::{beacon::{new_id, Beacon}, hosts::HostList};

fn packet(id: &str, name: &str) -> Vec<u8> {
    Beacon { v: 1, id: id.into(), name: name.into(), avatar: 2, port: 26517 }.encode()
}
const A: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 2);
const B: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 3);

#[test]
fn hosts_come_change_and_go() {
    let (mut list, now, id) = (HostList::new(), Instant::now(), new_id().unwrap());
    assert!(list.seen(&packet(&id, "Ana"), A, now));
    assert!(!list.seen(&packet(&id, "Ana"), A, now + Duration::from_secs(1)));
    assert!(list.seen(&packet(&id, "Bea"), A, now + Duration::from_secs(2)));
    assert_eq!(list.hosts()[0].name, "Bea");
    assert!(!list.expire(now + Duration::from_secs(5)));
    assert!(list.expire(now + Duration::from_secs(7)));
    assert!(list.hosts().is_empty());
}

#[test]
fn a_copied_id_does_not_replace_a_host() {
    let (mut list, now, id) = (HostList::new(), Instant::now(), new_id().unwrap());
    list.seen(&packet(&id, "Ana"), A, now);
    list.seen(&packet(&id, "Ana"), B, now);
    assert_eq!(list.hosts().len(), 2);
    assert_eq!(*list.hosts()[0].address.ip(), A);
}

#[test]
fn bad_packets_are_ignored() {
    let (mut list, now, id) = (HostList::new(), Instant::now(), new_id().unwrap());
    let good = String::from_utf8(packet(&id, "Ana")).unwrap();
    let bad = [vec![b' '; 513], b"\xff\xfe".to_vec(), b"{}".to_vec(), good.replace("\"v\":1", "\"v\":2").into_bytes(), packet("xyz", "Ana"),
        packet(&id.to_uppercase().replace(|c: char| c.is_ascii_digit(), "A"), "Ana"), good.replace("26517", "0").into_bytes(), format!("{good}{}", " ".repeat(512)).into_bytes()];
    for data in bad { assert!(!list.seen(&data, A, now), "{:?}", String::from_utf8_lossy(&data)); }
    assert!(list.hosts().is_empty());
}

#[test]
fn at_most_fifty_hosts() {
    let (mut list, now) = (HostList::new(), Instant::now());
    for _ in 0..60 { list.seen(&packet(&new_id().unwrap(), "Ana"), A, now); }
    assert_eq!(list.hosts().len(), 50);
}
