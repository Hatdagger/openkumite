//! Rollback driver. The game supplies its snapshots, checksum and a deterministic frame callback.
//! Transport, input prediction, pacing and rollback policy belong to this module.
#[cfg(not(target_arch = "wasm32"))]
use anyhow::bail;
use anyhow::{Context, Result};
use ggrs::{GgrsError, GgrsEvent, GgrsRequest, P2PSession, PlayerType, SessionBuilder, SessionState, SyncTestSession};
use kumite_sim::input::Pad;
use std::net::SocketAddr;
#[cfg(not(target_arch = "wasm32"))]
use web_time::{Duration, Instant};

/// The most frames waited at once when ggrs says this computer runs ahead (it reckons from what the peer reports:
/// a lying report must not freeze the match for minutes).
const MAX_SKIP: u32 = 8;

pub use crate::NetInput;

pub struct NetConfig<T>(std::marker::PhantomData<fn() -> T>);
impl<T> std::fmt::Debug for NetConfig<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NetConfig")
    }
}

/// Who another computer is: a UDP address (`--net-local` testing), or its seat in the room (`netlink.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NetAddr {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Udp(SocketAddr),
    Seat(u8),
}

impl<T: 'static> ggrs::Config for NetConfig<T> {
    type Input = NetInput;
    type InputPredictor = ggrs::PredictRepeatLast;
    type State = T;
    type Address = NetAddr;
}

/// A bad connection for testing (native: UDP, or a room's link): each packet received waits `delay` ± `jitter`, or is
/// lost (`loss` 0..1).
#[cfg(not(target_arch = "wasm32"))]
pub struct LossySocket<S> {
    inner: S,
    delay: Duration,
    jitter: Duration,
    loss: f32,
    queue: Vec<(Instant, NetAddr, ggrs::Message)>,
    rng: u32,
}

#[cfg(not(target_arch = "wasm32"))]
impl<S> LossySocket<S> {
    pub fn new(inner: S, bad: (Duration, Duration, f32), seed: u32) -> Self {
        Self { inner, delay: bad.0, jitter: bad.1, loss: bad.2, queue: Vec::new(), rng: 0x1234_5678 ^ seed }
    }

    fn random(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl<S: ggrs::NonBlockingSocket<NetAddr>> ggrs::NonBlockingSocket<NetAddr> for LossySocket<S> {
    fn send_to(&mut self, msg: &ggrs::Message, addr: &NetAddr) {
        self.inner.send_to(msg, addr);
    }

    fn receive_all_messages(&mut self) -> Vec<(NetAddr, ggrs::Message)> {
        let now = Instant::now();
        for (addr, msg) in self.inner.receive_all_messages() {
            if self.random() < self.loss {
                continue;
            }
            let wait = self.delay + self.jitter.mul_f32(self.random());
            self.queue.push((now + wait, addr, msg));
        }
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.queue).into_iter().partition(|(t, _, _)| *t <= now);
        self.queue = later;
        due.into_iter().map(|(_, a, m)| (a, m)).collect()
    }
}

/// `--net-local`'s UDP socket, its peers by address.
#[cfg(not(target_arch = "wasm32"))]
impl ggrs::NonBlockingSocket<NetAddr> for ggrs::UdpNonBlockingSocket {
    fn send_to(&mut self, msg: &ggrs::Message, addr: &NetAddr) {
        if let NetAddr::Udp(a) = addr {
            ggrs::NonBlockingSocket::<SocketAddr>::send_to(self, msg, a);
        }
    }

    fn receive_all_messages(&mut self) -> Vec<(NetAddr, ggrs::Message)> {
        ggrs::NonBlockingSocket::<SocketAddr>::receive_all_messages(self).into_iter().map(|(a, m)| (NetAddr::Udp(a), m)).collect()
    }
}

enum Session<T: 'static> {
    P2P(Box<P2PSession<NetConfig<T>>>),
    Sync(Box<SyncTestSession<NetConfig<T>>>),
}

/// What a tick asks of the fight, in order.
pub type Requests<T> = Vec<GgrsRequest<NetConfig<T>>>;

pub struct NetPlay<T: 'static> {
    session: Session<T>,
    /// The players this computer plays (all in a sync test).
    pub local: Vec<usize>,
    /// The players in the session.
    pub players: usize,
    input_frame: Vec<Pad>,
    /// Frames to sit out (the session's time sync: this side ran ahead).
    skip: u32,
    /// When the match is over ([`crate::Watch`]).
    watch: crate::Watch<NetAddr>,
    /// Online: this computer has said its match loaded; another computer has not loaded it yet (the room says).
    pub ready_said: bool,
    pub peers_loading: bool,
    /// What the HUD line shows: synchronizing, the ping, a desync.
    pub status: String,
    /// The session's frame the fight is at, and the newest one simulated (to tell a new frame from one run again
    /// after a rollback).
    frame: i32,
    newest: i32,
    /// Frames since the other player left (the fight stops; the app leaves it after a while).
    pub gone: Option<u32>,
}

pub use crate::{INPUT_DELAY, MAX_PREDICTION};

impl<T: 'static> NetPlay<T> {
    /// Exclusive end of the simulated frames safe to send to a spectator.
    pub fn committed(&self) -> i32 {
        match &self.session {
            Session::P2P(s) => s.confirmed_frame().saturating_add(1).clamp(0, self.frame),
            Session::Sync(_) => self.frame,
        }
    }
    pub fn frame(&self) -> i32 {
        self.frame
    }

    /// The session polled, no frame run: a match over here still sends its last inputs again until the others have
    /// them (ggrs resends on a poll; without it a lost last packet left another computer short of the match's end).
    pub fn poll(&mut self) {
        if let Session::P2P(s) = &mut self.session {
            s.poll_remote_clients();
            let _ = s.events().count();
        }
    }

    /// The command line's session, if it asks for one.
    pub fn from_args(args: &[String]) -> Result<Option<Self>> {
        let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
        if let Some(d) = arg("--net-synctest") {
            let d: usize = d.parse().context("--net-synctest N (frames to go back)")?;
            return Ok(Some(Self::synctest(d)?));
        }
        #[cfg(not(target_arch = "wasm32"))]
        return Self::udp_from_args(args);
        #[cfg(target_arch = "wasm32")]
        Ok(None)
    }

    /// `--net-local PORT --net-peer HOST:PORT --net-player 0|1 [--net-delay MS --net-jitter MS --net-loss PCT]`.
    #[cfg(not(target_arch = "wasm32"))]
    fn udp_from_args(args: &[String]) -> Result<Option<Self>> {
        let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
        let (Some(port), Some(peer)) = (arg("--net-local"), arg("--net-peer")) else { return Ok(None) };
        let port: u16 = port.parse().context("--net-local PORT")?;
        let peer: SocketAddr = peer.parse().context("--net-peer HOST:PORT")?;
        let local: usize = arg("--net-player").map_or(Ok(0), |p| p.parse()).context("--net-player 0|1")?;
        if local > 1 {
            bail!("--net-player 0|1");
        }
        Ok(Some(Self::udp(port, peer, local, Self::bad_from_args(args))?))
    }

    /// `--net-delay MS --net-jitter MS --net-loss PCT`: the simulated delay, jitter and loss of the packets received.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn bad_from_args(args: &[String]) -> (Duration, Duration, f32) {
        let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
        let ms = |name: &str| arg(name).and_then(|v| v.parse::<u64>().ok()).map_or(Duration::ZERO, Duration::from_millis);
        let loss = arg("--net-loss").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / 100.0;
        (ms("--net-delay"), ms("--net-jitter"), loss)
    }

    pub fn synctest(check_distance: usize) -> Result<Self> {
        Self::sync_players(2, check_distance)
    }

    /// Exercise the same session and rollback contract with any supported roster.
    pub fn sync_players(players: usize, check_distance: usize) -> Result<Self> {
        anyhow::ensure!(players > 0, "a session needs players");
        let mut builder = SessionBuilder::<NetConfig<T>>::new().with_num_players(players)?.with_check_distance(check_distance).with_input_delay(INPUT_DELAY);
        for player in 0..players {
            builder = builder.add_player(PlayerType::Local, player)?;
        }
        let s = builder.start_synctest_session()?;
        Ok(Self {
            session: Session::Sync(Box::new(s)),
            local: (0..players).collect(),
            players,
            input_frame: Vec::with_capacity(players),
            skip: 0,
            status: format!("SYNC TEST {check_distance}"),
            frame: 0,
            newest: 0,
            gone: None,
            watch: Default::default(),
            ready_said: false,
            // (until the room says otherwise; without a room, a window started by hand: the long wait)
            peers_loading: true,
        })
    }

    /// `bad`: the simulated delay, jitter and loss of the packets received.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn udp(port: u16, peer: SocketAddr, local: usize, bad: (Duration, Duration, f32)) -> Result<Self> {
        let inner = ggrs::UdpNonBlockingSocket::bind_to_port(port).with_context(|| format!("UDP port {port}"))?;
        let socket = LossySocket::new(inner, bad, port as u32);
        log::info!("netplay: player {} on UDP {port}, the other at {peer}; simulated delay {:?} jitter {:?} loss {}%", local + 1, bad.0, bad.1, bad.2 * 100.0);
        Self::p2p(socket, &[if local == 0 { None } else { Some(NetAddr::Udp(peer)) }, if local == 1 { None } else { Some(NetAddr::Udp(peer)) }])
    }

    /// A session over a socket: each player's computer (None: this one).
    pub fn p2p(socket: impl ggrs::NonBlockingSocket<NetAddr> + 'static, players: &[Option<NetAddr>]) -> Result<Self> {
        anyhow::ensure!(players.iter().any(Option::is_none), "a session needs a local player");
        let mut b = SessionBuilder::<NetConfig<T>>::new()
            .with_num_players(players.len())?
            .with_input_delay(INPUT_DELAY)
            .with_max_prediction_window(MAX_PREDICTION)
            .with_desync_detection_mode(ggrs::DesyncDetection::On { interval: 60 })
            .with_disconnect_notify_delay(crate::QUIET_NOTICE)
            .with_disconnect_timeout(crate::GGRS_TIMEOUT)
            .with_fps(60)?;
        for (k, at) in players.iter().enumerate() {
            b = b.add_player(at.map_or(PlayerType::Local, PlayerType::Remote), k)?;
        }
        let s = b.start_p2p_session(socket)?;
        let local = (0..players.len()).filter(|&k| players[k].is_none()).collect();
        Ok(Self {
            session: Session::P2P(Box::new(s)),
            local,
            players: players.len(),
            input_frame: Vec::with_capacity(players.len()),
            skip: 0,
            status: "CONNECTING".to_string(),
            frame: 0,
            newest: 0,
            gone: None,
            watch: Default::default(),
            ready_said: false,
            // (until the room says otherwise; without a room, a window started by hand: the long wait)
            peers_loading: true,
        })
    }

    /// One 60 Hz tick: the local pads in (this computer's players' in order: its first's, its second's), what the
    /// match must do out (nothing while connecting or waiting).
    pub fn tick(&mut self, pads: &[Pad]) -> Requests<T> {
        match &mut self.session {
            Session::Sync(s) => {
                for k in 0..self.players {
                    if let Err(e) = s.add_local_input(k, NetInput::of(pads.get(k).copied().unwrap_or_default())) {
                        log::error!("netplay: {e}");
                    }
                }
                match s.advance_frame() {
                    Ok(r) => r,
                    Err(e) => {
                        // (a checksum that differs after the rollback: the saved state misses something)
                        self.status = format!("SYNC TEST FAILED: {e}");
                        log::error!("netplay sync test: {e}");
                        Vec::new()
                    }
                }
            }
            Session::P2P(s) => {
                // over: the session is left alone (not even polled: the others then hear nothing, and end theirs)
                if let Some(g) = self.gone.as_mut() {
                    *g += 1;
                    return Vec::new();
                }
                s.poll_remote_clients();
                for e in s.events() {
                    self.watch.event(&e);
                    match e {
                        GgrsEvent::WaitRecommendation { skip_frames } => self.skip = skip_frames.min(MAX_SKIP),
                        GgrsEvent::DesyncDetected { frame, local_checksum, remote_checksum, .. } => {
                            self.status = format!("DESYNC AT {frame}");
                            log::error!("netplay: desync at frame {frame}: {local_checksum:x} here, {remote_checksum:x} there");
                        }
                        GgrsEvent::NetworkInterrupted { .. } => self.status = "CONNECTION LOST...".to_string(),
                        e => log::info!("netplay: {e:?}"),
                    }
                }
                // over (a peer disconnected, quiet, never acknowledging, or the match stalled): no frame runs after
                // (crate::Watch)
                // (another computer still loading its match: said, not CONNECTING)
                if s.current_state() != SessionState::Running {
                    self.status = if self.peers_loading { "WAITING FOR THE OTHERS" } else { "CONNECTING" }.to_string();
                }
                let local = &self.local;
                if let Some(why) = self.watch.over(s, (0..self.players).filter(|h| !local.contains(h)), self.peers_loading) {
                    self.status = why.to_string();
                    self.gone = Some(1);
                    return Vec::new();
                }
                if s.current_state() != SessionState::Running {
                    return Vec::new();
                }
                if self.skip > 0 {
                    self.skip -= 1;
                    return Vec::new();
                }
                for (k, &h) in self.local.iter().enumerate() {
                    if let Err(e) = s.add_local_input(h, NetInput::of(pads.get(k).copied().unwrap_or_default())) {
                        log::error!("netplay: {e}");
                        return Vec::new();
                    }
                }
                // the worst ping of the others
                let ping = (0..self.players).filter(|k| !self.local.contains(k)).filter_map(|k| s.network_stats(k).ok()).map(|st| st.ping).max();
                if let Some(ping) = ping
                    && !self.status.starts_with("DESYNC")
                    && !self.status.starts_with("DISCONNECTED")
                {
                    self.status = format!("PING {ping} MS");
                }
                match s.advance_frame() {
                    Ok(r) => r,
                    // (too far ahead of the other's pads: this frame waits)
                    Err(GgrsError::PredictionThreshold) => Vec::new(),
                    Err(e) => {
                        log::error!("netplay: {e}");
                        Vec::new()
                    }
                }
            }
        }
    }
}

/// Mapping from a simulation to a rollback snapshot. No game types enter the session driver.
pub trait Snapshot<G>: Clone {
    fn save(game: &G) -> Self;
    fn restore(self) -> Option<G>;
    fn checksum(game: &G) -> u64;
}

/// Carry out a tick's requests on the fight: save, load, advance (`step`: one frame with every player's pad).
/// Returns how many frames advanced and whether the last one is a frame never simulated before (its sounds and
/// effects play; frames run again after a rollback stay silent).
pub fn apply<G, T: Snapshot<G> + 'static>(net: &mut NetPlay<T>, game: &mut G, requests: Requests<T>, step: &mut dyn FnMut(&mut G, &[Pad])) -> (usize, bool) {
    apply_with(
        net,
        game,
        requests,
        |g| (T::save(g), T::checksum(g)),
        |target, s| {
            if let Some(g) = T::restore(s) {
                *target = g;
                true
            } else {
                false
            }
        },
        step,
    )
}

/// The same request loop for a simulation that restores a checkpoint into
/// existing controllers instead of rebuilding a game from its saved state.
pub fn apply_with<G, T: Clone + 'static>(
    net: &mut NetPlay<T>,
    game: &mut G,
    requests: Requests<T>,
    save: impl Fn(&G) -> (T, u64),
    restore: impl Fn(&mut G, T) -> bool,
    step: &mut dyn FnMut(&mut G, &[Pad]),
) -> (usize, bool) {
    apply_indexed(net, game, requests, save, restore, &mut |g, p, _| step(g, p))
}

/// Like apply_with, reporting the original simulation frame even when replaying a prediction.
pub fn apply_indexed<G, T: Clone + 'static>(
    net: &mut NetPlay<T>,
    game: &mut G,
    requests: Requests<T>,
    save: impl Fn(&G) -> (T, u64),
    restore: impl Fn(&mut G, T) -> bool,
    step: &mut dyn FnMut(&mut G, &[Pad], i32),
) -> (usize, bool) {
    let (mut advanced, mut fresh) = (0, false);
    for r in requests {
        match r {
            GgrsRequest::SaveGameState { cell, frame } => {
                let (state, checksum) = save(game);
                cell.save(frame, Some(state), Some(checksum as u128));
            }
            GgrsRequest::LoadGameState { cell, frame } => {
                if cell.load().is_some_and(|s| restore(game, s)) {
                    net.frame = frame;
                }
            }
            GgrsRequest::AdvanceFrame { inputs } => {
                net.input_frame.clear();
                net.input_frame.extend(inputs.iter().map(|i| i.0.pad()));
                step(game, &net.input_frame, net.frame);
                advanced += 1;
                net.frame += 1;
                fresh = net.frame > net.newest;
                net.newest = net.newest.max(net.frame);
            }
        }
    }
    (advanced, fresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Score(Vec<u64>);

    impl Snapshot<Self> for Score {
        fn save(game: &Self) -> Self {
            game.clone()
        }
        fn restore(self) -> Option<Self> {
            Some(self)
        }
        fn checksum(game: &Self) -> u64 {
            game.0.iter().fold(0u64, |hash, &n| hash.wrapping_mul(31).wrapping_add(n))
        }
    }

    #[test]
    fn in_place_rollback_preserves_the_loaded_resources() -> Result<()> {
        let mut net = NetPlay::<u64>::synctest(3)?;
        let mut game = (Box::new(8_u64), 0_u64);
        let loaded = std::ptr::from_ref(&*game.0);
        let mut replayed = 0;
        for frame in 0..32 {
            let requests = net.tick(&[Pad { buttons: 8, ..Default::default() }, Pad { buttons: 1, ..Default::default() }]);
            let (steps, fresh) = apply_with(
                &mut net,
                &mut game,
                requests,
                |g| (g.1, g.1),
                |g, s| {
                    g.1 = s;
                    true
                },
                &mut |g, pads| {
                    assert_eq!(std::ptr::from_ref(&*g.0), loaded);
                    g.1 += *g.0 * u64::from(pads[0].buttons) + u64::from(pads[1].buttons);
                },
            );
            assert!(fresh, "frame {frame} {}", net.status);
            replayed += steps - 1;
        }
        assert!(replayed > 0);
        assert_eq!(game.1, (32 - INPUT_DELAY) as u64 * 65);
        Ok(())
    }

    #[test]
    fn rollback_preserves_every_players_input() -> Result<()> {
        for players in [2, 4, 8] {
            let mut session = NetPlay::<Score>::sync_players(players, 3)?;
            let mut game = Score(vec![0; players]);
            let pads: Vec<_> = (1..=players).map(|n| Pad { buttons: n as u8, ..Default::default() }).collect();
            let mut replayed = false;
            for _ in 0..30 {
                let requests = session.tick(&pads);
                let (steps, fresh) = apply(&mut session, &mut game, requests, &mut |game, inputs| {
                    assert_eq!(inputs.len(), players);
                    for (v, pad) in game.0.iter_mut().zip(inputs) {
                        *v += u64::from(pad.buttons);
                    }
                });
                assert!(fresh, "{}", session.status);
                replayed |= steps > 1;
            }
            assert!(replayed);
            assert_eq!(session.frame(), 30);
            for (i, v) in game.0.iter().enumerate() {
                assert_eq!(*v, ((30 - INPUT_DELAY) * (i + 1)) as u64);
            }
        }
        Ok(())
    }
}
