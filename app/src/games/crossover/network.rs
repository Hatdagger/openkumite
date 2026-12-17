//! Cross-fight fingerprints and rollback hooks.
use super::super::versus::{Network as Duel, Rollback};
use super::*;
use kumite_game::crossover::Checkpoint;
pub(super) type Network = Duel<Match>;

impl Rollback for Match {
    type State = Checkpoint;
    fn checkpoint(&self) -> Checkpoint {
        Match::checkpoint(self)
    }
    fn rewind(&mut self, saved: &Checkpoint) {
        Match::rewind(self, saved)
    }
    fn checksum(&self, seed: u64) -> u64 {
        Match::checksum(self, seed)
    }
    fn step_pads(&mut self, pads: [Pad; 2]) {
        Match::step_pads(self, pads)
    }
}
impl Duel<Match> {
    pub(super) fn load(args: &[String], root: &Path, lineup: &Lineup, game: &Match, ai: [bool; 2]) -> Result<Option<Self>> {
        Self::open(args, "cross", || {
            ensure!(!ai.contains(&true), "network matches require two human players. Remove --ai");
            fingerprint(root, lineup, game)
        })
    }
}
// Exclude local paths, music, HUD, controls, display options and player number.
fn fingerprint(root: &Path, lineup: &Lineup, game: &Match) -> Result<u64> {
    let mut key = format!(
        "cross-v1-rig2|{}|{:?}|{:?}|{:?}|{:?}|{}|{}|{:?}",
        env!("CARGO_PKG_VERSION"),
        lineup.players[0],
        lineup.players[1],
        lineup.stage,
        game.spawn,
        game.rounds,
        game.round_frames,
        game.phase
    );
    // Refuse older guests whose hit pass ignores moving Tekken attack objects.
    // A size mismatch also changes attack volumes, displacement and throw contacts.
    for f in &game.fighters {
        match f {
            Fighter::Tekken(_, _) => key.push_str("|tekken-objects=1"),
            Fighter::Tekken4(t) => key.push_str(&format!("|t4-scale={}", t.crossover_scale().to_bits())),
            Fighter::Psx(_) => key.push_str(&format!("|psx-scale={}", kumite_game::crossover::psx::SCENE_SCALE.to_bits())),
            _ => {}
        }
    }
    for part in lineup.packs() {
        if part == kumite_catalog::Part::Sc2 {
            let mut fighters = Vec::new();
            let mut styles = std::collections::BTreeSet::new();
            for f in &game.fighters {
                if let Fighter::Soul(guest) = f {
                    fighters.push(guest.actor.slot);
                    styles.insert(guest.actor.style.owner);
                }
            }
            let stage = (lineup.stage.title == Title::Sc2).then(|| lineup.stage.name.parse()).transpose()?;
            let pack = load::assets(root, Title::Sc2);
            let digest = sc2::network::assets_hash(&pack, "cross-sc2-v1", stage, &fighters, styles)?;
            key.push_str(&format!("|sc2={digest:016x}"));
        }
        if part == kumite_catalog::Part::Br3 {
            // Older guests keep stale guard and impact flags after recovery.
            key.push_str("|br3-contact=2");
        }
        let pack = root.join("packs").join(part.kind());
        let mut path = pack.join("manifest.json");
        if part == kumite_catalog::Part::T3 && !kumite_fs::exists(&path) {
            path = root.join("manifest.json");
        }
        if kumite_fs::exists(&path) {
            let manifest: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&path)?)?;
            let fingerprint = if part == kumite_catalog::Part::Doa2 { serde_json::Value::from(doa2_fingerprint(&pack.join("assets"), lineup)?) } else { manifest["fingerprint"].clone() };
            for value in [&manifest["format"], &manifest["game"], &manifest["source"]["disc"], &manifest["content_id"], &fingerprint] {
                key.push('|');
                key.push_str(&value.to_string());
            }
        }
    }
    Ok(key.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3)))
}

// DOA2's pack fingerprint includes platform-dependent audio and render meshes.
// Compare the actual move, motion and stage data used by this match instead.
fn doa2_fingerprint(root: &Path, lineup: &Lineup) -> Result<u64> {
    let mut hash = 0xcbf29ce484222325u64;
    let mut add = |file: &str| -> Result<Vec<u8>> {
        let bytes = kumite_fs::read(&root.join(file))?;
        for b in file.bytes().chain(bytes.iter().copied()) {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
        Ok(bytes)
    };
    if let Some(choice) = lineup.players.iter().find(|c| c.title == Title::Doa2) {
        let who = choice.name.split(':').next().unwrap_or_default();
        let (fighter, ..) = doa2play::ROSTER.iter().find(|r| norm(r.0) == norm(who) || norm(r.3) == norm(who)).context("unknown DOA2 fighter")?;
        let motions: serde_json::Value = serde_json::from_slice(&add("motion/index.json")?)?;
        for name in ["common", *fighter] {
            add(&format!("gameplay/{name}.json"))?;
            let motion = motions[name].as_str().context("missing DOA2 motion")?;
            ensure!(motion.ends_with(".mot") && !motion.contains(['/', '\\']), "invalid motion file");
            add(&format!("motion/{motion}"))?;
        }
    }
    if lineup.stage.title == Title::Doa2 {
        let stages: serde_json::Value = serde_json::from_slice(&add("stage_data/index.json")?)?;
        let key = format!("stage{}", lineup.stage.name.strip_prefix("stage").unwrap_or(&lineup.stage.name));
        let file = stages[&key]["file"].as_str().context("missing DOA2 arena")?;
        ensure!(file.ends_with(".bin") && !file.contains(['/', '\\']), "invalid stage file");
        add(&format!("stage_data/{file}"))?;
    }
    Ok(hash)
}
