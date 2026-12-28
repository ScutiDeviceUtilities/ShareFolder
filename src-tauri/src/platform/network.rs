use std::{collections::HashMap, net::Ipv4Addr};

use windows::{
    core::GUID,
    Win32::{
        Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, ERROR_SUCCESS},
        NetworkManagement::{
            IpHelper::{
                GetAdaptersAddresses, GetIfEntry2, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
                IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
            },
            Ndis::IfOperStatusUp,
        },
        Networking::{
            NetworkListManager::{INetworkListManager, NetworkListManager, NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED, NLM_NETWORK_CATEGORY_PRIVATE},
            WinSock::{AF_INET, SOCKADDR_IN},
        },
        System::Com::{CoCreateInstance, CLSCTX_ALL, COINIT_MULTITHREADED},
    },
};

use super::com::Com;

const HARDWARE_INTERFACE: u8 = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Public,
    Private,
    Domain,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Adapter {
    pub name: String,
    pub ip: Ipv4Addr,
    pub category: Category,
}

#[derive(Debug, thiserror::Error)]
#[error("Windows did not list the network connections.")]
pub struct NetworkError;

/// Physical adapters that are up and have an IPv4 address. Blocks.
pub fn adapters() -> Result<Vec<Adapter>, NetworkError> {
    let _com = Com::enter(COINIT_MULTITHREADED);
    let categories = categories().unwrap_or_default();
    let buffer = adapter_list()?;
    let mut found = Vec::new();
    let mut next = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: Windows filled `buffer` with a linked list that points into `buffer`.
    while let Some(adapter) = unsafe { next.as_ref() } {
        next = adapter.Next;
        if adapter.OperStatus != IfOperStatusUp {
            continue;
        }
        let Some(id) = physical_id(adapter) else { continue };
        let category = categories.get(&id.to_u128()).copied().unwrap_or(Category::Public);
        let name = unsafe { adapter.FriendlyName.to_string() }.unwrap_or_default();
        for ip in addresses(adapter) {
            found.push(Adapter { name: name.clone(), ip, category });
        }
    }
    Ok(found)
}

pub fn usable(adapters: &[Adapter]) -> Vec<Ipv4Addr> {
    adapters.iter().filter(|adapter| adapter.category != Category::Public).map(|adapter| adapter.ip).collect()
}

/// `u64` keeps the alignment that the structures need.
fn adapter_list() -> Result<Vec<u64>, NetworkError> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024u32;
    for _ in 0..4 {
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let result = unsafe { GetAdaptersAddresses(AF_INET.0.into(), flags, None, Some(buffer.as_mut_ptr().cast()), &mut size) };
        if result == ERROR_SUCCESS.0 || result == ERROR_NO_DATA.0 {
            return Ok(buffer);
        }
        if result != ERROR_BUFFER_OVERFLOW.0 {
            break;
        }
    }
    Err(NetworkError)
}

fn physical_id(adapter: &IP_ADAPTER_ADDRESSES_LH) -> Option<GUID> {
    let mut row = MIB_IF_ROW2 { InterfaceLuid: adapter.Luid, ..Default::default() };
    if unsafe { GetIfEntry2(&mut row) } != ERROR_SUCCESS {
        return None;
    }
    (row.InterfaceAndOperStatusFlags._bitfield & HARDWARE_INTERFACE != 0).then_some(row.InterfaceGuid)
}

fn addresses(adapter: &IP_ADAPTER_ADDRESSES_LH) -> Vec<Ipv4Addr> {
    let mut found = Vec::new();
    let mut next = adapter.FirstUnicastAddress.cast_const();
    // SAFETY: part of the same list as `adapter`; the family says which structure the address is.
    while let Some(entry) = unsafe { next.as_ref() } {
        next = entry.Next;
        let Some(address) = (unsafe { entry.Address.lpSockaddr.as_ref() }) else { continue };
        if address.sa_family != AF_INET {
            continue;
        }
        let address = unsafe { entry.Address.lpSockaddr.cast::<SOCKADDR_IN>().read_unaligned() };
        let ip = Ipv4Addr::from(unsafe { address.sin_addr.S_un.S_addr }.to_ne_bytes());
        if !ip.is_loopback() && !ip.is_unspecified() {
            found.push(ip);
        }
    }
    found
}

fn categories() -> windows::core::Result<HashMap<u128, Category>> {
    let mut found = HashMap::new();
    unsafe {
        let manager: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
        let connections = manager.GetNetworkConnections()?;
        loop {
            let mut one = [None];
            connections.Next(&mut one, None)?;
            let [Some(connection)] = one else { break };
            let (Ok(id), Ok(network)) = (connection.GetAdapterId(), connection.GetNetwork()) else { continue };
            let category = match network.GetCategory() {
                Ok(NLM_NETWORK_CATEGORY_PRIVATE) => Category::Private,
                Ok(NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED) => Category::Domain,
                _ => Category::Public,
            };
            // One adapter in two networks counts as the less trusted one.
            found.entry(id.to_u128()).and_modify(|known| if category == Category::Public { *known = category }).or_insert(category);
        }
    }
    Ok(found)
}
