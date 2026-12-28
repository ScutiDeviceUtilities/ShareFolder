use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

use socket2::{Domain, SockAddr, Socket, Type};
use tokio_util::sync::CancellationToken;

use crate::discovery::beacon::Beacon;
use crate::discovery::hosts::HostList;
use crate::link::error::LinkError;
use crate::PORT;

const MULTICAST_GROUP: &str = "239.255.77.17";
const MULTICAST_TTL: u32 = 1;

fn invalid_input(e: impl std::error::Error + Send + Sync + 'static) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, e)
}

/// Send the beacon every second on each adapter until cancelled.
pub async fn announce(
    beacon: Beacon,
    adapters: Vec<Ipv4Addr>,
    stop: CancellationToken,
) -> Result<(), LinkError> {
    let payload = beacon.encode();
    let group: Ipv4Addr = MULTICAST_GROUP.parse().map_err(invalid_input)?;
    let target: std::net::SocketAddr = SocketAddrV4::new(group, PORT).into();

    let mut sockets: Vec<tokio::net::UdpSocket> = Vec::new();
    for adapter in &adapters {
        match Socket::new(Domain::IPV4, Type::DGRAM, None) {
            Ok(socket) => {
                let _ = socket.set_reuse_address(true);
                let _ = socket.set_nonblocking(true);
                let _ = socket.set_multicast_if_v4(adapter);
                let _ = socket.set_multicast_ttl_v4(MULTICAST_TTL);
                let _ = socket.set_multicast_loop_v4(false);
                match tokio::net::UdpSocket::from_std(socket.into()) {
                    Ok(udp) => sockets.push(udp),
                    Err(_) => {}
                }
            }
            Err(_) => {}
        }
    }

    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let _ = interval.tick().await;

    loop {
        tokio::select! {
            _ = stop.cancelled() => return Ok(()),
            _ = interval.tick() => {
                for socket in &sockets {
                    let _ = socket.send_to(&payload, &target).await;
                }
            }
        }
    }
}

/// Listen for beacons on every adapter and call `on_change` when the host list changes.
pub async fn listen(
    adapters: Vec<Ipv4Addr>,
    on_change: impl Fn(Vec<crate::discovery::hosts::SeenHost>) + Send + 'static,
    stop: CancellationToken,
) -> Result<(), LinkError> {
    let group: Ipv4Addr = MULTICAST_GROUP.parse().map_err(invalid_input)?;
    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT);

    let socket = Socket::new(Domain::IPV4, Type::DGRAM, None)?;
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&SockAddr::from(bind_addr))?;

    let mut joined = 0usize;
    for adapter in &adapters {
        if socket.join_multicast_v4(&group, adapter).is_ok() {
            joined += 1;
        }
    }
    if !adapters.is_empty() && joined == 0 {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            "could not join the multicast group on any adapter",
        )
        .into());
    }

    let udp_socket = tokio::net::UdpSocket::from_std(socket.into())?;

    let mut list = HostList::new();
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let _ = interval.tick().await;

    let mut buf = [0u8; 512];

    loop {
        tokio::select! {
            _ = stop.cancelled() => return Ok(()),
            _ = interval.tick() => {
                if list.expire(Instant::now()) {
                    on_change(list.hosts());
                }
            }
            result = udp_socket.recv_from(&mut buf) => {
                match result {
                    Ok((n, from)) => {
                        if let std::net::IpAddr::V4(from_ip) = from.ip() {
                            if list.seen(&buf[..n], from_ip, Instant::now()) {
                                on_change(list.hosts());
                            }
                        }
                    }
                    Err(_) => {}
                }
            }
        }
    }
}
