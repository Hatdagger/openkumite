//! The Tekken 3 EMBU supplies the timing and choreography. Map by shot
//! rather than by model number so all three scripted casts work, including
//! cuts where one of the original actors returns in a different role.
use super::retarget::Rig;
use crate::{tekken::embu::EmbuScene, virtua_fighter::vf4};
use anyhow::{ensure, Context, Result};
use glam::Mat4;
use std::{collections::HashMap, path::Path};

/// Performers in order of appearance. The paired shots use separate bodies.
pub const CAST: [&str; 16] = [
    "SAR", // opening high kicks
    "JEF", "JAK", // power punch and Jeet Kune Do
    "MUE", // second kick sequence
    "BLK", "JDK", // Nina's takedown and its partner
    "PAI", "KAG", // Xiaoyu and Yoshimitsu
    "LAU", "LIO", "SHN", // alternating forms and the drunken flourish
    "DUR", "BOZ", // electric strikes and acrobatics
    "WOL", "AOI", // the wrestling pair
    "AKI", // final kata
];
const ROLES: [usize; 22] = [0, 0, 0, 1, 2, 3, 3, 4, 5, 6, 6, 7, 8, 9, 10, 11, 12, 12, 13, 14, 15, 15];

// Retain the 0..0x200 blend across consecutive clips by the same actor.
// Quantize only the displayed VF4 mesh, from closed (0) to open (7).
#[derive(Clone, Copy, Default)]
struct Hand {
    open: u32,
    goal: u32,
    speed: u32,
}

impl Hand {
    fn advance(&mut self) -> usize {
        if self.open < self.goal {
            self.open = (self.open + self.speed).min(self.goal);
        } else {
            self.open = self.open.saturating_sub(self.speed).max(self.goal);
        }
        ((self.open * 7 + 0x100) / 0x200) as usize
    }
}

#[derive(Default)]
struct Hands {
    sides: [Hand; 2],
    last: Option<i32>,
}

impl Hands {
    fn step(&mut self, tick: i32, ops: impl Iterator<Item = (u32, u32)>) -> [usize; 2] {
        if self.last != Some(tick - 1) {
            self.sides = Default::default();
        }
        self.last = Some(tick);
        // A drives the right wrist and B the left. The unqualified
        // properties set both targets on the same script tick.
        for (op, arg) in ops {
            let fingers = match op {
                0x0e | 0x0f => &mut self.sides[..],
                0x1e | 0x1f => &mut self.sides[1..],
                0x2e | 0x2f => &mut self.sides[..1],
                _ => continue,
            };
            for side in fingers {
                side.goal = if op & 1 == 0 { 0x200 } else { 0 };
                side.speed = 0x200 / (arg.min(255) + 1);
            }
        }
        self.sides.each_mut().map(Hand::advance)
    }
}

struct Performer {
    costume: vf4::data::Costume,
    rig: Rig,
    hands: Hands,
    secondary: vf4::secondary::State,
}

pub struct Cast {
    originals: HashMap<usize, Rig>,
    performers: Vec<Performer>,
    shown: [Option<Appearance>; 2],
}
pub struct Appearance {
    pub actor: usize,
    pub pose: Vec<Mat4>,
    pub hands: [usize; 2],
}

impl Cast {
    pub fn load(scene: &EmbuScene, root: &Path) -> Result<Self> {
        let manifest = vf4::manifest(root)?;
        let collision: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("gameplay/collision.json"))?)?;
        let fighters = manifest["fighters"].as_array().context("missing VF4 fighters")?;
        let mut performers = Vec::new();
        for code in CAST {
            let fighter = fighters.iter().find(|f| f["dir"] == code).with_context(|| format!("missing VF4 performer {code}"))?;
            let id = fighter["char_id"].as_u64().context("missing VF4 fighter id")? as usize;
            let costume = vf4::data::Costume::read(root, &fighter["costumes"][0], id, &collision)?;
            let rig = Rig::vf4(&costume.joints);
            ensure!(rig.legs().is_some(), "incomplete VF4 rig for {code}");
            performers.push(Performer { costume, rig, hands: Default::default(), secondary: Default::default() });
        }
        let originals = scene.characters.iter().map(|(&m, ch)| (m, Rig::character(ch, None))).collect();
        let v = &scene.data.variants[scene.variant];
        let mut models = v.initial_models;
        for &[_, cmd, a, _, _] in &v.script {
            if matches!(cmd, 0 | 1) {
                models[cmd as usize] = a as usize;
            }
            if matches!(cmd, 2 | 3) {
                let mv = a.checked_sub(scene.data.alias_base).context("invalid EMBU motion")? as usize;
                let ch = scene.characters.get(&models[cmd as usize - 2]).context("missing Tekken 3 EMBU actor")?;
                ensure!(mv < ROLES.len() && ch.clip(&format!("embu_{mv:03}")).is_some(), "missing Tekken 3 EMBU clip {mv}");
            }
        }
        Ok(Self { originals, performers, shown: [None, None] })
    }
    pub fn costumes(&self) -> impl Iterator<Item = &vf4::data::Costume> {
        self.performers.iter().map(|p| &p.costume)
    }
    pub fn shown(&self) -> impl Iterator<Item = &Appearance> {
        self.shown.iter().flatten()
    }
    pub fn step(&mut self, scene: &EmbuScene) {
        self.shown = std::array::from_fn(|slot| {
            let (mv, frame) = scene.motion(slot)?;
            let actor = *ROLES.get(mv)?;
            let p = &mut self.performers[actor];
            let source = self.originals.get(&scene.models[slot])?;
            let (mut sampled, place) = scene.pose(slot)?;
            for m in &mut sampled {
                *m = place * *m;
            }
            let mut pose = p.rig.tekken3_to_vf4(source, &sampled);
            if pose.is_empty() {
                return None;
            }
            // Retain the source jump height and ground contacts with the
            // receiving body's own leg lengths. Leave the horizontal
            // anchors untouched for throws and other paired shots.
            let low = |rig: &Rig, pose: &[Mat4]| {
                let legs = rig.legs()?;
                Some(legs.iter().map(|l| pose[l[2]].w_axis.y).fold(f32::INFINITY, f32::min))
            };
            if let (Some(before), Some(after)) = (low(source, &sampled), low(&p.rig, &pose)) {
                let contact = (1. - (before - 0.15) / 0.18).clamp(0., 1.);
                let delta = (before - after).clamp(-0.28, 0.28) * contact;
                for m in &mut pose {
                    m.w_axis.y += delta;
                }
            }
            p.secondary.step(&p.costume.secondary, &pose, 0., scene.frame() as u64);
            p.secondary.apply(&p.costume.secondary, &mut pose);
            let m = scene.data.moveset.as_ref()?.moves.get(mv)?;
            let ops = m.properties.iter().flatten().filter(|p| p.frame == frame + 1).map(|p| (p.op, p.arg));
            let hands = p.hands.step(scene.frame(), ops);
            Some(Appearance { actor, pose, hands })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_blend_survives_a_clip_boundary_and_resets_on_rewind() {
        let mut hands = Hands::default();
        assert_eq!(hands.step(248, [(0x1e, 3)].into_iter()), [0, 2]);
        assert_eq!(hands.step(249, std::iter::empty()), [0, 4]);
        assert_eq!(hands.step(250, std::iter::empty()), [0, 5]);
        assert_eq!(hands.step(251, [(0x2e, 0)].into_iter()), [7, 7]);
        assert_eq!(hands.step(252, [(0x1f, 0)].into_iter()), [7, 0]);
        assert_eq!(hands.step(253, [(0x0f, 0)].into_iter()), [0, 0]);
        assert_eq!(hands.step(254, [(0x0e, 0)].into_iter()), [7, 7]);
        assert_eq!(hands.step(0, std::iter::empty()), [0, 0]);
    }

    #[test]
    fn the_complete_cast_has_distinct_roles_and_partners() {
        let distinct = CAST.iter().collect::<std::collections::HashSet<_>>();
        assert_eq!(distinct.len(), 16);
        for i in 0..CAST.len() {
            assert!(ROLES.contains(&i));
        }
        assert!(ROLES.iter().all(|&r| r < CAST.len()));
        for (a, b) in [(3, 4), (7, 8), (18, 19)] {
            assert_ne!(ROLES[a], ROLES[b]);
        }
    }

    #[test]
    #[ignore = "requires the Tekken 3 pack in OK_T3 and VF4 assets in OK_VF4"]
    fn every_shot_retargets_and_restarts() -> Result<()> {
        use crate::tekken::embu::{EmbuData, EmbuScene};
        let root = std::path::PathBuf::from(std::env::var_os("OK_VF4").context("OK_VF4")?);
        let assets = kumite_assets::Assets::new(std::path::PathBuf::from(std::env::var_os("OK_T3").context("OK_T3")?))?;
        let data = std::sync::Arc::new(EmbuData::load(&assets)?);
        for v in 0..data.variants.len() {
            let mut scene = EmbuScene::new(&assets, data.clone(), v)?;
            let mut cast = Cast::load(&scene, &root)?;
            let mut seen = [false; CAST.len()];
            let mut times = vec![];
            for pass in 0..2 {
                let mut tick = 0;
                while !scene.done {
                    scene.step();
                    cast.step(&scene);
                    let count = cast.shown().count();
                    assert_eq!(count, (0..2).filter(|&s| scene.motion(s).is_some()).count());
                    let mut used = [false; CAST.len()];
                    for (slot, shot) in cast.shown.iter().enumerate().filter_map(|(s, p)| p.as_ref().map(|p| (s, p))) {
                        // Finger direction and palm normal both matter.
                        // Matching only the wrist position misses roll.
                        let source = &scene.characters[&scene.models[slot]];
                        let (sample, place) = scene.pose(slot).context("missing source pose")?;
                        let costume = &cast.performers[shot.actor].costume;
                        for (src, to) in [("hand_A", "k_te_r"), ("hand_B", "k_te_l")] {
                            let a = source.nodes.iter().position(|n| n.name == src).context("missing Tekken wrist")?;
                            let b = costume.joints.iter().position(|j| j.name == to).context("missing VF4 wrist")?;
                            let expected = place * sample[a];
                            for axis in [glam::Vec3::X, glam::Vec3::Z] {
                                let dot = expected.transform_vector3(axis).normalize().dot(shot.pose[b].transform_vector3(axis).normalize());
                                assert!(dot > 0.999, "variant {v}, tick {tick}, {src} -> {to}, axis {axis}: {dot}");
                            }
                        }
                        assert!(!used[shot.actor]);
                        used[shot.actor] = true;
                        seen[shot.actor] = true;
                        assert!(shot.hands.iter().all(|&h| h <= 7));
                        match scene.frame() {
                            249 | 250 | 499 | 500 | 676 => assert_eq!(shot.hands, [7, 7]),
                            595 | 704 => assert_eq!(shot.hands, [0, 0]),
                            620 => assert_eq!(shot.hands, [0, 7]),
                            _ => {}
                        }
                        assert!(shot.pose.iter().all(|m| m.is_finite() && m.w_axis.truncate().length() < 25.));
                    }
                    let signature = (scene.models, scene.white, scene.events.clone(), used);
                    if pass == 0 {
                        times.push(signature);
                    } else {
                        assert_eq!(times[tick], signature);
                    }
                    tick += 1;
                }
                assert_eq!(tick, times.len());
                assert!(seen.iter().all(|&s| s));
                scene.rewind();
            }
        }
        Ok(())
    }
}
