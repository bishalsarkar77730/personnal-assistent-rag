use std::net::{IpAddr, Ipv4Addr};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR, WIN32_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses,
    IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, IpDadStatePreferred, SOCKADDR_IN, WSAEMSGSIZE};
use windows::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};
use windows::core::PWSTR;

pub const MESSAGE_TOO_LONG: i32 = WSAEMSGSIZE.0;

const INSIDE_THIS_PC: [&str; 4] = ["Hyper-V", "VirtualBox", "VMware", "Npcap"];

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

pub fn computer_name() -> String {
    let mut buffer = [0u16; 256];
    let mut length = 256;
    let read = unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, Some(PWSTR(buffer.as_mut_ptr())), &mut length) };
    let name = buffer.get(..length as usize).map(String::from_utf16_lossy).unwrap_or_default();
    if read.is_err() || name.trim().is_empty() { "Windows PC".into() } else { name }
}

pub fn is_private(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_private() || ip.is_link_local() || ip.is_loopback() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

struct Found {
    address: Ipv4Addr,
    routed: bool,
    metric: u32,
}

pub fn addresses() -> Vec<String> {
    let mut found = read_adapters().unwrap_or_default();
    found.retain(|f| is_private(f.address.into()) && !f.address.is_loopback());
    if found.iter().any(|f| !f.address.is_link_local()) {
        found.retain(|f| !f.address.is_link_local());
    }
    found.sort_by_key(|f| (!f.routed, f.metric, f.address));
    found.into_iter().map(|f| f.address.to_string()).collect()
}

fn read_adapters() -> Option<Vec<Found>> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER | GAA_FLAG_INCLUDE_GATEWAYS;
    let mut size = 16 * 1024u32;
    for _ in 0..4 {
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let result = WIN32_ERROR(unsafe { GetAdaptersAddresses(u32::from(AF_INET.0), flags, None, Some(first), &mut size) });
        if result == ERROR_BUFFER_OVERFLOW {
            continue;
        }
        return (result == NO_ERROR).then(|| unsafe { walk(first) });
    }
    None
}

unsafe fn walk(first: *const IP_ADAPTER_ADDRESSES_LH) -> Vec<Found> {
    let mut found = Vec::new();
    let mut next = first;
    while let Some(adapter) = unsafe { next.as_ref() } {
        next = adapter.Next;
        if adapter.OperStatus != IfOperStatusUp || adapter.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        let description = unsafe { adapter.Description.to_string() }.unwrap_or_default();
        let routed = !adapter.FirstGatewayAddress.is_null();
        if !routed && INSIDE_THIS_PC.iter().any(|name| description.contains(name)) {
            continue;
        }
        let mut unicast = adapter.FirstUnicastAddress;
        while let Some(entry) = unsafe { unicast.as_ref() } {
            unicast = entry.Next;
            let socket = entry.Address.lpSockaddr.cast::<SOCKADDR_IN>();
            if entry.DadState != IpDadStatePreferred || socket.is_null() || unsafe { (*socket).sin_family } != AF_INET {
                continue;
            }
            let address = Ipv4Addr::from(u32::from_be(unsafe { (*socket).sin_addr.S_un.S_addr }));
            found.push(Found { address, routed, metric: adapter.Ipv4Metric });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_nearby_addresses_are_private() {
        for near in [
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.1",
            "192.168.1.5",
            "169.254.3.4",
            "100.64.0.1",
            "100.127.1.1",
            "127.0.0.1",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:192.168.1.5",
        ] {
            assert!(is_private(near.parse().unwrap()), "{near}");
        }
        for far in ["8.8.8.8", "172.32.0.1", "172.15.0.1", "192.169.0.1", "100.128.0.1", "100.63.0.1", "2001:db8::1", "::ffff:8.8.8.8"] {
            assert!(!is_private(far.parse().unwrap()), "{far}");
        }
    }

    #[test]
    fn this_pc_has_a_name_and_only_private_addresses() {
        assert!(!computer_name().is_empty());
        assert!(addresses().iter().all(|a| is_private(a.parse().unwrap())));
    }
}
