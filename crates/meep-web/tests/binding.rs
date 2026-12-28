//! Meep listens on a fresh `127.x.y.z` and an ephemeral port, never on 127.0.0.1, and only there
//! (spec 002 T109 as amended by D203; FR-020, R5, SC-006; SHELL work order N3, N7). macOS refuses
//! to launch (D203, Q7). The read-back mismatch and the five-try cap are tested beside the code,
//! in `src/address.rs`, where the read-back seam is, and so are the tests that need a fixed source:
//! the program cannot take one (L2, I6).
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

#[cfg(target_os = "macos")]
#[tokio::test]
async fn macos_returns_the_unsupported_error_without_binding() {
    use meep_web::address::{BindError, bind_fresh};
    let mut used = std::collections::HashSet::new();
    let result = bind_fresh(&mut used).await;
    assert_eq!(result.err(), Some(BindError::UnsupportedPlatform));
    assert!(used.is_empty(), "no address was tried");
}

#[cfg(not(target_os = "macos"))]
mod listening {
    use super::support::{DUMMY_BODY, Meep, exchange_raw, launch, parse, request};
    use std::collections::HashSet;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, UdpSocket};

    /// Whether Meep's dummy route answers at `address` (another program, or nothing, does not).
    async fn meep_answers_at(address: SocketAddrV4, meep: &Meep) -> bool {
        match exchange_raw(SocketAddr::V4(address), request("GET", meep, &[])).await {
            Ok(received) if !received.is_empty() => {
                String::from_utf8_lossy(&received).contains(DUMMY_BODY)
            }
            _ => false,
        }
    }

    #[tokio::test]
    async fn listens_on_the_picked_127_address_only() {
        let mut used = HashSet::new();
        let meep = launch(&mut used).await;
        assert_eq!(
            used,
            HashSet::from([*meep.address.ip()]),
            "bound where it picked"
        );
        assert_eq!(meep.address.ip().octets()[0], 127);
        assert!(*meep.address.ip() != Ipv4Addr::LOCALHOST);
        assert!(meep_answers_at(meep.address, &meep).await);
        let neighbour = Ipv4Addr::from(u32::from(*meep.address.ip()) ^ 1);
        assert!(!meep_answers_at(SocketAddrV4::new(neighbour, meep.address.port()), &meep).await);
    }

    #[tokio::test]
    async fn the_port_is_ephemeral_and_chosen_by_the_system() {
        let mut ports = HashSet::new();
        for _ in 0..4 {
            let meep = launch(&mut HashSet::new()).await;
            assert!(meep.address.port() != 0);
            ports.insert(meep.address.port());
        }
        // A port the program chose itself would be the same every time.
        assert!(ports.len() > 1, "the system chose the ports");
    }

    #[tokio::test]
    async fn a_connection_to_127_0_0_1_on_meeps_port_is_not_answered_by_meep() {
        let meep = launch(&mut HashSet::new()).await;
        let loopback = SocketAddrV4::new(Ipv4Addr::LOCALHOST, meep.address.port());
        assert!(!meep_answers_at(loopback, &meep).await);
    }

    /// The machine's own non-loopback IPv4 address, found from the routing table: connecting a
    /// UDP socket sends no packet. `None` when the machine has no such address.
    fn non_loopback_address() -> Option<Ipv4Addr> {
        let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
        // 192.0.2.1 is TEST-NET-1 (RFC 5737): only the route is looked up.
        socket.connect("192.0.2.1:9").ok()?;
        match socket.local_addr().ok()?.ip() {
            IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
            _ => None,
        }
    }

    #[tokio::test]
    async fn the_machines_network_address_cannot_reach_meep() {
        let Some(network) = non_loopback_address() else {
            // CI machines always have one, so a skip there would hide the test (security review
            // of S1, 2026-12-13, L5). Locally the skip is printed.
            assert!(
                std::env::var_os("CI").is_none(),
                "CI machine has no non-loopback IPv4 address: the test would not run"
            );
            println!("SKIPPED: this machine has no non-loopback IPv4 address");
            return;
        };
        let meep = launch(&mut HashSet::new()).await;
        assert!(!meep_answers_at(SocketAddrV4::new(network, meep.address.port()), &meep).await);
    }

    /// A second listener on Meep's exact address and port, with default options, is refused by
    /// the operating system, on every system (security review of S1, L4; on Windows Meep also sets
    /// `SO_EXCLUSIVEADDRUSE`, tested in `exclusive` below).
    #[tokio::test]
    async fn a_second_listener_on_meeps_exact_address_is_refused() {
        let meep = launch(&mut HashSet::new()).await;
        assert!(TcpListener::bind(meep.address).is_err());
        let reply = meep.send(&meep.ask("GET")).await;
        assert_eq!(reply.body_text(), DUMMY_BODY);
    }

    /// Another program listening on all addresses on Meep's port, after Meep started: requests to
    /// Meep's exact address still reach Meep (N3). Linux refuses the wildcard bind outright, and
    /// that is asserted there. Windows allows it beside Meep's specific bind (observed on Windows
    /// 11 Pro build 26300, 2026-12-13), so there it is printed and the requests are what is
    /// asserted. A wildcard listener started before Meep does not apply: Meep binds port 0, and
    /// the system picks a port no listener holds.
    #[tokio::test]
    async fn a_wildcard_listener_does_not_take_requests_for_meeps_address() {
        let mut used = HashSet::new();
        let meep = launch(&mut used).await;
        let after = TcpListener::bind(SocketAddrV4::new(
            Ipv4Addr::UNSPECIFIED,
            meep.address.port(),
        ));
        println!(
            "wildcard bind on Meep's port after Meep: {}",
            if after.is_ok() { "allowed" } else { "refused" }
        );
        #[cfg(target_os = "linux")]
        assert!(
            after.is_err(),
            "Linux must refuse a wildcard bind on Meep's port"
        );
        for _ in 0..3 {
            let reply = meep.send(&meep.ask("GET")).await;
            assert_eq!(reply.body_text(), DUMMY_BODY);
        }
        let raw = exchange_raw(SocketAddr::V4(meep.address), request("GET", &meep, &[]))
            .await
            .unwrap();
        assert_eq!(parse(&raw).status, 200);
        drop(after);
    }
}

/// L4, D-4: on Windows Meep sets `SO_EXCLUSIVEADDRUSE` before it binds (Microsoft: "Using
/// SO_REUSEADDR and SO_EXCLUSIVEADDRUSE"). The option is read back from the listener `bind_fresh`
/// returns; that read-back is the only proof the option is on. The refusal of a second socket that
/// asks to share the address and port with `SO_REUSEADDR` proves nothing about the option: the
/// contract records the same refusal without it (same user, build 26300). Which account makes the
/// second bind is for the acceptance run (a second account).
#[cfg(windows)]
mod exclusive {
    use meep_web::address::bind_fresh;
    use socket2::{Domain, Protocol, SockRef, Socket, Type};
    use std::collections::HashSet;
    use std::net::SocketAddr;

    #[tokio::test]
    async fn the_listener_is_exclusive_on_windows() {
        let (listener, meep) = bind_fresh(&mut HashSet::new()).await.unwrap();
        assert!(
            SockRef::from(&listener).exclusive_address().unwrap(),
            "SO_EXCLUSIVEADDRUSE reads back on"
        );
        let second = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)).unwrap();
        second.set_reuse_address(true).unwrap();
        assert!(
            second.bind(&SocketAddr::V4(meep).into()).is_err(),
            "a bind with SO_REUSEADDR on Meep's address and port is refused"
        );
    }
}
