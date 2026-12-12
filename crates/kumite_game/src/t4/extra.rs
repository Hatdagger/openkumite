//! Tekken Tag Tournament's fighters in Tekken 4 (EXTRA FIGHTERS, OpenKumite's own, as Tekken 3 takes in Tekken 2's): a
//! side played by its TTT fighter, by its own moves through [`crate::Game`]'s crossover driver, under Tekken 4's rounds,
//! camera, walls and floors. The T4 fight's side stands in for it ([`kumite_sim::t4::Fight::extra_step`]: where it
//! stands, its health, down or up), so the round's flow, the cameras, the CPU and the HUD read it as a T4 fighter; blows
//! cross by the crossover's contacts (docs/crossover.md), each fighter reacting by its own game's reactions.
use super::*;
use kumite_sim::crossover::{contacts, View};

/// TTT's fighters in Tekken 4's units: the median, over the 14 fighters both games have, of T4's standing head-to-ankle
/// span over TTT's (TTT 0.972 of T4; TTT's stand at their profile heights, docs/crossover.md "Fighter size").
pub const TTT_SCALE: f32 = 1.0293;

/// A fighter id from this on is Tekken Tag Tournament's model record `id - TTT` (the select's [`T4Fight::load`]).
pub const TTT: usize = 10_000;

/// A side's TTT fighter.
pub struct Extra {
    pub game: crate::Game,
    /// Its name as the result's "<NAME> WINS" writes it (the T4 roster's short names have none for it).
    pub name: String,
    /// Its frames as the fight's history keeps the T4 ones (the replay's).
    history: VecDeque<crate::Snapshot>,
    /// A round move under way (intro, win, lose): its frames left.
    busy: u32,
    /// This frame's blows it gave or took, as its own game's sound player takes them (it is actor 0, the other 1), and
    /// that player's state.
    pub hits: Vec<kumite_sim::HitEvent>,
    pub sound: crate::sound::SoundState,
    /// Its own game's CPU when the CPU plays the side (its data, its state and random numbers, a round's setup due).
    ai: Option<Arc<kumite_sim::ai::AiData>>,
    cpu: Option<(kumite_sim::ai::Ai, kumite_sim::ai::AiRng, bool)>,
}

impl T4Fight {
    /// Side `k` played by TTT's `game` (its fighter 0; fighter 1 the partner of its throws, as the crossover loads it),
    /// `name` its result's name, `ai` its CPU's data (none: no CPU plays it).
    pub fn set_extra(&mut self, k: usize, mut game: crate::Game, name: String, ai: Option<Arc<kumite_sim::ai::AiData>>) {
        // (drawn at TTT_SCALE: its normals kept their length, as the crossover's calibration keeps T4's)
        for v in &mut Arc::make_mut(&mut game.bodies[0]).character.vertices {
            v.normal = v.normal.map(|n| n / TTT_SCALE);
        }
        game.bodies[1] = game.bodies[0].clone();
        (self.swing[k], self.cloth[k], self.data[k]) = (Swing::default(), None, RoundData::default());
        self.effects.attacks[k] = None;
        self.extra[k] = Some(Box::new(Extra { game, name, history: VecDeque::new(), busy: 0, hits: Vec::new(), sound: Default::default(), ai, cpu: None }));
        self.seat_extras();
    }

    /// The CPU plays the TTT fighters of `sides` (its own game's CPU, at `level`'s difficulty).
    pub(super) fn set_extra_cpu(&mut self, sides: [bool; 2], level: Level) {
        for (k, x) in self.extra.iter_mut().enumerate() {
            let Some(x) = x.as_mut() else { continue };
            match (sides[k], &x.cpu, &x.ai) {
                (true, None, Some(data)) => {
                    let ai = kumite_sim::ai::Ai::new(level.difficulty.min(3), 10, k);
                    x.cpu = Some((ai, data.rng(0x5EED ^ k as u32, x.game.fight.frame as u32), true));
                }
                (false, Some(_), _) => x.cpu = None,
                _ => {}
            }
        }
    }

    pub fn is_extra(&self, k: usize) -> bool {
        self.extra.get(k).is_some_and(Option::is_some)
    }

    /// Side `k`'s model as drawn (a TTT fighter's own).
    pub fn character(&self, k: usize) -> &Character {
        match &self.extra[k] {
            Some(x) => &x.game.bodies[0].character,
            None => &self.characters[k],
        }
    }

    /// The TTT fighters onto their stand-ins' places and facings, back in their stances with the round's health (a
    /// round's start, an intro).
    pub(super) fn seat_extras(&mut self) {
        for k in 0..2 {
            let p = &self.fight.p[k];
            let at = Vec3::new(p.hips[0], 0.0, p.hips[2]);
            let yaw = f32::from(p.yaw) * std::f32::consts::TAU / 65536.0;
            let share = (self.start_health[k].max(0) as f32 / self.max_health.max(1) as f32).min(1.0);
            let floor = self.floor.as_ref().map_or(0.0, |fl| fl.under(at, 0.0));
            let Some(x) = self.extra[k].as_mut() else { continue };
            x.busy = 0;
            if let Some(c) = x.cpu.as_mut() {
                c.0.new_round();
                c.2 = true;
            }
            let g = &mut x.game;
            g.display = None;
            g.reset_round();
            let f = &mut g.fight.fighters[0];
            (f.position, f.offset, f.yaw, f.root_yaw, f.floor) = (at, Vec3::ZERO, yaw, yaw, floor);
            f.health = (f.max_health as f32 * share).round() as i32;
        }
    }

    /// Side `k` as the contacts see it (m): a T4 fighter's own view, a TTT fighter's at [`TTT_SCALE`] about its feet.
    fn view(&mut self, k: usize) -> View {
        let floor = self.floor_y(k) / crate::UNITS;
        let Some(x) = self.extra[k].as_mut() else { return self.fight.p[k].crossover_view(self.list(k), floor) };
        let g = &mut x.game;
        let body = g.spheres();
        let mut v = g.fight.crossover_view(&body[0]);
        let f = &g.fight.fighters[0];
        let pivot = Vec3::new(f.root().x, f.floor, f.root().z) / crate::UNITS;
        let s = |p: Vec3| pivot + (p - pivot) * TTT_SCALE;
        for h in v.hurt.iter_mut().chain(v.attack.iter_mut().flat_map(|a| a.volumes.iter_mut())) {
            (h.from, h.to, h.radius) = (s(h.from), s(h.to), h.radius * TTT_SCALE);
        }
        v.head = v.head.map(s);
        v
    }

    /// One frame of a fight with a TTT fighter: each side's pad (screen directions), taken while `control`; the blows
    /// dealt by each side as [`Fight::step_lent`]'s (damage, guarded).
    pub(super) fn step_extra(&mut self, pads: [Pad; 2], control: bool) -> [Option<(u32, bool)>; 2] {
        let pads = if control { pads } else { [Pad::default(); 2] };
        let (eye, at) = self.fight.camera();
        let axis = (Vec3::from(at) - Vec3::from(eye)).with_y(0.0).cross(Vec3::Y).normalize_or(Vec3::X);
        let seen = [0, 1].map(|k| self.view(k));
        for k in 0..2 {
            let Some(x) = self.extra[k].as_mut() else { continue };
            x.busy = x.busy.saturating_sub(1);
            x.game.fight.screen_right = axis;
            let mut pad = pads[k];
            // its CPU (TTT's own: the opponent it sees is the crossover's still partner where the foreign one stands)
            if let (Some((ai, rng, fresh)), Some(data)) = (x.cpu.as_mut(), x.ai.as_ref()) {
                let f = &x.game.fight;
                let facing_right = (seen[1 - k].position * crate::UNITS - f.fighters[0].root()).dot(axis) > 0.0;
                let sight = kumite_sim::ai::Sight { gd: &f.data, me: &f.fighters[0], op: &f.fighters[1], facing_right, opp_chest: 1425.0, ball: None, force: None, melee: false, partner: None };
                if std::mem::take(fresh) {
                    ai.prepare(data, rng, &sight);
                }
                let think = ai.think(data, rng, &sight);
                if control {
                    pad = think;
                }
            }
            x.game.crossover_step(pad, &seen[1 - k]);
        }
        // (the T4 sides read the others over their own floor: a T4 fighter's heights are its floor's)
        let mut seen = [0, 1].map(|k| if self.is_extra(k) { self.view(k) } else { seen[k].clone() });
        let local = [0, 1].map(|k| {
            let mut v = seen[k].clone();
            let up = Vec3::Y * (self.floor_y(1 - k) / crate::UNITS);
            v.position -= up;
            v.head = v.head.map(|h| h - up);
            v
        });
        let native = [0, 1].map(|k| !self.is_extra(k));
        let mut fight = std::mem::take(&mut self.fight);
        fight.extra_step([&self.lists[0], &self.lists[1]], native, pads, [&local[0], &local[1]], axis);
        self.fight = fight;
        // the two kept apart by their bodies (half the overlap a frame as T4's push-out, 0.72 m between the roots at least)
        for (k, s) in seen.iter_mut().enumerate() {
            if !self.is_extra(k) {
                *s = self.view(k);
            }
        }
        let d = (seen[1].position - seen[0].position).with_y(0.0);
        let body = |v: &View| v.hurt.iter().map(|s| kumite_sim::crossover::Sweep { from: s.to, ..*s }).collect::<Vec<_>>();
        let overlap = kumite_sim::crossover::body_overlap(&body(&seen[0]), &body(&seen[1]), d.normalize_or(axis));
        let apart = (0.72 - d.length()).max((overlap * 0.5).min(0.2)).max(0.0);
        if apart > 0.0 {
            let dir = d.normalize_or(axis);
            for (k, sign) in [(0, -0.5), (1, 0.5)] {
                self.shift(k, dir * apart * sign);
            }
        }
        // the blows across: each side's own reactions, its own damage share of the other's full health
        let seen = [0, 1].map(|k| self.view(k));
        let hits = contacts([&seen[0], &seen[1]]);
        let mut dealt = [None; 2];
        let mut struck = [None; 2];
        self.fight.taken = [[0; 2]; 2];
        for x in self.extra.iter_mut().flatten() {
            x.hits.clear();
        }
        for h in &hits {
            let (a, v) = (h.attacker, 1 - h.attacker);
            match self.extra[a].as_mut() {
                Some(x) => x.game.fight.crossover_connected(h.blocked, h.counter),
                None => self.fight.p[a].crossover_connected(h.blocked, h.counter),
            }
            match self.extra[v].as_mut() {
                Some(x) => {
                    x.game.fight.crossover_hit(h, seen[a].position);
                    struck[v] = Some(h.attack.native_damage);
                }
                None => self.fight.p[v].crossover_hit(&self.lists[v], h),
            }
            // (a TTT fighter's stand-in takes T4's reaction to the blow too: the CPU reads it)
            if self.is_extra(v) && !self.is_extra(a) && !self.fight.p[v].crossover_paired(&self.lists[v]) {
                self.fight.p[v].crossover_hit(&self.lists[v], h);
            }
            let damage = (h.attack.damage * kumite_sim::t4::HEALTH / 10000).max(0) as u32;
            if !h.blocked {
                self.fight.taken[v] = self.fight.taken[v].map(|t| t + damage as i32);
            }
            // the hit's effects as T4's strike gives them (0x1A46D0): hit 0, 1 (and 2 at 21 damage); guarded 5, 6
            let y = self.floor_y(v);
            let at = (h.point * crate::UNITS - Vec3::Y * y).to_array().map(|c| c as i32);
            let kinds: &[u8] = match (h.blocked, damage) {
                (true, _) => &[5, 6],
                (false, 21..) => &[0, 1, 2],
                _ => &[0, 1],
            };
            let dir = ((seen[v].position - seen[a].position).normalize_or_zero() * crate::UNITS).to_array().map(|c| c as i32);
            self.fight.p[v].sparks.extend(kinds.iter().map(|&kind| kumite_sim::t4::Spark { kind, at, dir, hit: true }));
            // its sounds: a T4 blow's by its move ([`T4Fight::step`] plays them from `dealt`, the struck one's voice too);
            // a TTT fighter's by its own game's sound player, blow and voice; a T4 fighter it struck says its own
            if !self.is_extra(a) {
                dealt[a] = Some((damage, h.blocked));
            }
            for (k, me) in [(a, 0), (v, 1)] {
                let Some(x) = self.extra[k].as_mut() else { continue };
                let (attacker, victim) = if me == 0 { (0, 1) } else { (1, 0) };
                let strike = h.attack.volumes.iter().map(|s| s.to - s.from).max_by(|p, q| p.length_squared().total_cmp(&q.length_squared())).unwrap_or(Vec3::ZERO);
                x.hits.push(kumite_sim::HitEvent {
                    attacker,
                    victim,
                    anim: h.attack.name.clone(),
                    zone: 0,
                    damage: if h.counter { h.attack.native_damage * 120 / 100 } else { h.attack.native_damage },
                    base_damage: h.attack.native_damage,
                    mask: 0,
                    blocked: h.blocked,
                    counter: h.counter,
                    clean: false,
                    strike: strike * crate::UNITS,
                    limb: h.attack.limb,
                    ki: false,
                    point: h.point * crate::UNITS,
                    health: seen[v].health - if h.blocked { 0 } else { h.attack.damage },
                    throw: false,
                });
            }
        }
        for k in 0..2 {
            let full = self.max_health;
            let Some(x) = self.extra[k].as_mut() else { continue };
            let before = x.game.fight.fighters[0].root();
            x.game.crossover_arena(before, struck[k]);
            // (the stand-in's health is the TTT fighter's share of its full: its 0 only at its 0)
            let f = &x.game.fight.fighters[0];
            let h = i64::from(f.health.max(0)) * i64::from(full) / i64::from(f.max_health.max(1));
            self.fight.p[k].health = if f.health > 0 { (h as i32).max(1) } else { 0 };
        }
        let extra = [0, 1].map(|k| self.is_extra(k));
        for h in hits.iter().filter(|h| extra[h.attacker] && !extra[1 - h.attacker] && !h.blocked) {
            self.damage_voice(1 - h.attacker, (h.attack.damage * kumite_sim::t4::HEALTH / 10000).max(0) as u32);
        }
        dealt
    }

    /// Side `k` moved by `d` (m): a TTT fighter's root, a T4 fighter's body.
    fn shift(&mut self, k: usize, d: Vec3) {
        match self.extra[k].as_mut() {
            Some(x) => x.game.fight.fighters[0].position += d.with_y(0.0) * crate::UNITS,
            None => self.fight.p[k].crossover_shift([d.x * crate::UNITS, d.z * crate::UNITS]),
        }
    }

    /// Side `k`'s round move `key` (intro, round_win, win, lose, round_lose) as its TTT fighter has it: its round-start
    /// move, a win pose, the time-up loser's move.
    pub(super) fn play_extra(&mut self, k: usize, key: &str) {
        let pick = self.random() as usize % 4;
        let Some(x) = self.extra[k].as_mut() else { return };
        let g = &mut x.game;
        let record = g.bodies[0].model_record;
        let frame = g.fight.frame;
        let f = &g.fight.fighters[0];
        let alias = match key {
            "intro" => Some(f.moveset.fixed.round_start[0]),
            "win" | "round_win" => g.rounds.as_ref().map(|r| r.win_pose(pick, record, frame)),
            // (a K.O.'s loser stays down; a time up's plays its own)
            _ if f.health > 0 => Some(g.camera.data().end.motions.lose_time_up),
            _ => None,
        };
        let f = &mut g.fight.fighters[0];
        if alias.is_some_and(|a| f.play_alias(a)) {
            f.frame = 1;
            x.busy = f.current_move(&g.fight.data).frames;
        }
    }

    /// Is side `k`'s TTT fighter still in its round move?
    pub(super) fn extra_busy(&self, k: usize) -> bool {
        self.extra[k].as_ref().is_some_and(|x| x.busy > 0)
    }

    /// The TTT fighters' frames kept with the fight's (`push`: the fight's frame just kept; none kept when it keeps none),
    /// and shown as the replay shows the fight's.
    pub(super) fn keep_extras(&mut self, push: bool) {
        let shown = match self.phase {
            Phase::Replay(_, n) => Some(n as usize / 2),
            _ => None,
        };
        let empty = self.history.is_empty();
        for x in self.extra.iter_mut().flatten() {
            if empty {
                x.history.clear();
            }
            if push {
                if x.history.len() == REPLAY_FRAMES {
                    x.history.pop_front();
                }
                x.history.push_back(x.game.snapshot(0));
            }
            x.game.display = shown.and_then(|n| x.history.get(n)).map(|s| [*s, *s]);
        }
    }

    /// Side `k`'s TTT fighter's pose and placement (m) at [`TTT_SCALE`] about its feet.
    pub(super) fn extra_pose(&self, k: usize) -> Option<(Vec<Mat4>, Mat4)> {
        let g = &self.extra[k].as_ref()?.game;
        let (pose, place) = g.drawn_pose(0, g.display.is_none());
        let s = g.display.map_or_else(|| g.snapshot(0), |d| d[0]);
        let pivot = Vec3::new(s.root.x, s.floor, s.root.z) / crate::UNITS;
        Some((pose, Mat4::from_translation(pivot) * Mat4::from_scale(Vec3::splat(TTT_SCALE)) * Mat4::from_translation(-pivot) * place))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: a round a TTT fighter wins reads its own name, not its stand-in's T4 one.
    #[test]
    fn a_ttt_winner_reads_its_own_name() {
        let (Some(t4), Some(ttt)) = (std::env::var_os("OK_T4_PACK"), std::env::var_os("OK_TTT_ASSETS")) else { return };
        let root = std::path::Path::new(&t4).join("assets");
        let mut f = T4Fight::load(&root, [0, 0], [1, 1], None, Arc::default()).unwrap();
        let assets = kumite_assets::Assets::new(std::path::Path::new(&ttt)).unwrap();
        f.set_extra(0, crate::Game::load(&assets, [573, 573]).unwrap(), "ANNA".into(), None);
        let g = &f;
        let mut fight = Fight::new([&*g.lists[0], &*g.lists[1]], [0.0; 2], 0x4000, 900.0, true);
        fight.p[1].health = 0;
        (f.fight, f.phase) = (fight, Phase::Fight);
        let mut texts = Vec::new();
        for _ in 0..600 {
            f.step([Pad::default(); 2]);
            texts.extend(f.banners.iter().map(|b| b.text.clone()));
        }
        assert!(texts.iter().any(|t| t == "ANNA") && texts.iter().any(|t| t == "WINS") && !texts.iter().any(|t| t == "PAUL"), "{texts:?}");
    }

    /// [`TTT_SCALE`] is the packs' own: T4's head-to-ankle span over TTT's, median over the fighters both have.
    #[test]
    fn ttt_scale_is_the_packs_median() {
        let (Some(ttt), Some(t4)) = (std::env::var_os("OK_TTT_ASSETS"), std::env::var_os("OK_T4_PACK")) else { return };
        let (ttt, t4) = (std::path::PathBuf::from(ttt), std::path::PathBuf::from(t4));
        let span = |c: &Character, names: [&str; 3]| -> Option<f32> {
            let y = |name: &str| {
                let j = c.joints.iter().position(|&n| c.nodes[n].name == name)?;
                Some(c.inverse_bind.get(j)?.inverse().w_axis.y)
            };
            Some(y(names[0])? - (y(names[1])? + y(names[2])?) / 2.0)
        };
        // (TTT's model records and T4's fighters of the same name: Paul .. Lee / Violet)
        let pairs = [(351, 0), (363, 1), (378, 2), (390, 3), (402, 4), (414, 5), (426, 6), (438, 7), (471, 9), (486, 10), (510, 12), (522, 13), (585, 14), (630, 15)];
        let mut r: Vec<f32> = pairs
            .iter()
            .filter_map(|&(m, i)| {
                let a = Character::load(&ttt.join(format!("characters/model_{m}.glb"))).ok()?;
                let b = Character::load(&t4.join(format!("assets/t4/fighters/{i:02}.glb"))).ok()?;
                Some(span(&b, ["bone_003", "bone_015", "bone_019"])? / crate::UNITS / span(&a, ["head", "foot_A", "foot_B"])?)
            })
            .collect();
        assert_eq!(r.len(), pairs.len());
        r.sort_by(f32::total_cmp);
        let median = (r[r.len() / 2 - 1] + r[r.len() / 2]) / 2.0;
        assert!((median - TTT_SCALE).abs() < 0.001, "{median} of {r:?}");
    }
}
