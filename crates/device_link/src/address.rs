// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Which addresses a session listens on and connects to.
//!
//! The program listens on, and connects to, private local-network addresses only
//! ([`AddressPolicy::PrivateLan`], [`is_private_lan`]): an exchange never leaves
//! the local network, and an address read from a QR code that points elsewhere is
//! refused before anything is sent to it. The one other policy is loopback only
//! ([`AddressPolicy::Loopback`]), for tests that run host and guest on one
//! computer; it exists only in test builds (`#[cfg(test)]`, or the `test-support`
//! feature that only test builds turn on), so the program cannot reach it.
//!
//! Of the private addresses, the host listens on those of its real network
//! interfaces when it has one, not on a container's virtual switch or a virtual
//! machine's host-only network ([`InterfaceKind`]), and names its likeliest address first.

use crate::LinkError;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Which addresses a session may listen on and connect to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressPolicy {
    /// Private local-network addresses only ([`is_private_lan`]). What the program
    /// uses.
    PrivateLan,
    /// Loopback only (`127.0.0.1`, `::1`): host and guest on one computer, for
    /// tests. Exists only in test builds (`test-support`).
    #[cfg(any(test, feature = "test-support"))]
    Loopback,
}

impl AddressPolicy {
    /// Whether `ip` may be listened on or connected to under this policy.
    pub fn allows(self, ip: IpAddr) -> bool {
        match self {
            AddressPolicy::PrivateLan => is_private_lan(ip),
            #[cfg(any(test, feature = "test-support"))]
            AddressPolicy::Loopback => ip.is_loopback(),
        }
    }

    /// The addresses of this computer a session listens on, the likeliest first,
    /// each once (see [`rank`]). Under [`AddressPolicy::PrivateLan`]: those of the
    /// interfaces that are up, are not loopback, are not point-to-point links (a VPN's
    /// tunnel), and whose address is private ([`is_private_lan`]); of those, only the
    /// real network interfaces when there is one ([`InterfaceKind`]), the virtual ones
    /// (a container's virtual switch, a virtual machine's host-only network) only when there is
    /// nothing else. [`LinkError::NoPrivateAddress`] when there is none.
    pub fn listen_addresses(self) -> Result<Vec<IpAddr>, LinkError> {
        let found: Vec<(IpAddr, InterfaceKind)> = match self {
            #[cfg(any(test, feature = "test-support"))]
            AddressPolicy::Loopback => vec![(IpAddr::V4(Ipv4Addr::LOCALHOST), InterfaceKind::Real)],
            AddressPolicy::PrivateLan => if_addrs::get_if_addrs()
                .map_err(|e| LinkError::io("listing this computer's network interfaces", e))?
                .into_iter()
                .filter(|i| i.is_oper_up() && !i.is_p2p() && !i.is_loopback())
                .filter(|i| is_private_lan(i.ip()))
                .map(|i| (i.ip(), InterfaceKind::of(&i.name)))
                .collect(),
        };
        let chosen = choose(found);
        if chosen.is_empty() {
            return Err(LinkError::NoPrivateAddress);
        }
        Ok(chosen)
    }
}

/// What an interface is, as far as this computer says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum InterfaceKind {
    /// A network card, wired or wireless.
    Real,
    /// Nothing tells: taken as real, after the real ones.
    Unknown,
    /// A virtual switch, a container's or a virtual machine's network, a tunnel.
    Virtual,
}

impl InterfaceKind {
    /// The kind of the interface named `name`.
    ///
    /// On Linux the system says: an interface backed by a device (a card, a USB
    /// adapter) has `/sys/class/net/<name>/device`; a virtual switch, a `veth`, a `tun` has
    /// none. Elsewhere the system's interface list does not say, and the name is all
    /// there is: names that virtual switches, containers, virtual machines and tunnels are
    /// given by their usual software are taken as virtual, every other as
    /// [`InterfaceKind::Unknown`]. That is a guess, and a virtual interface under
    /// another name is taken as a real one: the cost is a useless address in the QR
    /// code, tried after the real ones, never a missing one.
    pub fn of(name: &str) -> Self {
        if looks_virtual(name) {
            return InterfaceKind::Virtual;
        }
        #[cfg(target_os = "linux")]
        {
            let class = std::path::Path::new("/sys/class/net").join(name);
            if class.exists() {
                return if class.join("device").exists() {
                    InterfaceKind::Real
                } else {
                    InterfaceKind::Virtual
                };
            }
        }
        InterfaceKind::Unknown
    }
}

/// Whether `name` is one virtual interfaces are given by their usual software.
pub fn looks_virtual(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const PREFIXES: &[&str] = &[
        "docker",
        "br-",
        "virbr",
        "veth",
        "vboxnet",
        "vmnet",
        "lxcbr",
        "lxdbr",
        "cni",
        "flannel",
        "cali",
        "podman",
        "tun",
        "tap",
        "wg",
        "utun",
        "zt",
        "tailscale",
        "kube",
        "vnet",
        "bridge",
        "awdl",
        "llw",
    ];
    const CONTAINS: &[&str] = &["virtualbox", "vmware", "hyper-v", "vethernet", "host-only"];
    PREFIXES.iter().any(|p| lower.starts_with(p)) || CONTAINS.iter().any(|c| lower.contains(c))
}

/// The addresses to listen on, the likeliest first: real interfaces' when there is
/// one, else unknown ones', else virtual ones' (see
/// [`AddressPolicy::listen_addresses`]), each once, in [`rank`] order.
pub fn choose(found: Vec<(IpAddr, InterfaceKind)>) -> Vec<IpAddr> {
    let best = found
        .iter()
        .map(|(_, k)| *k)
        .filter(|k| *k != InterfaceKind::Virtual)
        .min();
    let mut kept: Vec<(IpAddr, InterfaceKind)> = found
        .into_iter()
        .filter(|(_, k)| match best {
            Some(_) => *k != InterfaceKind::Virtual,
            None => true,
        })
        .collect();
    kept.sort_by_key(|(ip, kind)| (*kind, rank(*ip), *ip));
    let mut out: Vec<IpAddr> = Vec::new();
    for (ip, _) in kept {
        if !out.contains(&ip) {
            out.push(ip);
        }
    }
    out
}

/// How likely `ip` is to be the address a device on the same network reaches: the
/// home and office ranges first (192.168/16, then 10/8, then 172.16/12), then
/// link-local IPv4, then IPv6 unique local addresses.
pub fn rank(ip: IpAddr) -> u8 {
    let v4 = match ip {
        IpAddr::V4(v4) => Some(v4),
        IpAddr::V6(v6) => v6.to_ipv4_mapped(),
    };
    match v4 {
        Some(v4) => match v4.octets() {
            [192, 168, ..] => 0,
            [10, ..] => 1,
            [172, ..] => 2,
            _ => 3,
        },
        None => 4,
    }
}

/// Whether `ip` is an address on a private local network, one an exchange may use:
///
/// - IPv4 `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` (RFC 1918), and
///   `169.254.0.0/16` (link-local, two computers joined with no router);
/// - IPv6 `fc00::/7` (unique local addresses, RFC 4193);
/// - an IPv4 address written as IPv6 (`::ffff:192.168.1.2`) as that IPv4 address.
///
/// Not: loopback, unspecified, multicast, broadcast, documentation, the shared
/// space of carrier networks (`100.64.0.0/10`), IPv6 link-local (`fe80::/10`, which
/// means nothing without the interface it is on, and a QR code cannot say which),
/// and every public address.
pub fn is_private_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_private_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_private_v4(v4),
            None => is_unique_local_v6(v6),
        },
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local()
}

fn is_unique_local_v6(ip: Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xfe00) == 0xfc00
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    /// The filter every address listened on and connected to goes through.
    #[test]
    fn only_private_local_network_addresses_pass() {
        for private in [
            "10.0.0.1",
            "10.255.255.254",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.0.1",
            "192.168.1.20",
            "169.254.10.20",
            "fd12:3456:789a::5",
            "fc00::1",
            "::ffff:192.168.1.2",
        ] {
            assert!(is_private_lan(ip(private)), "{private}");
            assert!(AddressPolicy::PrivateLan.allows(ip(private)), "{private}");
        }
        for other in [
            "127.0.0.1",
            "::1",
            "0.0.0.0",
            "::",
            "8.8.8.8",
            "172.15.255.255",
            "172.32.0.1",
            "192.169.0.1",
            "100.64.0.1",
            "224.0.0.251",
            "255.255.255.255",
            "192.0.2.1",
            "fe80::1",
            "2001:db8::1",
            "2a00:1450:4007::64",
            "ff02::fb",
            "::ffff:8.8.8.8",
        ] {
            assert!(!is_private_lan(ip(other)), "{other}");
            assert!(!AddressPolicy::PrivateLan.allows(ip(other)), "{other}");
        }
    }

    #[test]
    fn the_loopback_policy_takes_loopback_and_nothing_else() {
        assert!(AddressPolicy::Loopback.allows(ip("127.0.0.1")));
        assert!(AddressPolicy::Loopback.allows(ip("::1")));
        assert!(!AddressPolicy::Loopback.allows(ip("192.168.1.20")));
        assert_eq!(
            AddressPolicy::Loopback.listen_addresses().unwrap(),
            vec![ip("127.0.0.1")]
        );
    }

    /// Whatever this computer's interfaces are, what is listened on under the
    /// program's policy is private, or there is nothing.
    #[test]
    fn this_computers_listen_addresses_are_all_private() {
        match AddressPolicy::PrivateLan.listen_addresses() {
            Ok(found) => {
                assert!(!found.is_empty());
                assert!(found.iter().all(|a| is_private_lan(*a)), "{found:?}");
            }
            Err(LinkError::NoPrivateAddress) => {}
            Err(e) => panic!("{e}"),
        }
    }

    /// A real interface's address is listened on, and named first; a virtual one's is
    /// not, while a real one exists; with only virtual ones, they are used.
    #[test]
    fn real_interfaces_come_first_and_virtual_ones_only_alone() {
        let found = vec![
            (ip("172.17.0.1"), InterfaceKind::Virtual),
            (ip("fd12::5"), InterfaceKind::Real),
            (ip("10.0.0.7"), InterfaceKind::Unknown),
            (ip("192.168.1.62"), InterfaceKind::Real),
            (ip("192.168.1.62"), InterfaceKind::Real),
        ];
        assert_eq!(
            choose(found),
            vec![ip("192.168.1.62"), ip("fd12::5"), ip("10.0.0.7")]
        );
        let only_virtual = vec![
            (ip("192.168.56.1"), InterfaceKind::Virtual),
            (ip("172.17.0.1"), InterfaceKind::Virtual),
        ];
        assert_eq!(
            choose(only_virtual),
            vec![ip("192.168.56.1"), ip("172.17.0.1")]
        );
        assert!(choose(Vec::new()).is_empty());
        assert!(rank(ip("192.168.0.1")) < rank(ip("10.0.0.1")));
        assert!(rank(ip("10.0.0.1")) < rank(ip("172.16.0.1")));
        assert!(rank(ip("169.254.1.1")) < rank(ip("fd00::1")));
    }

    #[test]
    fn the_names_of_virtual_interfaces_are_known() {
        for name in [
            "docker0",
            "br-1a2b3c",
            "virbr0",
            "veth12ab",
            "vboxnet0",
            "vmnet8",
            "tun0",
            "wg0",
            "utun3",
            "tailscale0",
            "vEthernet (Default Switch)",
            "VirtualBox Host-Only Network",
            "VMware Network Adapter VMnet1",
            "bridge100",
        ] {
            assert!(looks_virtual(name), "{name}");
            assert_eq!(InterfaceKind::of(name), InterfaceKind::Virtual, "{name}");
        }
        for name in [
            "eth0", "enp3s0", "wlan0", "wlp2s0", "en0", "Wi-Fi", "Ethernet",
        ] {
            assert!(!looks_virtual(name), "{name}");
        }
    }

    /// On this computer: a virtual interface's address is listened on only when no real or
    /// unknown interface has a private address.
    #[test]
    fn this_computer_listens_on_no_virtual_interface_beside_a_real_one() {
        let Ok(interfaces) = if_addrs::get_if_addrs() else {
            return;
        };
        let usable: Vec<_> = interfaces
            .iter()
            .filter(|i| i.is_oper_up() && !i.is_p2p() && !i.is_loopback())
            .filter(|i| is_private_lan(i.ip()))
            .collect();
        let has_other = usable
            .iter()
            .any(|i| InterfaceKind::of(&i.name) != InterfaceKind::Virtual);
        let Ok(listened) = AddressPolicy::PrivateLan.listen_addresses() else {
            assert!(usable.is_empty());
            return;
        };
        for i in usable {
            if InterfaceKind::of(&i.name) == InterfaceKind::Virtual && has_other {
                assert!(!listened.contains(&i.ip()), "{} ({})", i.ip(), i.name);
            }
        }
    }
}
