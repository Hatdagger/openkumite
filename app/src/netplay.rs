//! The application's snapshot types. Session handling lives in kumite_net.
use kumite_game::tekken;
use kumite_game::tekken::bout::Bout;
pub mod console;
#[cfg(not(target_arch = "wasm32"))]
pub use kumite_net::driver::LossySocket;
pub use kumite_net::driver::{apply, NetAddr};
pub type NetPlay = kumite_net::driver::NetPlay<NetState>;

impl<G: NetGame> kumite_net::driver::Snapshot<G> for NetState {
    fn save(game: &G) -> Self {
        game.clone().wrap()
    }
    fn restore(self) -> Option<G> {
        G::unwrap(self)
    }
    fn checksum(game: &G) -> u64 {
        game.checksum()
    }
}
/// The complete simulation saved at each rollback frame, including the input tape.
#[derive(Clone)]
pub enum NetState {
    T4(Box<crate::t4net::State>),
    Bout(Box<Bout>),
    Tag(Box<tekken::tag::TagGame>),
    /// Force: the fight and the stage.
    Force(Box<ForceState>),
}

/// Force's rollback state: the fight and its stage logic.
#[derive(Clone)]
pub struct ForceState(pub Bout, pub tekken::force::ForceStage);

impl NetGame for ForceState {
    fn wrap(self) -> NetState {
        NetState::Force(Box::new(self))
    }
    fn unwrap(s: NetState) -> Option<Self> {
        if let NetState::Force(f) = s {
            Some(*f)
        } else {
            None
        }
    }
    fn checksum(&self) -> u64 {
        // (the stage's progress with the fight's)
        self.0.game.state_hash() ^ (self.1.cam_x as u64).rotate_left(17) ^ (self.1.score as u64).rotate_left(41) ^ (self.1.state as u64) << 56
    }
}

/// A match a rollback session runs: saved whole, checked by its hash.
pub trait NetGame: Clone {
    fn wrap(self) -> NetState;
    fn unwrap(s: NetState) -> Option<Self>;
    fn checksum(&self) -> u64;
}

impl NetGame for Bout {
    fn wrap(self) -> NetState {
        NetState::Bout(Box::new(self))
    }
    fn unwrap(s: NetState) -> Option<Self> {
        if let NetState::Bout(b) = s {
            Some(*b)
        } else {
            None
        }
    }
    fn checksum(&self) -> u64 {
        self.game.state_hash()
    }
}

impl NetGame for tekken::tag::TagGame {
    fn wrap(self) -> NetState {
        NetState::Tag(Box::new(self))
    }
    fn unwrap(s: NetState) -> Option<Self> {
        if let NetState::Tag(t) = s {
            Some(*t)
        } else {
            None
        }
    }
    fn checksum(&self) -> u64 {
        self.state_hash()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests: a failure stops them
    use super::*;
    use ggrs::GgrsRequest;
    use kumite_net::{INPUT_DELAY, MAX_PREDICTION};
    use kumite_sim::input::Pad;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// Every computer's packets on the way: when each arrives (a tick), from whom, to whom.
    type Wire = Rc<RefCell<Vec<(u32, u8, u8, ggrs::Message)>>>;

    /// An in-process socket: each packet takes 2 to 7 ticks (jittered: they overtake each other).
    struct Pipe {
        me: u8,
        wire: Wire,
        now: Rc<Cell<u32>>,
        rng: u32,
    }

    impl ggrs::NonBlockingSocket<NetAddr> for Pipe {
        fn send_to(&mut self, msg: &ggrs::Message, addr: &NetAddr) {
            if let NetAddr::Seat(to) = *addr {
                self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                self.wire.borrow_mut().push((self.now.get() + 2 + (self.rng >> 24) % 6, self.me, to, msg.clone()));
            }
        }
        fn receive_all_messages(&mut self) -> Vec<(NetAddr, ggrs::Message)> {
            let (me, now) = (self.me, self.now.get());
            let mut wire = self.wire.borrow_mut();
            let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut *wire).into_iter().partition(|m| m.2 == me && m.0 <= now);
            *wire = later;
            due.into_iter().map(|m| (NetAddr::Seat(m.1), m.3)).collect()
        }
    }

    /// A player's pad at a tick: a new random one every 7 ticks (the others' predictions miss: rollbacks).
    fn pad(player: usize, tick: u32) -> Pad {
        let mut x = (tick / 7).wrapping_mul(0x9E37_79B9) ^ (player as u32 + 1).wrapping_mul(0x85EB_CA6B);
        x ^= x >> 15;
        x = x.wrapping_mul(0x2C1B_3C6D);
        x ^= x >> 13;
        let b = |k: u32| x >> k & 1 != 0;
        Pad { up: b(3) && b(4), down: b(5) && b(6), left: b(7), right: b(8) && !b(7), buttons: (x >> 9) as u8 & 0x1F, start: false }
    }

    /// `game` played over `n` computers (one player each) on the in-process sockets: each computer's checksum of
    /// every frame (as last simulated, after its rollbacks) up to `frames`, and the rollbacks made.
    pub(crate) fn play<G: NetGame>(game: G, n: usize, frames: usize, step: &dyn Fn(&mut G, &[Pad])) -> (Vec<Vec<u64>>, usize) {
        let (wire, now): (Wire, Rc<Cell<u32>>) = Default::default();
        let mut peers: Vec<(NetPlay, G, Vec<u64>)> = (0..n)
            .map(|me| {
                let players: Vec<Option<NetAddr>> = (0..n).map(|p| (p != me).then_some(NetAddr::Seat(p as u8))).collect();
                let pipe = Pipe { me: me as u8, wire: wire.clone(), now: now.clone(), rng: me as u32 + 1 };
                let mut net = NetPlay::p2p(pipe, &players).unwrap();
                net.peers_loading = false;
                (net, game.clone(), Vec::new())
            })
            .collect();
        let mut rollbacks = 0;
        for tick in 0..frames as u32 * 4 {
            now.set(tick);
            for (me, (net, g, sums)) in peers.iter_mut().enumerate() {
                for r in net.tick(&[pad(me, tick)]) {
                    let advance = matches!(r, GgrsRequest::AdvanceFrame { .. });
                    rollbacks += usize::from(matches!(r, GgrsRequest::LoadGameState { .. }));
                    apply(net, g, vec![r], &mut |g, pads| step(g, pads));
                    if advance {
                        let f = net.frame() as usize;
                        sums.resize(sums.len().max(f), 0);
                        sums[f - 1] = g.checksum();
                    }
                }
                assert!(net.gone.is_none() && !net.status.starts_with("DESYNC"), "computer {me}: {}", net.status);
            }
            if peers.iter().all(|p| p.2.len() >= frames + MAX_PREDICTION + INPUT_DELAY) {
                break;
            }
        }
        (peers.into_iter().map(|p| p.2).collect(), rollbacks)
    }

    /// Every computer saw the same match: the checksums of its first `frames` frames alike, after the rollbacks.
    pub(crate) fn same_everywhere(sums: &[Vec<u64>], rollbacks: usize, frames: usize) {
        assert!(sums.iter().all(|s| s.len() >= frames), "frames played: {:?}", sums.iter().map(Vec::len).collect::<Vec<_>>());
        assert!(rollbacks > 100, "rollbacks: {rollbacks}");
        for (k, s) in sums.iter().enumerate().skip(1) {
            if let Some(f) = (0..frames).find(|&f| s[f] != sums[0][f]) {
                panic!("computer {k} differs from the first at frame {f}");
            }
        }
        println!("{frames} frames alike on {} computers, {rollbacks} rollbacks", sums.len());
    }

    fn ttt_assets() -> Option<kumite_assets::Assets> {
        let Some(root) = std::env::var_os("OK_TTT_ASSETS") else {
            eprintln!("skipped: OK_TTT_ASSETS (a Tekken Tag assets/ folder) is not set");
            return None;
        };
        Some(kumite_assets::Assets::new(std::path::Path::new(&root)).unwrap())
    }

    /// Paul's, Lei's, Xiaoyu's and Jin's first models.
    const TTT_MODELS: [usize; 4] = [345, 372, 432, 351];

    /// Tekken Tag's VS BATTLE online: two pairs, two computers, a jittered latency: the same match on both, frame
    /// by frame, through the rollbacks.
    #[test]
    fn a_tekken_tag_battle_online_is_the_same_on_both_computers() {
        let Some(a) = ttt_assets() else { return };
        let [p1, p2, b1, b2] = TTT_MODELS;
        let mut g = tekken::Game::load(&a, [p1, p2]).unwrap();
        g.start_tag([tekken::Actor::load(&a, b1).unwrap(), tekken::Actor::load(&a, b2).unwrap()]);
        let bout = Bout::new(g, tekken::ai_data(&a).unwrap(), 2, true);
        let (sums, rollbacks) = play(bout, 2, 1500, &|b, p| b.step([p[0], p[1]]));
        same_everywhere(&sums, rollbacks, 1500);
    }

    /// Tekken Tag's game root with the Tekken 3 slice (its extras: Ball, Force) installed from both games' data, as
    /// `kumite_game`'s crossover tests do; needs OPENKUMITE_ASSETS too.
    pub(crate) fn ttt_slice_assets() -> Option<kumite_assets::Assets> {
        let (Some(t3), Some(ttt)) = (std::env::var_os("OPENKUMITE_ASSETS"), std::env::var_os("OK_TTT_ASSETS")) else {
            eprintln!("skipped: OPENKUMITE_ASSETS or OK_TTT_ASSETS unset");
            return None;
        };
        use ok_converter_common::io::StdFs;
        static EXTRAS: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
        let extras = EXTRAS.get_or_init(|| {
            let dir = std::env::temp_dir().join("openkumite_netplay_extras");
            kumite_packs::install_ttt(&StdFs(ttt.clone().into()), &StdFs(t3.into()), &StdFs(dir.clone()), &|l| eprintln!("{l}")).unwrap();
            dir
        });
        kumite_fs::set_layers(std::path::Path::new(&ttt), vec![extras.clone()]);
        Some(kumite_assets::Assets::new(std::path::Path::new(&ttt)).unwrap())
    }

    /// TEKKEN BALL online in Tekken Tag (the slice's ball.json, as the app sets it up): Paul against Jin, two
    /// computers.
    #[test]
    fn a_tekken_tag_ball_match_online_is_the_same_on_both_computers() {
        let Some(a) = ttt_slice_assets() else { return };
        let mut g = tekken::Game::load(&a, [TTT_MODELS[0], TTT_MODELS[3]]).unwrap();
        g.load_camera(&a.root.join("gamedata/ball_camera.json")).unwrap();
        g.ball = Some(tekken::BallSetup { data: std::sync::Arc::new(a.gamedata("ball.json").unwrap()), kind: 0, server: 0, rounds: 0 });
        g.round_frames = u32::MAX / 2;
        (g.ko_collapse, g.fight.ko_collapse) = (false, false);
        let bout = Bout::new(g, tekken::ai_data(&a).unwrap(), 2, false);
        let (sums, rollbacks) = play(bout, 2, 1500, &|b, p| b.step([p[0], p[1]]));
        same_everywhere(&sums, rollbacks, 1500);
    }

    /// Tekken 3's TEKKEN BALL online: Gon against Jin, two computers.
    #[test]
    fn a_tekken_3_ball_match_online_is_the_same_on_both_computers() {
        let Ok(a) = kumite_assets::Assets::new(crate::test_assets()) else {
            eprintln!("skipped: no Tekken 3 assets");
            return;
        };
        let mut g = tekken::Game::load(&a, [239, 143]).unwrap();
        g.ball = Some(tekken::BallSetup { data: std::sync::Arc::new(a.gamedata("ball.json").unwrap()), kind: 0, server: 1, rounds: 0 });
        g.round_frames = u32::MAX / 2;
        let bout = Bout::new(g, tekken::ai_data(&a).unwrap(), 2, false);
        let (sums, rollbacks) = play(bout, 2, 1500, &|b, p| b.step([p[0], p[1]]));
        same_everywhere(&sums, rollbacks, 1500);
    }

    /// Force online, stage 1 of `a`'s force.json: 1P (`models[0]`, selections `stride` a character) with the fight
    /// and the stage in the rollback, as the app's Force online; the co-op players (`models[1..]`: 2P, 3P, 4P) each
    /// on a computer of their own, every computer's pad the partner's (or 3P's, 4P's).
    fn force_online(a: &kumite_assets::Assets, models: &[usize], stride: usize, computers: usize) {
        use kumite_game::tekken::force::{ForceData, ForceEvent, ForceStage};
        let data: std::sync::Arc<ForceData> = std::sync::Arc::new(a.gamedata("force.json").unwrap());
        let roster: serde_json::Value = a.gamedata("roster.json").unwrap();
        let soldier = |k: usize| {
            let sel = data.soldier_selection_base + data.soldier_costumes[0][k].min(3);
            let e = roster["selections"]["entries"].as_array().unwrap().iter().find(|e| e["selection"] == sel).unwrap();
            e["model_record"].as_u64().unwrap() as usize
        };
        let soldiers = [0, 1].map(|k| tekken::Actor::load(a, soldier(k)).unwrap());
        let mut g = tekken::Game::load(a, [models[0], soldier(0)]).unwrap();
        g.round_frames = tekken::force::CLOCK;
        (g.ko_collapse, g.fight.ko_collapse) = (false, false);
        let mut b = Bout::new(g, tekken::ai_data(a).unwrap(), 1, false);
        b.force = true;
        b.set_cpu(1, Some((1, data.ai_level(0))));
        b.extra_cpu = Some(kumite_sim::ai::Ai::new(1, data.ai_level(0), 1));
        let body = b.game.fight.fighters[0].character.unwrap_or(0).max(0) as usize;
        let mut st = ForceStage::new(data.clone(), 0, soldiers, body * stride, body, 0, 0, 0, 0);
        st.setup(&mut b.game);
        // (the players join as the app's do: 2P, the soldiers' places widened, then 3P and 4P)
        if let Some(&m) = models.get(1) {
            b.game.join_partner(&tekken::Actor::load(a, m).unwrap());
            st.widen(&mut b.game);
            let n = b.game.fight.more.len();
            b.more_cpu = (4..4 + n).map(|k| (!kumite_sim::Fight::is_player(k)).then(|| kumite_sim::ai::Ai::new(1, data.ai_level(0), 1))).collect();
            b.more_human = vec![None; n];
        }
        for (p, &m) in models.iter().enumerate().skip(2) {
            b.game.join_player(p, &tekken::Actor::load(a, m).unwrap());
        }
        assert_eq!(b.game.players().len(), models.len());
        let (sums, rollbacks) = play(ForceState(b, st), computers, 1500, &|s, p| {
            s.0.partner_pad = p[1];
            for k in 0..2 {
                if let (Some(slot), Some(&pad)) = (s.0.more_human.get_mut(k), p.get(2 + k)) {
                    *slot = Some(pad);
                }
            }
            s.0.step([p[0], Pad::default()]);
            let fighting = s.0.phase == tekken::bout::Phase::Fight;
            let won = matches!(s.0.phase, tekken::bout::Phase::RoundOver { winner: Some(0) } | tekken::bout::Phase::MatchOver { winner: Some(0) });
            s.1.step(&mut s.0.game, fighting, won);
            // (stage 1's first area: no boss to load)
            if std::mem::take(&mut s.1.events).iter().any(|e| matches!(e, ForceEvent::Swapped)) {
                s.0.swap_cpus();
            }
        });
        same_everywhere(&sums, rollbacks, 1500);
    }

    /// TEKKEN FORCE online in Tekken Tag (the slice's force.json, stage 1): Lei with the fight and the stage in the
    /// rollback, as the app's Force online; 1P's computer plays him, the other's pad the partner's.
    #[test]
    fn a_tekken_tag_force_stage_online_is_the_same_on_both_computers() {
        let Some(a) = ttt_slice_assets() else { return };
        force_online(&a, &[TTT_MODELS[1]], 8, 2);
    }

    /// TEKKEN FORCE's co-op of four in Tekken Tag: Lei, Paul, Xiaoyu and Jin on four computers.
    #[test]
    fn a_tekken_tag_force_co_op_of_four_online_is_the_same_on_every_computer() {
        let Some(a) = ttt_slice_assets() else { return };
        let [p, l, x, j] = TTT_MODELS;
        force_online(&a, &[l, p, x, j], 8, 4);
    }

    /// Tekken Force's co-op of four in Tekken 3: Paul, Law, King and Xiaoyu on four computers.
    #[test]
    fn a_tekken_3_force_co_op_of_four_online_is_the_same_on_every_computer() {
        let root = crate::test_assets();
        let Ok(a) = kumite_assets::Assets::new(&root) else {
            eprintln!("skipped: no Tekken 3 assets");
            return;
        };
        force_online(&a, &[71, 79, 95, 127], 4, 4);
    }

    /// TAG BRAWL online in Tekken Tag: four fighters, four computers, two on two.
    #[test]
    fn a_tekken_tag_brawl_online_is_the_same_on_every_computer() {
        let Some(a) = ttt_assets() else { return };
        let slots = TTT_MODELS.map(|record| tekken::tag::Slot { record, cpu: None });
        let mut g = tekken::tag::TagGame::load(&a, slots, vec![0, 0, 1, 1], tekken::ai_data(&a).unwrap(), 2).unwrap();
        g.set_arena(1);
        let (sums, rollbacks) = play(g, 4, 1200, &|g, p| g.step(std::array::from_fn(|k| p[k])));
        same_everywhere(&sums, rollbacks, 1200);
    }
}
