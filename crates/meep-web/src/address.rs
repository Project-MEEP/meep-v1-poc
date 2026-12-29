//! The fresh loopback address for each launch (spec 002 T109, T113; FR-020, D203 option C; SHELL
//! work order N3, N7). Meep listens on a random `127.x.y.z` and an ephemeral port, never on
//! 127.0.0.1 and never on IPv6 `::1` (dropped by D203).

use crate::random::{self, RandomError, Source, System};
use std::collections::HashSet;
use std::net::Ipv4Addr;
#[cfg(target_os = "macos")]
use std::net::SocketAddrV4;
#[cfg(not(target_os = "macos"))]
use std::net::{SocketAddr, SocketAddrV4};
use tokio::net::TcpListener;

/// How many fresh addresses a start tries before it gives up (N3: "up to five new ones, then a
/// start error").
pub const MAX_TRIES: usize = 5;

/// How many values `pick_address` draws from its source before it gives up. A working random
/// source is rejected about 3 times in 2^24 draws (plus the share of addresses already used), so
/// 64 draws only run out when the source is broken. Project's own rule: a stuck source must end
/// in an error, not a hang.
pub const MAX_DRAWS: usize = 64;

/// The host bits of the lowest and highest address Meep may pick: 127.0.0.2 and 127.255.255.254.
/// 127.0.0.1 is what every other local program uses, and 127.255.255.255 is the broadcast address
/// of 127.0.0.0/8 (N7).
const LOWEST_HOST: u32 = 0x00_00_02;
const HIGHEST_HOST: u32 = 0xFF_FF_FE;
const HOST_BITS: u32 = 0xFF_FF_FF;

/// Why no fresh address could be opened. A start that gets one of these stops with a message; it
/// never falls back to 127.0.0.1 (N3, design point 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    /// Up to `MAX_TRIES` fresh addresses were tried and none could be opened and read back. Fewer
    /// (down to none) were tried when the picker gave up first after `MAX_DRAWS` draws; a source
    /// that fails is `RandomSource`, not this.
    NoFreshAddress,
    /// macOS answers only on 127.0.0.1 by default, so Meep does not launch there until option B
    /// is tested on a Mac (owner decision D203, question Q7).
    UnsupportedPlatform,
    /// On Windows the exclusive-port option (`SO_EXCLUSIVEADDRUSE`) could not be set or did not
    /// read back as on, so no listener was returned (L4, D-4). Not retried on another address:
    /// the option is the same for every address.
    ExclusivePortNotSet,
    /// The operating system's random source failed. Never replaced by another source (L2, I6).
    RandomSource(RandomError),
}

/// Picks an address evenly from 127.0.0.2 to 127.255.255.254 that is not in `used` (N7).
///
/// `source` is the system's random source in production (`bind_fresh`); tests pass a fixed
/// sequence through the crate-private `bind_fresh_from`. A failing source is an error, never a
/// fallback (L2, I6).
///
/// Rejection sampling, no modulo: the low 24 bits of a draw are the host part, and a draw whose
/// host part is outside the range, or whose address is in `used`, is dropped and the next one is
/// taken. Every allowed address is therefore equally likely. Returns `Ok(None)` after `MAX_DRAWS`
/// draws without a usable value (a stuck source) and `Err` when the source fails.
pub(crate) fn pick_address(
    source: &mut dyn Source,
    used: &HashSet<Ipv4Addr>,
) -> Result<Option<Ipv4Addr>, RandomError> {
    for _ in 0..MAX_DRAWS {
        let host = random::next_u32(source)? & HOST_BITS;
        let in_range = (LOWEST_HOST..=HIGHEST_HOST).contains(&host);
        let address = Ipv4Addr::from(0x7F00_0000 | host);
        if in_range && !used.contains(&address) {
            return Ok(Some(address));
        }
    }
    Ok(None)
}

/// Opens a listener on a fresh address and an ephemeral port (T113 as amended by D203; N3).
///
/// Each try picks an address not in `used`, adds it to `used` (so it is never tried twice in one
/// run), binds port 0 on it, and reads the bound address back: the IP must be the one asked for,
/// or the listener is closed and the try counts as failed. After up to `MAX_TRIES` failed tries
/// (fewer, even none, if the picker gives up after `MAX_DRAWS` draws) the result is
/// `BindError::NoFreshAddress`. When a draw itself fails it is `BindError::RandomSource`: no bind
/// is made for that draw, but earlier draws of the same call may already have tried one. There is
/// no fallback address. The addresses come from the operating system's random source only (L2, I6).
pub async fn bind_fresh(
    used: &mut HashSet<Ipv4Addr>,
) -> Result<(TcpListener, SocketAddrV4), BindError> {
    bind_fresh_from(&mut System, used).await
}

/// `bind_fresh` with the source passed in. Crate-private: tests pass a fixed sequence, the
/// program cannot.
#[cfg(not(target_os = "macos"))]
pub(crate) async fn bind_fresh_from(
    source: &mut dyn Source,
    used: &mut HashSet<Ipv4Addr>,
) -> Result<(TcpListener, SocketAddrV4), BindError> {
    bind_fresh_with(source, used, &mut |listener| listener.local_addr()).await
}

/// On macOS no listener is opened (D203, Q7).
#[cfg(target_os = "macos")]
pub(crate) async fn bind_fresh_from(
    _source: &mut dyn Source,
    _used: &mut HashSet<Ipv4Addr>,
) -> Result<(TcpListener, SocketAddrV4), BindError> {
    Err(BindError::UnsupportedPlatform)
}

/// `bind_fresh` with the read-back injected, so a test can make the operating system appear to
/// bind another address than the one asked for.
#[cfg(not(target_os = "macos"))]
async fn bind_fresh_with(
    source: &mut dyn Source,
    used: &mut HashSet<Ipv4Addr>,
    read_back: &mut dyn FnMut(&TcpListener) -> std::io::Result<SocketAddr>,
) -> Result<(TcpListener, SocketAddrV4), BindError> {
    for _ in 0..MAX_TRIES {
        let Some(ip) = pick_address(source, used).map_err(BindError::RandomSource)? else {
            break;
        };
        used.insert(ip);
        let listener = match open_listener(SocketAddrV4::new(ip, 0)).await {
            Ok(listener) => listener,
            Err(OpenFailed::Exclusive) => return Err(BindError::ExclusivePortNotSet),
            Err(OpenFailed::Bind) => continue,
        };
        match read_back(&listener) {
            Ok(SocketAddr::V4(bound)) if *bound.ip() == ip && bound.port() != 0 => {
                return Ok((listener, bound));
            }
            // Anything else: `listener` is dropped here, which closes it.
            _ => continue,
        }
    }
    Err(BindError::NoFreshAddress)
}

/// Why a listener could not be opened on one address.
#[cfg(not(target_os = "macos"))]
#[cfg_attr(not(windows), allow(dead_code))] // `Exclusive` is only produced on Windows
enum OpenFailed {
    /// The address or port could not be bound (or the socket not made): the next try may work.
    Bind,
    /// The exclusive-port option is not on: no try may work, the start stops (fails closed).
    Exclusive,
}

/// Linux: the plain bind, as before.
#[cfg(not(any(target_os = "macos", windows)))]
async fn open_listener(address: SocketAddrV4) -> Result<TcpListener, OpenFailed> {
    TcpListener::bind(address)
        .await
        .map_err(|_| OpenFailed::Bind)
}

/// Windows: a socket with `SO_EXCLUSIVEADDRUSE` set before the bind (L4; Microsoft: "Using
/// SO_REUSEADDR and SO_EXCLUSIVEADDRUSE"), non-blocking, then handed to tokio. Safe code only:
/// `socket2` holds the system calls.
#[cfg(windows)]
async fn open_listener(address: SocketAddrV4) -> Result<TcpListener, OpenFailed> {
    use socket2::{Domain, Protocol, Socket, Type};
    /// The backlog the plain bind had: tokio 1.55.0 binds through mio 1.2.5, whose backlog is 128.
    const BACKLOG: i32 = 128;
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))
        .map_err(|_| OpenFailed::Bind)?;
    if !exclusive_confirmed(
        socket.set_exclusive_address(true),
        socket.exclusive_address(),
    ) {
        return Err(OpenFailed::Exclusive);
    }
    socket.set_nonblocking(true).map_err(|_| OpenFailed::Bind)?;
    socket
        .bind(&SocketAddr::V4(address).into())
        .map_err(|_| OpenFailed::Bind)?;
    socket.listen(BACKLOG).map_err(|_| OpenFailed::Bind)?;
    TcpListener::from_std(socket.into()).map_err(|_| OpenFailed::Bind)
}

/// The option counts as on only when it was set without error and reads back as on.
#[cfg(any(windows, test))]
fn exclusive_confirmed(set: std::io::Result<()>, read_back: std::io::Result<bool>) -> bool {
    set.is_ok() && matches!(read_back, Ok(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source built from a function that gives one `u32` per draw (four bytes).
    struct Draws<F: FnMut() -> u32>(F);

    impl<F: FnMut() -> u32> Source for Draws<F> {
        fn fill(&mut self, dst: &mut [u8]) -> Result<(), RandomError> {
            dst.copy_from_slice(&(self.0)().to_le_bytes());
            Ok(())
        }
    }

    /// A source that gives `values` in order, then panics: a test that draws more than it planned
    /// fails loudly.
    fn fixed(values: &[u32]) -> impl Source + '_ {
        let mut next = values.iter();
        Draws(move || *next.next().expect("the fixed source ran out"))
    }

    /// A deterministic spread of 32-bit values (xorshift32), standing in for the random source.
    fn xorshift(mut state: u32) -> impl Source {
        Draws(move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        })
    }

    fn pick(source: &mut dyn Source, used: &HashSet<Ipv4Addr>) -> Option<Ipv4Addr> {
        pick_address(source, used).expect("the test source does not fail")
    }

    #[test]
    fn range_bounds_are_127_0_0_2_to_127_255_255_254() {
        let none = HashSet::new();
        assert_eq!(
            pick(&mut fixed(&[0x00_00_02]), &none),
            Some(Ipv4Addr::new(127, 0, 0, 2))
        );
        assert_eq!(
            pick(&mut fixed(&[0x00_FF_FF_FE]), &none),
            Some(Ipv4Addr::new(127, 255, 255, 254))
        );
    }

    /// 127.0.0.0, 127.0.0.1 and 127.255.255.255 are each dropped and the next draw is taken.
    #[test]
    fn never_picks_127_0_0_1_or_the_broadcast_or_below_127_0_0_2() {
        let none = HashSet::new();
        let draws = [0x00_00_00, 0x00_00_01, 0x00_FF_FF_FF, 0x00_12_34_56];
        assert_eq!(
            pick(&mut fixed(&draws), &none),
            Some(Ipv4Addr::new(127, 0x12, 0x34, 0x56))
        );
    }

    #[test]
    fn never_repeats_an_address_in_used() {
        let used = HashSet::from([Ipv4Addr::new(127, 1, 2, 3), Ipv4Addr::new(127, 4, 5, 6)]);
        let draws = [0x01_02_03, 0x04_05_06, 0x01_02_03, 0x07_08_09];
        assert_eq!(
            pick(&mut fixed(&draws), &used),
            Some(Ipv4Addr::new(127, 7, 8, 9))
        );
    }

    /// The high byte of a draw is ignored and the host part is used as it is: no remainder is
    /// taken, so no address is favoured. With a modulo over the 16,777,213 allowed addresses,
    /// 0x00FF_FFFE and 0xFFFF_FFFE would land elsewhere, and the rejected values would map to
    /// addresses instead of being dropped.
    #[test]
    fn rejection_sampling_has_no_modulo_bias() {
        let none = HashSet::new();
        // Rejected (shown by the draw that follows being the one used): host parts 0, 1, 0xFFFFFF,
        // whatever the high byte.
        let draws = [0xAB_00_00_00, 0xCD_00_00_01, 0xEF_FF_FF_FF, 0xFF_FF_FF_FE];
        assert_eq!(
            pick(&mut fixed(&draws), &none),
            Some(Ipv4Addr::new(127, 255, 255, 254))
        );
        assert_eq!(
            pick(&mut fixed(&[0x01_00_00_05]), &none),
            Some(Ipv4Addr::new(127, 0, 0, 5))
        );
    }

    /// Over a large fixed sequence, every value of each of the three variable octets turns up,
    /// and no picked address is outside the range.
    #[test]
    fn spread_covers_all_three_variable_octets() {
        let mut source = xorshift(0x2545_F491);
        let none = HashSet::new();
        let mut seen = [[false; 256]; 3];
        for _ in 0..20_000 {
            let address = pick(&mut source, &none).expect("an address");
            let [first, b, c, d] = address.octets();
            assert_eq!(first, 127);
            assert!(address != Ipv4Addr::new(127, 0, 0, 1));
            assert!(address != Ipv4Addr::new(127, 255, 255, 255));
            assert!(u32::from(address) >= u32::from(Ipv4Addr::new(127, 0, 0, 2)));
            for (octet, value) in [b, c, d].into_iter().enumerate() {
                seen[octet][usize::from(value)] = true;
            }
        }
        for (octet, values) in seen.iter().enumerate() {
            let missing = values.iter().filter(|seen| !**seen).count();
            assert_eq!(missing, 0, "octet {} misses {missing} values", octet + 2);
        }
    }

    #[test]
    fn a_stuck_source_gives_none_instead_of_a_hang() {
        let none = HashSet::new();
        assert_eq!(pick(&mut Draws(|| 1), &none), None);
    }

    #[test]
    fn the_option_counts_as_on_only_when_set_and_read_back_on() {
        let denied = || std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(exclusive_confirmed(Ok(()), Ok(true)));
        assert!(!exclusive_confirmed(Err(denied()), Ok(true)));
        assert!(!exclusive_confirmed(Ok(()), Ok(false)));
        assert!(!exclusive_confirmed(Ok(()), Err(denied())));
    }

    #[cfg(not(target_os = "macos"))]
    mod binding {
        use super::*;
        use std::net::TcpStream;
        use std::time::Duration;

        /// A read-back that reports another address than the one bound, and records the real one.
        fn lying_read_back(
            real: &mut Vec<SocketAddr>,
        ) -> impl FnMut(&TcpListener) -> std::io::Result<SocketAddr> + '_ {
            move |listener| {
                let bound = listener.local_addr()?;
                real.push(bound);
                Ok(SocketAddr::from((
                    Ipv4Addr::new(127, 0, 0, 1),
                    bound.port(),
                )))
            }
        }

        fn nothing_answers_at(address: SocketAddr) -> bool {
            TcpStream::connect_timeout(&address, Duration::from_secs(2)).is_err()
        }

        #[tokio::test]
        async fn a_read_back_mismatch_counts_as_a_failed_try() {
            let mut used = HashSet::new();
            let mut source = xorshift(0x1357_9BDF);
            let mut real = Vec::new();
            let mut calls = 0;
            let mut read_back = |listener: &TcpListener| {
                calls += 1;
                let bound = listener.local_addr()?;
                if calls == 1 {
                    real.push(bound);
                    return Ok(SocketAddr::from((
                        Ipv4Addr::new(127, 0, 0, 1),
                        bound.port(),
                    )));
                }
                Ok(bound)
            };
            let (_listener, bound) = bind_fresh_with(&mut source, &mut used, &mut read_back)
                .await
                .expect("the second try succeeds");
            assert_eq!(calls, 2);
            assert_eq!(used.len(), 2);
            assert!(real[0].ip() != std::net::IpAddr::V4(*bound.ip()));
            // The mismatched listener was closed.
            assert!(nothing_answers_at(real[0]));
        }

        #[tokio::test]
        async fn after_five_failed_tries_a_start_error_and_nothing_bound() {
            let mut used = HashSet::new();
            let mut source = xorshift(0x0BAD_F00D);
            let mut real = Vec::new();
            let result =
                bind_fresh_with(&mut source, &mut used, &mut lying_read_back(&mut real)).await;
            assert_eq!(result.err(), Some(BindError::NoFreshAddress));
            assert_eq!(real.len(), 5, "five tries (N3)");
            assert_eq!(used.len(), 5);
            for address in real {
                assert!(nothing_answers_at(address), "{address} still answers");
            }
        }

        /// Even when every try fails, 127.0.0.1 is never tried and never bound.
        #[tokio::test]
        async fn never_127_0_0_1_even_when_every_try_fails() {
            let mut used = HashSet::new();
            // Draws that would be 127.0.0.1 come first and between the others.
            let mut draws = [
                1, 1, 0x0A_0B_0C, 1, 0x0D_0E_0F, 1, 0x10_11_12, 0x13_14_15, 0x16_17_18,
            ]
            .into_iter();
            let mut source = Draws(move || draws.next().unwrap_or(1));
            let mut real = Vec::new();
            let result =
                bind_fresh_with(&mut source, &mut used, &mut lying_read_back(&mut real)).await;
            assert_eq!(result.err(), Some(BindError::NoFreshAddress));
            assert!(!used.contains(&Ipv4Addr::LOCALHOST));
            assert!(
                real.iter()
                    .all(|a| a.ip() != std::net::IpAddr::V4(Ipv4Addr::LOCALHOST))
            );
            assert_eq!(real.len(), 5, "five tries (N3)");
        }

        /// The same fixed source twice gives the same address; the ports still differ, because the
        /// system chose them.
        #[tokio::test]
        async fn the_port_is_ephemeral_and_chosen_by_the_system() {
            let (_a, a) = bind_fresh_from(&mut xorshift(0x2468_ACE1), &mut HashSet::new())
                .await
                .unwrap();
            let (_b, b) = bind_fresh_from(&mut xorshift(0x2468_ACE1), &mut HashSet::new())
                .await
                .unwrap();
            assert_eq!(a.ip(), b.ip());
            assert!(a.port() != 0 && b.port() != 0 && a.port() != b.port());
        }

        /// The same fixed source for both: the second launch must skip the first one's address.
        #[tokio::test]
        async fn two_launches_in_one_run_never_share_an_address() {
            let mut used = HashSet::new();
            let (_first, first) = bind_fresh_from(&mut xorshift(0x1D2C_3B4A), &mut used)
                .await
                .unwrap();
            let (_second, second) = bind_fresh_from(&mut xorshift(0x1D2C_3B4A), &mut used)
                .await
                .unwrap();
            assert!(first.ip() != second.ip());
            assert_eq!(used.len(), 2);
        }
    }
}
