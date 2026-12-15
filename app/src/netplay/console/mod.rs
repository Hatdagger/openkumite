//! Adapt the console session and its existing lobby negotiation to the shared lockstep driver.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments, clippy::type_complexity, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod connect;
pub mod handshake;
pub use connect::{Connect, Setup};
pub use handshake::{Handshake, Offer};
use kumite_game::bloody_roar::frontend::options::Prefs;
use kumite_game::bloody_roar::session::{self, FrameInput, GameState, Out, Request};
#[cfg(not(target_arch = "wasm32"))]
pub use kumite_net::lockstep::udp;
#[cfg(feature = "netplay-webrtc")]
pub use kumite_net::lockstep::webrtc;
pub use kumite_net::lockstep::{self, link, proto, Stats, Stop, Transport, FRAME, MAX_DELAY, TIMEOUT};

pub type Agreed = lockstep::Agreed<session::SessionStart, Prefs>;
pub type Netplay = lockstep::Netplay<Console>;
pub type Desync = lockstep::Desync<GameState>;

#[derive(Clone, Debug)]
pub struct Console;
const _: () = {
    assert!(proto::LOADED == FrameInput::LOADED);
    assert!(proto::FETCHED == FrameInput::FETCHED);
    assert!(proto::STORED == FrameInput::CARD_STORED);
};
impl lockstep::Simulation for Console {
    type State = GameState;
    type Preferences = Prefs;
    type Input = FrameInput;
    type Output = Out;
    const CHECK_EVERY: u32 = session::replay::CHECK_EVERY;
    fn input(pad: [u16; 2], flags: u8) -> FrameInput {
        FrameInput { pad, flags, ..Default::default() }
    }
    fn progress(s: &GameState, out: &Out) -> lockstep::Progress {
        let mut pending = 0;
        for r in &out.requests {
            pending |= match r {
                Request::Load(_) => proto::LOADED,
                Request::Fetch(_) => proto::FETCHED,
                _ => 0,
            };
        }
        lockstep::Progress { frame: s.frame, stored: out.card_dirty, pending }
    }
    fn checksum(s: &GameState) -> u64 {
        session::hash(s)
    }
    fn sections(s: &GameState) -> Vec<(&'static str, u64)> {
        session::section_hashes(s)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn encode(s: &GameState) -> Vec<u8> {
        session::save_file(s)
    }
}
#[cfg(test)]
mod tests {
    use super::link::{mem_pair, NetSim, SimNet};
    use super::*;
    use kumite_game::bloody_roar::session::SessionStart;
    use kumite_game::bloody_roar::session::{step, Assets, FileCache};
    use kumite_net::lockstep::proto::{Msg, Packet};

    thread_local!(static NOW: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) });
    fn now() -> f64 {
        NOW.with(|n| n.get())
    }

    fn agreed(port: usize, delay: u32) -> Agreed {
        Agreed { port, nonce: 3, delay, start: SessionStart::default(), prefs: Prefs::default(), costume: [0; 2], time: 1_700_000_000 }
    }

    /// One side of a test session: the empty state (no front end, no fight: a step only counts the frame), the
    /// inputs it stepped, the fetch it reports done some ticks after asking.
    struct Side {
        np: Netplay,
        s: GameState,
        seen: Vec<FrameInput>,
        done: u8,
        fetch_at: Option<u32>,
        ticks: u32,
        /// the frames whose input reported a completion
        reported: Vec<u32>,
    }

    /// Both sides over `sim`ulated links, `n` ticks of 1/60 s each: every tick each side polls, steps what it
    /// can (its pad: its port and the frame, `pad`), flushes. `hook(port, frame, state, out)` runs after each
    /// step (a fetch asked for, a state changed on one side only).
    fn run(sim: SimNet, delay: u32, n: u32, mut hook: impl FnMut(usize, &mut Side, &mut Out)) -> [Side; 2] {
        NOW.with(|t| t.set(0.0));
        let (a, b) = mem_pair();
        let mk =
            |port, l: Box<dyn Transport>| Side { np: Netplay::new(l, &agreed(port, delay), 0.0), s: GameState::default(), seen: Vec::new(), done: 0, fetch_at: None, ticks: 0, reported: Vec::new() };
        let mut sides = [mk(0, Box::new(NetSim::new(a, sim, 11, now))), mk(1, Box::new(NetSim::new(b, sim, 22, now)))];
        let files = FileCache::default();
        let assets = Assets { front: None, fight: None, backdrop: None, files: &files, prefs: Prefs::default() };
        for _ in 0..n {
            NOW.with(|t| t.set(t.get() + FRAME));
            for x in sides.iter_mut() {
                x.ticks += 1;
                x.np.poll(now());
                if x.fetch_at.is_some_and(|t| x.ticks >= t) {
                    x.fetch_at = None;
                    x.done |= FrameInput::FETCHED;
                }
                if x.np.ahead() {
                    x.np.flush(now());
                    continue;
                }
                let pad = (x.np.port as u16 + 1) << 12 | (x.np.local_frame() & 0xFF) as u16;
                if x.done != 0 && x.np.wants_local() {
                    x.reported.push(x.np.local_frame());
                }
                if let Some(i) = x.np.input(pad, &mut x.done, now()) {
                    let mut out = Out::default();
                    step(&mut x.s, &assets, i, &[], &mut out);
                    hook(x.np.port, x, &mut out);
                    x.np.stepped(&x.s, &out);
                    x.seen.push(i);
                }
                x.np.flush(now());
            }
        }
        sides
    }

    /// Lossless, lossy (25 %), late and jittery links: both sides step the same inputs in the same order, each
    /// port's pad is its side's (its frame's, `delay` frames late), every checkpoint matches, nothing stops.
    #[test]
    fn same_inputs_both_sides() {
        for (sim, delay) in [
            (SimNet::default(), 2),
            (SimNet { latency: 0.0, loss: 0.25, jitter: 0.0 }, 3),
            (SimNet { latency: 0.08, loss: 0.05, jitter: 0.0 }, 6),
            (SimNet { latency: 0.15, loss: 0.1, jitter: 0.02 }, 10),
        ] {
            let [a, b] = run(sim, delay, 1500, |_, _, _| {});
            assert!(a.np.stopped().is_none() && b.np.stopped().is_none(), "{sim:?}: {:?} {:?}", a.np.stopped(), b.np.stopped());
            let n = a.seen.len().min(b.seen.len());
            assert!(n > 1000, "{sim:?}: {n} steps");
            assert_eq!(a.seen[..n], b.seen[..n], "{sim:?}");
            for (f, i) in a.seen[..n].iter().enumerate() {
                let want = |port: u16| if f < delay as usize { 0 } else { (port + 1) << 12 | (f & 0xFF) as u16 };
                assert_eq!(i.pad, [want(0), want(1)], "{sim:?} frame {f}");
            }
            assert!(a.np.stats.checks >= 15 && b.np.stats.checks >= 15, "{sim:?}: {} {}", a.np.stats.checks, b.np.stats.checks);
            // the round trip: twice the latency, within the jitter and the 60 Hz ticks of both sides
            for x in [&a, &b] {
                let r = x.np.rtt().expect("a round trip");
                assert!(r >= 2.0 * (sim.latency - sim.jitter) - 1e-3 && r <= 2.0 * (sim.latency + sim.jitter) + 3.0 * FRAME, "{sim:?}: rtt {r}");
            }
            eprintln!("{sim:?} delay {delay}: {n} steps, stalls {} / {}, rtt {:.0} ms", a.np.stats.stalls, b.np.stats.stalls, a.np.rtt().unwrap_or(0.0) * 1e3);
        }
    }

    /// A fetch asked for at frame 100 on both sides, done 3 ticks later on the host and 40 on the joiner: FETCHED
    /// comes on both at the same frame, the joiner's report's; a report before the ask does not count.
    #[test]
    fn loads_complete_together() {
        let sim = SimNet { latency: 0.05, loss: 0.1, jitter: 0.01 };
        let [a, b] = run(sim, 4, 600, |port, x, out| {
            if x.s.frame == 50 && port == 1 {
                x.done |= FrameInput::FETCHED; // stale: before the ask
            }
            if x.s.frame == 100 {
                out.requests.push(Request::Fetch(Vec::new()));
                x.fetch_at = Some(x.ticks + if port == 0 { 3 } else { 40 });
            }
        });
        let at = |x: &Side| x.seen.iter().position(|i| i.flags & FrameInput::FETCHED != 0);
        let (fa, fb) = (at(&a), at(&b));
        assert_eq!(fa, fb);
        let f = fa.expect("FETCHED applied") as u32;
        assert_eq!((a.reported.len(), b.reported.len()), (1, 2));
        assert!(b.reported[0] < 100 && a.reported[0] < b.reported[1] && b.reported[1] > 100 + 30, "{:?} {:?}", a.reported, b.reported);
        assert_eq!(f, b.reported[1], "applied at {f}");
        assert_eq!(a.seen.iter().filter(|i| i.flags != 0).count(), 1);
    }

    /// A state changed on one side only: both stop with a desync at the next checkpoint, each with its section
    /// hashes and the other's; the card stored flag follows a card write on both.
    #[test]
    fn desync_detected() {
        let [a, b] = run(SimNet { latency: 0.03, loss: 0.05, jitter: 0.0 }, 3, 400, |port, x, out| {
            if port == 0 && x.s.frame == 130 {
                x.s.music_volume = 0x30;
            }
            if x.s.frame == 20 {
                out.card_dirty = true;
            }
        });
        for x in [&a, &b] {
            assert!(matches!(x.np.stopped(), Some(Stop::Desync { frame: 180, .. })), "{:?}", x.np.stopped());
            let d = x.np.desync().expect("evidence");
            assert!(d.theirs.as_ref().is_some_and(|t| t.iter().any(|s| s.0 == "session")));
            assert_eq!(x.seen[20].flags, FrameInput::CARD_STORED);
            assert!(x.seen.len() < 180 + 3 * 3, "{} steps", x.seen.len());
        }
        assert!(a.np.desync().unwrap().theirs.as_ref().unwrap().iter().zip(&b.np.desync().unwrap().mine).all(|(x, y)| x.0 == y.0 && x.1 == y.1));
    }

    /// A peer that goes quiet times out; one that says Bye has left; a bad packet is counted and ignored.
    #[test]
    fn timeout_and_bye() {
        NOW.with(|t| t.set(0.0));
        let (a, mut b) = mem_pair();
        let mut np = Netplay::new(Box::new(a), &agreed(0, 2), 0.0);
        b.send(b"junk");
        b.send(&proto::encode(&Packet { nonce: 99, msg: Msg::Go }));
        np.poll(1.0);
        assert_eq!((np.stats.bad, np.stopped()), (2, None));
        np.poll(TIMEOUT + 0.5);
        assert!(matches!(np.stopped(), Some(Stop::Timeout(_))));
        let (a, mut b) = mem_pair();
        let mut np = Netplay::new(Box::new(a), &agreed(1, 2), 0.0);
        b.send(&proto::encode(&Packet { nonce: 3, msg: Msg::Bye { why: "quit".into() } }));
        np.poll(0.1);
        assert_eq!(np.stopped(), Some(&Stop::Left("quit".into())));
        assert!(np.input(0, &mut 0, 0.1).is_none());
    }

    /// A stalled peer's packets carry the same `at`: a reordered older one neither replaces the echoed clock nor
    /// feeds the round trip.
    #[test]
    fn stale_echo() {
        let (a, mut b) = mem_pair();
        let mut np = Netplay::new(Box::new(a), &agreed(0, 2), 0.0);
        let inputs = |ping, pong, held| proto::encode(&Packet { nonce: 3, msg: Msg::Inputs { at: 5, adv: 0, ack: 0, first: 0, inputs: Vec::new(), checks: Vec::new(), ping, pong, held } });
        // this side's clock 1000 ms echoed after a 50 ms trip, then an older packet (an echo of 900 ms) comes late
        b.send(&inputs(65530, 1000, 0));
        np.poll(1.05);
        b.send(&inputs(65500, 900, 0));
        np.poll(1.06);
        assert_eq!(np.last_peer_ping(), Some(65530));
        assert!((np.rtt().unwrap() - 0.05).abs() < 1e-9, "{:?}", np.rtt());
        // a newer one across the u16 wrap is taken
        b.send(&inputs(4, 1010, 0));
        np.poll(1.07);
        assert_eq!(np.last_peer_ping(), Some(4));
    }

    /// Two sides over real UDP on 127.0.0.1 (one thread, polled in turn): the handshake, then 600 steps in
    /// lockstep with the same inputs on both, the checkpoints matched, a Bye.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn loopback_udp() {
        use super::udp::Udp;
        let clock = std::time::Instant::now();
        let t = || clock.elapsed().as_secs_f64();
        let host = Udp::host("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = host.local_addr().unwrap();
        let (mut hl, mut jl): (Box<dyn Transport>, Box<dyn Transport>) = (Box::new(host), Box::new(Udp::join(addr).unwrap()));
        let offer = Offer { start: SessionStart { seed: 5, ..Default::default() }, prefs: Prefs::default(), costume: [0; 2], time: 1, delay: Some(3) };
        let (mut h, mut j) = (Handshake::host(offer), Handshake::join(42, kumite_game::bloody_roar::assets::game_tables::default_buttons(), 0, 0, 0, t()));
        let (mut ha, mut ja) = (None, None);
        while ha.is_none() || ja.is_none() {
            assert!(t() < 10.0, "handshake timed out");
            if ja.is_none() {
                ja = j.poll(&mut *jl, t()).unwrap();
            }
            if ha.is_none() {
                ha = h.poll(&mut *hl, t()).unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let (ha, ja) = (ha.unwrap(), ja.unwrap());
        assert_eq!((ja.start.seed, ja.delay, ha.delay), (5, 3, 3));
        let files = FileCache::default();
        let assets = Assets { front: None, fight: None, backdrop: None, files: &files, prefs: Prefs::default() };
        let mut sides: Vec<(Netplay, GameState, Vec<FrameInput>)> = [(hl, ha), (jl, ja)].into_iter().map(|(l, a)| (Netplay::new(l, &a, t()), GameState::default(), Vec::new())).collect();
        while sides.iter().any(|x| x.2.len() < 600) {
            assert!(t() < 30.0, "lockstep timed out at {:?}", sides.iter().map(|x| x.2.len()).collect::<Vec<_>>());
            for (np, s, seen) in sides.iter_mut() {
                np.poll(t());
                let pad = 0x100 * (np.port as u16 + 1) + (np.local_frame() % 7) as u16;
                while seen.len() < 600
                    && let Some(i) = np.input(pad, &mut 0, t())
                {
                    let out = Out::default();
                    step(s, &assets, i, &[], &mut Out::default());
                    np.stepped(s, &out);
                    seen.push(i);
                }
                np.flush(t());
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(sides[0].2, sides[1].2);
        assert!(sides.iter().all(|x| x.0.stopped().is_none() && x.0.stats.checks >= 8), "{:?}", sides.iter().map(|x| x.0.stats).collect::<Vec<_>>());
        sides[0].0.close("done");
        for _ in 0..200 {
            sides[1].0.poll(t());
            if sides[1].0.stopped().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(sides[1].0.stopped(), Some(&Stop::Left("done".into())));
    }
}
