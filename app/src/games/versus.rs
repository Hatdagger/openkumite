//! The game owns simulation and checkpoints. GGRS owns pad order and the
//! prediction window. Only a new display frame may advance audio and effects.
use anyhow::{bail, ensure, Context, Result};
use kumite_sim::input::Pad;
use web_time::Instant;

pub(super) trait Rollback {
    type State: 'static;
    fn checkpoint(&self) -> Self::State;
    fn rewind(&mut self, saved: &Self::State);
    fn checksum(&self, seed: u64) -> u64;
    fn step_pads(&mut self, pads: [Pad; 2]);
}
fn arg(args: &[String], key: &str) -> Option<String> {
    args.windows(2).find(|pair| pair[0] == key).map(|pair| pair[1].clone())
}
use kumite_net::driver::{self, NetPlay};
use kumite_net::{
    driver::NetAddr,
    link::{Link, LinkSocket},
    lockstep::webrtc::Room,
    online, LobbyMsg,
};
use std::{cell::RefCell, rc::Rc};

enum State<T: 'static> {
    Waiting { link: Rc<RefCell<Link>>, since: Instant, status: String, local: usize },
    Playing(Box<NetPlay<Rc<T>>>),
}

pub(super) struct Network<G: Rollback> {
    state: State<G::State>,
    seed: u64,
    rewinds: u64,
    pub peer: bool,
}

impl<G: Rollback> Network<G> {
    pub fn local(&self) -> usize {
        match &self.state {
            State::Waiting { local, .. } => *local,
            State::Playing(s) => s.local[0],
        }
    }
    pub fn open(args: &[String], namespace: &str, fingerprint: impl FnOnce() -> Result<u64>) -> Result<Option<Self>> {
        let direct = args.iter().any(|a| a.starts_with("--net-"));
        let online = args.iter().any(|a| a == "--online");
        ensure!(online || !args.iter().any(|a| matches!(a.as_str(), "--signal" | "--host-room")), "specify --online CODE");
        if !direct && !online {
            return Ok(None);
        }
        let seed = fingerprint()?;
        if online {
            ensure!(!direct, "choose WebRTC or direct networking");
            let code = arg(args, "--online").context("--online CODE")?;
            let signal = arg(args, "--signal").unwrap_or_else(|| online::DEFAULT_SIGNAL.into());
            let room = Room::new(&signal, &code).map_err(anyhow::Error::msg)?;
            let host = args.iter().any(|a| a == "--host-room");
            let local = usize::from(!host);
            let mut link = online::room_link(&room.signal, &format!("ok-{namespace}-{}?next=2", room.code), if host { "P1" } else { "P2" }, 1, host);
            link.assets = format!("{namespace}-v1-{seed:016x}");
            let status = format!("Room {}   P{}   Waiting for P{}...", room.code, local + 1, 2 - local);
            let state = State::Waiting { link: Rc::new(RefCell::new(link)), since: Instant::now(), status, local };
            return Ok(Some(Self { state, seed, rewinds: 0, peer: true }));
        }
        let sync = args.iter().any(|a| a == "--net-synctest");
        let udp = args.iter().any(|a| matches!(a.as_str(), "--net-peer" | "--net-local" | "--net-player"));
        ensure!(sync != udp, "choose --net-synctest N or --net-local PORT --net-peer ADDRESS:PORT --net-player 0|1");
        ensure!(sync || arg(args, "--net-player").is_some(), "both peers must specify --net-player 0 or 1");
        let session = NetPlay::from_args(args)?.context("incomplete network arguments")?;
        Ok(Some(Self { state: State::Playing(Box::new(session)), seed, rewinds: 0, peer: udp }))
    }

    // Freeze the simulation until the shared link accepts the other build, lineup
    // and pack fingerprints. Only then can GGRS snapshot the room's seat order.
    fn connect(&mut self) -> Result<()> {
        let State::Waiting { link, since, local, .. } = &self.state else { return Ok(()) };
        ensure!(since.elapsed().as_secs() < 60, "Room timed out. Check the server, room code, host and lineup.");
        let mut room = link.borrow_mut();
        for (token, msg) in room.take() {
            match msg {
                LobbyMsg::Refused(reason) => bail!("{reason}. Check the fighters, outfits, stage, rules and packs."),
                LobbyMsg::Hello { host, locals, .. } => {
                    ensure!(host != room.host && locals == 1, "Choose one host and one guest");
                    room.seats = if room.host { vec![room.token, token] } else { vec![token, room.token] };
                    drop(room);
                    let socket = LinkSocket::open(link.clone(), 1);
                    let mut players = [None, None];
                    players[1 - *local] = Some(NetAddr::Seat((1 - *local) as u8));
                    self.state = State::Playing(Box::new(NetPlay::p2p(socket, &players)?));
                    return Ok(());
                }
                _ => {}
            }
        }
        if let Some(e) = &room.failed {
            bail!("Could not join room: {e}");
        }
        Ok(())
    }

    pub fn step(&mut self, game: &mut G, pads: [Pad; 2]) -> Result<bool> {
        self.step_recorded(game, pads, |_, _| {})
    }
    /// Predicted steps may roll back. Wait this many frames before announcing a result.
    pub fn pending(&self) -> usize {
        match &self.state {
            State::Playing(s) => (s.frame() - s.committed()).max(0) as usize,
            State::Waiting { .. } => 0,
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn committed(&self) -> i32 {
        match &self.state {
            State::Playing(s) => s.committed(),
            State::Waiting { .. } => 0,
        }
    }
    pub fn step_recorded(&mut self, game: &mut G, pads: [Pad; 2], mut record: impl FnMut(i32, [Pad; 2])) -> Result<bool> {
        self.connect()?;
        let State::Playing(session) = &mut self.state else { return Ok(false) };
        let local = session.local[0];
        let requests = session.tick(if self.peer { &pads[local..=local] } else { &pads });
        let status = &session.status;
        ensure!(session.gone.is_none(), "peer disconnected, {status}");
        ensure!(!status.starts_with("DESYNC") && !status.starts_with("SYNC TEST FAILED"), "{status}. Check game versions, fighter packs, lineup, stage and rules");
        let seed = self.seed;
        let (n, fresh) = driver::apply_indexed(
            session,
            game,
            requests,
            |g| (Rc::new(g.checkpoint()), g.checksum(seed)),
            |g, state| {
                g.rewind(&state);
                true
            },
            &mut |g, input, frame| {
                let pads = [input[0], input[1]];
                record(frame, pads);
                g.step_pads(pads)
            },
        );
        self.rewinds += n.saturating_sub(usize::from(fresh)) as u64;
        Ok(fresh)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn report(&self, game: &G) -> serde_json::Value {
        let State::Playing(session) = &self.state else { return serde_json::json!({"status":"waiting"}) };
        serde_json::json!({"frame":session.frame(),"checksum":format!("{:016x}",game.checksum(self.seed)),"resimulated":self.rewinds,"status":session.status})
    }
    pub fn draw(&self, ctx: &egui::Context) {
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("versus_net")));
        let at = ctx.content_rect().center_bottom() - egui::vec2(0., 6.);
        let status = match &self.state {
            State::Waiting { status, .. } => status,
            State::Playing(session) => &session.status,
        };
        let font = egui::FontId::proportional(15.);
        p.text(at + egui::vec2(1., 1.), egui::Align2::CENTER_BOTTOM, status, font.clone(), egui::Color32::BLACK);
        p.text(at, egui::Align2::CENTER_BOTTOM, status, font, egui::Color32::WHITE);
    }
}
