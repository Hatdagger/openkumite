//! The game owns simulation and checkpoints. GGRS owns pad order and the
//! prediction window. Only a new display frame may advance audio and effects.
use super::*;
use kumite_game::crossover::Checkpoint;
use kumite_net::driver::{self, NetPlay};
use std::rc::Rc;

pub(super) struct Network {
    session: NetPlay<Rc<Checkpoint>>,
    seed: u64,
    rewinds: u64,
    pub peer: bool,
}
impl Network {
    pub fn load(args: &[String], root: &Path, lineup: &Lineup, game: &Match, ai: [bool; 2]) -> Result<Option<Self>> {
        if !args.iter().any(|a| a.starts_with("--net-")) {
            return Ok(None);
        }
        let sync = args.iter().any(|a| a == "--net-synctest");
        let udp = args.iter().any(|a| matches!(a.as_str(), "--net-peer" | "--net-local" | "--net-player"));
        ensure!(sync != udp, "choose --net-synctest N or --net-local PORT --net-peer ADDRESS:PORT --net-player 0|1");
        ensure!(!ai.contains(&true), "network matches require two human players. Remove --ai");
        ensure!(sync || arg(args, "--net-player").is_some(), "both peers must specify --net-player 0 or 1");
        let session = NetPlay::from_args(args)?.context("incomplete cross-fight network arguments")?;
        let seed = fingerprint(root, lineup, game)?;
        Ok(Some(Self { session, seed, rewinds: 0, peer: udp }))
    }
    pub fn step(&mut self, game: &mut Match, pads: [Pad; 2]) -> Result<bool> {
        let local = self.session.local[0];
        let requests = self.session.tick(if self.peer { &pads[local..=local] } else { &pads });
        let status = &self.session.status;
        ensure!(self.session.gone.is_none(), "peer disconnected, {status}");
        ensure!(!status.starts_with("DESYNC") && !status.starts_with("SYNC TEST FAILED"), "{status}. Check game versions, fighter packs, lineup, stage and rules");
        let seed = self.seed;
        let (n, fresh) = driver::apply_with(
            &mut self.session,
            game,
            requests,
            |g| (Rc::new(g.checkpoint()), g.checksum(seed)),
            |g, state| {
                g.rewind(&state);
                true
            },
            &mut |g, input| g.step_pads([input[0], input[1]]),
        );
        self.rewinds += n.saturating_sub(usize::from(fresh)) as u64;
        Ok(fresh)
    }
    pub fn report(&self, game: &Match) -> serde_json::Value {
        serde_json::json!({"frame":self.session.frame(),"checksum":format!("{:016x}",game.checksum(self.seed)),"resimulated":self.rewinds,"status":self.session.status})
    }
    pub fn draw(&self, ctx: &egui::Context) {
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("cross_net")));
        let at = ctx.content_rect().center_bottom() - egui::vec2(0., 6.);
        let status = &self.session.status;
        let font = egui::FontId::proportional(15.);
        p.text(at + egui::vec2(1., 1.), egui::Align2::CENTER_BOTTOM, status, font.clone(), egui::Color32::BLACK);
        p.text(at, egui::Align2::CENTER_BOTTOM, status, font, egui::Color32::WHITE);
    }
}

// Exclude local paths, music, HUD, controls, display options and player number.
fn fingerprint(root: &Path, lineup: &Lineup, game: &Match) -> Result<u64> {
    let mut key =
        format!("cross-v1|{}|{:?}|{:?}|{:?}|{:?}|{}|{}|{:?}", env!("CARGO_PKG_VERSION"), lineup.players[0], lineup.players[1], lineup.stage, game.spawn, game.rounds, game.round_frames, game.phase);
    for part in lineup.packs() {
        let path = root.join("packs").join(part.kind()).join("manifest.json");
        if path.is_file() {
            let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
            for value in [&manifest["format"], &manifest["source"]["disc"], &manifest["content_id"], &manifest["fingerprint"]] {
                key.push('|');
                key.push_str(&value.to_string());
            }
        }
    }
    Ok(key.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3)))
}
