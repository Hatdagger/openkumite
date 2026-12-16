//! Tekken Tag Tournament's fighters in Tekken 4 (EXTRA FIGHTERS, OpenKumite's own, as Tekken 3 takes in Tekken 2's): a
//! side played by its TTT fighter, by its own moves through [`crate::tekken::Game`]'s crossover driver, under Tekken 4's rounds,
//! camera, walls and floors. The T4 fight's side stands in for it ([`kumite_sim::t4::Fight::extra_step`]: where it
//! stands, its health, down or up), so the round's flow, the cameras, the CPU and the HUD read it as a T4 fighter; blows
//! cross by the crossover's contacts (docs/crossover.md), each fighter reacting by its own game's reactions.
use super::*;
use crate::crossover::retarget::Rig;
use crate::tekken;
use kumite_sim::crossover::{contacts, Grab, View};

/// TTT's fighters in Tekken 4's units: the median, over the 14 fighters both games have, of T4's standing head-to-ankle
/// span over TTT's (TTT 0.972 of T4; TTT's stand at their profile heights, docs/crossover.md "Fighter size").
pub const TTT_SCALE: f32 = 1.0293;

/// A fighter id from this on is Tekken Tag Tournament's model record `id - TTT` (the select's [`T4Fight::load`]).
pub const TTT: usize = 10_000;

/// A side's TTT fighter.
#[derive(Clone)]
pub struct Extra {
    pub game: tekken::Game,
    /// Its name as the result's "<NAME> WINS" writes it (the T4 roster's short names have none for it).
    pub name: String,
    /// Its frames as the fight's history keeps the T4 ones (the replay's).
    history: VecDeque<(tekken::Snapshot, tekken::head::TagLook)>,
    gaze: tekken::head::TagLook,
    /// A round move under way (intro, win, lose): its frames left.
    busy: u32,
    /// This frame's blows it gave or took, as its own game's sound player takes them (it is actor 0, the other 1), and
    /// that player's state.
    pub hits: Vec<kumite_sim::HitEvent>,
    pub sound: tekken::sound::SoundState,
    /// Its own game's CPU when the CPU plays the side (its data, its state and random numbers, a round's setup due).
    ai: Option<Arc<kumite_sim::ai::AiData>>,
    cpu: Option<(kumite_sim::ai::Ai, kumite_sim::ai::AiRng, bool)>,
}

/// A throw between the games (docs/crossover.md's "Standing throws"): the thrower's own controller plays both its roles,
/// by its own grab window and paired motions; its partner's pose is retargeted onto the thrown fighter's bones, its
/// partner's place and health are the thrown one's, which takes them back once both have recovered.
#[derive(Clone)]
struct Pair {
    thrower: usize,
    frames: u32,
    connected: bool,
    source: Rig,
    target: Rig,
}

/// The throw under way between the games and the thrown side's drawn pose (world, m): this frame's, and the replay's.
#[derive(Default, Clone)]
pub(super) struct Paired {
    pair: Option<Box<Pair>>,
    shown: Option<(usize, Vec<Mat4>)>,
    history: VecDeque<Option<(usize, Vec<Mat4>)>>,
}

impl T4Fight {
    /// Side `k` played by TTT's `game` (its fighter 0; fighter 1 the partner of its throws, as the crossover loads it),
    /// `name` its result's name, `ai` its CPU's data (none: no CPU plays it).
    pub fn set_extra(&mut self, k: usize, mut game: tekken::Game, name: String, ai: Option<Arc<kumite_sim::ai::AiData>>) {
        // (drawn at TTT_SCALE: its normals kept their length, as the crossover's calibration keeps T4's)
        for v in &mut Arc::make_mut(&mut game.bodies[0]).character.vertices {
            v.normal = v.normal.map(|n| n / TTT_SCALE);
        }
        game.bodies[1] = game.bodies[0].clone();
        (self.swing[k], self.cloth[k], self.data[k]) = (Swing::default(), None, Arc::default());
        self.effects.attacks[k] = None;
        self.extra[k] = Some(Box::new(Extra { game, name, gaze: Default::default(), history: VecDeque::new(), busy: 0, hits: Vec::new(), sound: Default::default(), ai, cpu: None }));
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
        (self.paired.pair, self.paired.shown) = (None, None);
        for k in 0..2 {
            let p = &self.fight.p[k];
            let at = Vec3::new(p.hips[0], 0.0, p.hips[2]);
            let yaw = f32::from(p.yaw) * std::f32::consts::TAU / 65536.0;
            let share = (self.start_health[k].max(0) as f32 / self.max_health.max(1) as f32).min(1.0);
            let floor = self.floor.as_ref().map_or(0.0, |fl| fl.under(at, 0.0));
            let Some(x) = self.extra[k].as_mut() else { continue };
            // (a K.O.'d one, the round's loser, stays down where it is seated: Tekken Tag's K.O.'d loser lies through
            // the result)
            let ko = x.game.fight.fighters[0].health <= 0;
            x.gaze = Default::default();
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
            if ko {
                use kumite_sim::detmath::DetMath;
                let health = i64::from(f.health) * 10000 / i64::from(f.max_health.max(1));
                g.fight.crossover_release(Vec3::new(at.x, floor, at.z) / tekken::UNITS, Vec3::new(yaw.dsin(), 0.0, yaw.dcos()), health as i32, true);
            }
        }
    }

    /// Side `k` as the contacts see it (m): a T4 fighter's own view, a TTT fighter's at [`TTT_SCALE`] about its feet.
    fn view(&mut self, k: usize) -> View {
        let floor = self.floor_y(k) / tekken::UNITS;
        let Some(x) = self.extra[k].as_mut() else { return self.fight.p[k].crossover_view(self.list(k), floor) };
        let g = &mut x.game;
        let body = g.spheres();
        let mut v = g.fight.crossover_view(&body[0]);
        let f = &g.fight.fighters[0];
        let pivot = Vec3::new(f.root().x, f.floor, f.root().z) / tekken::UNITS;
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
        if self.paired.pair.is_some() {
            return self.step_pair(pads, axis);
        }
        let seen = [0, 1].map(|k| self.view(k));
        // (each TTT seat's root before its step: the walls keep it off the cells it moves into)
        let before = [0, 1].map(|k| self.extra[k].as_ref().map(|x| x.game.fight.fighters[0].root()));
        for k in 0..2 {
            let Some(x) = self.extra[k].as_mut() else { continue };
            x.busy = x.busy.saturating_sub(1);
            x.game.fight.screen_right = axis;
            let mut pad = pads[k];
            // its CPU (TTT's own: the opponent it sees is the crossover's still partner where the foreign one stands)
            if let (Some((ai, rng, fresh)), Some(data)) = (x.cpu.as_mut(), x.ai.as_ref()) {
                let f = &x.game.fight;
                let facing_right = (seen[1 - k].position * tekken::UNITS - f.fighters[0].root()).dot(axis) > 0.0;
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
        let previous = seen;
        let mut seen = [0, 1].map(|k| if self.is_extra(k) { self.view(k) } else { previous[k].clone() });
        let local = self.local(&seen);
        let native = [0, 1].map(|k| !self.is_extra(k));
        let mut fight = std::mem::take(&mut self.fight);
        fight.extra_step([&self.lists[0], &self.lists[1]], native, pads, [&local[0], &local[1]], axis);
        self.fight = fight;
        // the two kept apart by their push spheres, as the crossover's (half the overlap a frame as T4's push-out, 0.72 m
        // between the roots at least)
        for (k, s) in seen.iter_mut().enumerate() {
            if !self.is_extra(k) {
                *s = self.view(k);
            }
        }
        let d = (seen[1].position - seen[0].position).with_y(0.0);
        let overlap = kumite_sim::crossover::body_overlap(&self.push_body(0), &self.push_body(1), d.normalize_or(axis));
        let apart = (0.72 - d.length()).max((overlap * 0.5).min(0.2)).max(0.0);
        if apart > 0.0 {
            let dir = d.normalize_or(axis);
            for (k, sign) in [(0, -0.5), (1, 0.5)] {
                self.shift(k, dir * apart * sign);
            }
        }
        // the blows across: each side's own reactions, its own damage share of the other's full health
        let mut seen = [0, 1].map(|k| self.view(k));
        for (view, old) in seen.iter_mut().zip(&previous) {
            view.sweep_from(&old.hurt);
        }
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
            let at = (h.point * tekken::UNITS - Vec3::Y * y).to_array().map(|c| c as i32);
            let kinds: &[u8] = match (h.blocked, damage) {
                (true, _) => &[5, 6],
                (false, 21..) => &[0, 1, 2],
                _ => &[0, 1],
            };
            let dir = ((seen[v].position - seen[a].position).normalize_or_zero() * tekken::UNITS).to_array().map(|c| c as i32);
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
                    strike: strike * tekken::UNITS,
                    limb: h.attack.limb,
                    ki: false,
                    point: h.point * tekken::UNITS,
                    health: seen[v].health - if h.blocked { 0 } else { h.attack.damage },
                    throw: false,
                });
            }
        }
        for k in 0..2 {
            let full = self.max_health;
            let (Some(x), Some(before)) = (self.extra[k].as_mut(), before[k]) else { continue };
            x.game.crossover_arena(before, struck[k]);
            // The walk grid only stops the root. Test the guest's actual
            // scaled body against the same wall segments as in Tag.
            if let Some(w) = x.game.fight.walls.clone().filter(|w| !w.segments.is_empty()) {
                let g = &mut x.game;
                let (pose, place) = g.drawn_pose(0, true);
                let f = &mut g.fight.fighters[0];
                let pivot = f.root().with_y(f.floor);
                let nodes: Vec<_> = pose
                    .iter()
                    .map(|m| {
                        let point = place.transform_point3(m.w_axis.truncate()) * tekken::UNITS;
                        pivot + (point - pivot) * TTT_SCALE
                    })
                    .collect();
                f.t4_keep_out(&w, &nodes, &[]);
                if let Some(floor) = &g.fight.floor {
                    f.floor = floor.under(f.root(), f.floor);
                }
            }
            // (the stand-in's health is the TTT fighter's share of its full: its 0 only at its 0)
            let f = &x.game.fight.fighters[0];
            let h = i64::from(f.health.max(0)) * i64::from(full) / i64::from(f.max_health.max(1));
            self.fight.p[k].health = if f.health > 0 { (h as i32).max(1) } else { 0 };
        }
        let extra = [0, 1].map(|k| self.is_extra(k));
        for h in hits.iter().filter(|h| extra[h.attacker] && !extra[1 - h.attacker] && !h.blocked) {
            self.damage_voice(1 - h.attacker, (h.attack.damage * kumite_sim::t4::HEALTH / 10000).max(0) as u32);
        }
        if hits.is_empty() && control {
            self.try_grab();
        }
        dealt
    }

    /// The views `seen` as the T4 sides read them: over their own floor (a T4 fighter's heights are its floor's).
    fn local(&self, seen: &[View; 2]) -> [View; 2] {
        [0, 1].map(|k| {
            let mut v = seen[k].clone();
            let up = Vec3::Y * (self.floor_y(1 - k) / tekken::UNITS);
            v.position -= up;
            v.head = v.head.map(|h| h - up);
            v
        })
    }

    /// Side `k`'s push spheres (m): a TTT fighter's at [`TTT_SCALE`] about its feet, as [`Self::view`].
    fn push_body(&self, k: usize) -> Vec<kumite_sim::crossover::Sweep> {
        let Some(x) = self.extra[k].as_ref() else { return self.fight.p[k].crossover_body(self.floor_y(k) / tekken::UNITS) };
        let g = &x.game;
        let f = &g.fight.fighters[0];
        let pivot = Vec3::new(f.root().x, f.floor, f.root().z) / tekken::UNITS;
        let at = |c: Vec3| pivot + (c / tekken::UNITS - pivot) * TTT_SCALE;
        g.spheres()[0].push.iter().map(|s| kumite_sim::crossover::Sweep { from: at(s.centre), to: at(s.centre), radius: s.radius / tekken::UNITS * TTT_SCALE }).collect()
    }

    /// Side `k`'s live grab (m): a TTT fighter's at [`TTT_SCALE`] about its feet, as [`Self::view`].
    fn grab(&self, k: usize) -> Option<Grab> {
        let Some(x) = self.extra[k].as_ref() else { return self.fight.p[k].crossover_grab(&self.lists[k], self.floor_y(k) / tekken::UNITS) };
        let g = &x.game;
        let mut grab = g.fight.crossover_grab(&g.spheres()[0])?;
        let f = &g.fight.fighters[0];
        let pivot = Vec3::new(f.root().x, f.floor, f.root().z) / tekken::UNITS;
        for v in &mut grab.volumes {
            (v.from, v.to) = (pivot + (v.from - pivot) * TTT_SCALE, pivot + (v.to - pivot) * TTT_SCALE);
        }
        Some(grab)
    }

    /// A grab that reaches the other side starts a throw (both sides' in turn by the frame, as the crossover's).
    fn try_grab(&mut self) {
        let seen = [0, 1].map(|k| self.view(k));
        let frame = self.extra.iter().flatten().next().map_or(0, |x| x.game.fight.frame);
        let order = if frame & 1 == 0 { [0, 1] } else { [1, 0] };
        let Some(a) = order.into_iter().find(|&a| self.grab(a).is_some_and(|g| g.touches(&seen[1 - a]))) else { return };
        let (v, victim) = (1 - a, &seen[1 - a]);
        let source = match self.extra[a].as_mut() {
            Some(x) => {
                x.game.fight.crossover_begin_throw(victim);
                Rig::character(&x.game.bodies[1].character, None)
            }
            None => {
                // (the stand-in, fresh where the TTT fighter stands, is the T4 throw's partner)
                let yaw = (victim.forward.x.atan2(victim.forward.z) * 65536.0 / std::f32::consts::TAU) as i32 as u16;
                self.fight.p[v].crossover_renew(&self.lists[v], [victim.position.x * tekken::UNITS, victim.position.z * tekken::UNITS], yaw, false);
                self.fight.p[v].health = (victim.health * kumite_sim::t4::HEALTH + 9999) / 10000;
                self.fight.crossover_link_grab([&self.lists[0], &self.lists[1]], a);
                Rig::character(&self.characters[v], Some(1.0))
            }
        };
        let target = match &self.extra[v] {
            Some(x) => Rig::character(&x.game.bodies[0].character, None),
            None => Rig::character(&self.characters[v], Some(1.0)),
        };
        log::info!("extra grab P{}", a + 1);
        self.paired.pair = Some(Box::new(Pair { thrower: a, frames: 0, connected: false, source, target }));
    }

    /// A frame of the throw between the games: the thrower's controller steps both roles (a TTT thrower's game, the T4
    /// stand-ins following it; a T4 thrower's fight, its partner the stand-in); the thrown side is put at its partner's
    /// place and health, drawn in its partner's pose, and released as its partner is when both have recovered (20
    /// frames without a hold: a whiff).
    /// Keep both roles in the same wall-constrained coordinate space,
    /// including the final pose passed to the native release code.
    fn step_pair(&mut self, pads: [Pad; 2], axis: Vec3) -> [Option<(u32, bool)>; 2] {
        let Some(mut pair) = self.paired.pair.take() else { return [None; 2] };
        pair.frames += 1;
        let (a, v) = (pair.thrower, 1 - pair.thrower);
        let before = self.view(v).health;
        for x in self.extra.iter_mut().flatten() {
            x.hits.clear();
        }
        let mut dealt = [None; 2];
        let (connected, recovered, partner, pose) = match self.extra[a].as_mut() {
            Some(x) => {
                let g = &mut x.game;
                let previous = [a, v].map(|k| self.fight.p[k].hips);
                g.crossover_pair_step([pads[a], pads[v]]);
                let pivot = g.fight.fighters[0].root();
                let roots = g.fight.fighters.each_ref().map(|f| (pivot + (f.root() - pivot) * TTT_SCALE).to_array());
                let [dx, dz] = self.fight.p[v].pair_correction(previous, roots);
                let shift = Vec3::new(dx, 0.0, dz);
                for f in &mut g.fight.fighters {
                    f.shift_on_stage(shift);
                }
                // Grid cells exclude the roots. Keep the limbs of the two
                // scaled poses clear too, moving the grip as one unit.
                if let Some(w) = g.fight.walls.clone().filter(|w| !w.segments.is_empty()) {
                    let pivot = g.fight.fighters[0].root();
                    let nodes: Vec<_> = [0, 1]
                        .into_iter()
                        .flat_map(|i| {
                            let (pose, place) = g.drawn_pose(i, true);
                            pose.into_iter().map(move |m| {
                                let point = place.transform_point3(m.w_axis.truncate()) * tekken::UNITS;
                                pivot + (point - pivot) * TTT_SCALE
                            })
                        })
                        .collect();
                    g.fight.fighters[0].t4_keep_out(&w, &nodes, &[]);
                    let d = g.fight.fighters[0].root() - pivot;
                    g.fight.fighters[1].shift_on_stage(d);
                }
                if let Some(floor) = &g.fight.floor {
                    for f in &mut g.fight.fighters {
                        f.floor = floor.under(f.root(), f.floor);
                    }
                }
                let connected = g.fight.fighters.iter().any(|f| f.locked || f.thrown);
                let recovered = g.fight.crossover_pair_recovered();
                // (at TTT_SCALE about the thrower's feet, as it is drawn)
                let f = &g.fight.fighters[0];
                let pivot = Vec3::new(f.root().x, f.floor, f.root().z) / tekken::UNITS;
                let body = g.spheres();
                let mut partner = g.fight.crossover_view_at(&body[1], 1);
                partner.position = pivot + (partner.position - pivot) * TTT_SCALE;
                let (pose, place) = g.drawn_pose(1, true);
                let place = Mat4::from_translation(pivot) * Mat4::from_scale(Vec3::splat(TTT_SCALE)) * Mat4::from_translation(-pivot) * place;
                (connected, recovered, partner, pose.into_iter().map(|m| place * m).collect::<Vec<_>>())
            }
            None => {
                let bits = [0, 1].map(|i| pad_bits(if self.fight.p[i].crossover_recovered(self.list(i)) { Pad::default() } else { pads[i] }, i == 0));
                let mut fight = std::mem::take(&mut self.fight);
                dealt = fight.step_lent([&self.lists[0], &self.lists[1]], [&self.lent[0], &self.lent[1]], bits);
                self.fight = fight;
                let connected = (0..2).any(|i| self.fight.p[i].crossover_paired(self.list(i)));
                let recovered = (0..2).all(|i| self.fight.p[i].crossover_recovered(self.list(i)));
                let partner = self.fight.p[v].crossover_view(self.list(v), self.floor_y(v) / tekken::UNITS);
                let (pose, place) = self.rigid_pose(v);
                (connected, recovered, partner, pose.into_iter().map(|m| place * m).collect())
            }
        };
        // the thrown one: its partner's place and health (a T4 one's as the stand-in below takes them)
        if let Some(x) = self.extra[v].as_mut() {
            let f = &mut x.game.fight.fighters[0];
            (f.position, f.offset, f.floor) = (partner.position.with_y(0.0) * tekken::UNITS, Vec3::ZERO, partner.position.y * tekken::UNITS);
            f.health = ((i64::from(partner.health) * i64::from(f.max_health) + 9999) / 10000) as i32;
        }
        // (a TTT thrower: the T4 sides stand in for both, a T4 thrown one too, the fight's cameras stepping)
        if self.is_extra(a) {
            let seen = [0, 1].map(|k| if k == v { partner.clone() } else { self.view(k) });
            let local = self.local(&seen);
            let mut fight = std::mem::take(&mut self.fight);
            fight.extra_step([&self.lists[0], &self.lists[1]], [false; 2], pads, [&local[0], &local[1]], axis);
            self.fight = fight;
            if !self.is_extra(v) && partner.health < before {
                self.damage_voice(v, ((before - partner.health) * kumite_sim::t4::HEALTH / 10000).max(0) as u32);
            }
        }
        let mut drawn = pair.target.map(&pair.source, &pose);
        if !self.is_extra(v) {
            tekken::t4::rig::apply_helpers(&mut drawn, &self.bones[v], &self.parents[v]);
        }
        self.paired.shown = Some((v, drawn));
        pair.connected |= connected;
        if (pair.connected && recovered) || (!pair.connected && pair.frames > 20) {
            log::info!("extra grab P{} released after {} frames ({})", a + 1, pair.frames, if pair.connected { "thrown" } else { "whiffed" });
            self.paired.shown = None;
            match self.extra[v].as_mut() {
                Some(x) => x.game.fight.crossover_release(partner.position, partner.forward, partner.health, partner.down),
                None => {
                    let yaw = (partner.forward.x.atan2(partner.forward.z) * 65536.0 / std::f32::consts::TAU) as i32 as u16;
                    let at = partner.position * tekken::UNITS;
                    self.fight.p[v].crossover_renew(&self.lists[v], [at.x, at.z], yaw, true);
                    self.fight.p[v].health = (partner.health * kumite_sim::t4::HEALTH + 9999) / 10000;
                    if partner.down {
                        self.fight.p[v].crossover_down(&self.lists[v]);
                    }
                }
            }
        } else {
            self.paired.pair = Some(pair);
        }
        dealt
    }

    /// Side `k`'s drawn pose while it is thrown by the other game's fighter (world, m), the replay's as it kept them.
    pub(super) fn paired_pose(&self, k: usize) -> Option<Vec<Mat4>> {
        let shown = match self.phase {
            Phase::Replay(_, n) => self.paired.history.get(n as usize / 2)?.as_ref(),
            _ => self.paired.shown.as_ref(),
        };
        shown.filter(|s| s.0 == k).map(|s| s.1.clone())
    }

    /// Side `k` moved by `d` (m): a TTT fighter's root, a T4 fighter's body.
    fn shift(&mut self, k: usize, d: Vec3) {
        match self.extra[k].as_mut() {
            Some(x) => x.game.fight.fighters[0].shift_on_stage(d.with_y(0.0) * tekken::UNITS),
            None => self.fight.p[k].crossover_shift([d.x * tekken::UNITS, d.z * tekken::UNITS]),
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
            // (a K.O.'s loser stays down, as the seat laid it; a time up's plays its own)
            _ if f.health > 0 && f.current_move(&g.fight.data).posture.raw & kumite_sim::posture::LYING == 0 => Some(g.camera.data().end.motions.lose_time_up),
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
        if empty {
            self.paired.history.clear();
        }
        if push {
            if self.paired.history.len() == REPLAY_FRAMES {
                self.paired.history.pop_front();
            }
            self.paired.history.push_back(self.paired.shown.clone());
        }
        for x in self.extra.iter_mut().flatten() {
            if empty {
                x.history.clear();
            }
            if push {
                if x.history.len() == REPLAY_FRAMES {
                    x.history.pop_front();
                }
                x.history.push_back((x.game.snapshot(0), x.gaze));
            }
            x.game.display = shown.and_then(|n| x.history.get(n)).map(|&(s, gaze)| {
                x.gaze = gaze;
                [s, s]
            });
        }
    }

    /// Sample both targets after movement and before recording. Native bones are mm
    /// over the local floor. Guests use model space with a scaled placement in metres.
    pub(super) fn track_pair(&mut self) {
        let active = matches!(self.phase, Phase::Start(_) | Phase::Fight | Phase::Over(..));
        let floors = [0, 1].map(|k| self.floor_y(k));
        let rigs = [0, 1].map(|k| self.extra_rig(k));
        let heads = [0, 1].map(|k| {
            let guest_head = tekken::head::TAG_LOOK_NODES[1];
            if let Some((_, pose)) = self.paired.shown.as_ref().filter(|s| s.0 == k) {
                let node = if rigs[k].is_some() { Some(guest_head) } else { self.bones[k].get(3).copied() };
                if let Some(m) = node.and_then(|n| pose.get(n)) {
                    return m.w_axis.truncate() * tekken::UNITS;
                }
            }
            if let Some((pose, place)) = &rigs[k]
                && let Some(m) = pose.get(guest_head)
            {
                return place.transform_point3(m.w_axis.truncate()) * tekken::UNITS;
            }
            Vec3::from(self.fight.p[k].bone(4)) + Vec3::Y * floors[k]
        });
        for k in 0..2 {
            let target = heads[1 - k];
            if let (Some(x), Some((pose, place))) = (&mut self.extra[k], &rigs[k]) {
                let nodes = &x.game.bodies[0].character.nodes;
                if active && x.game.fight.fighters[0].health > 0 && tekken::head::TagLook::fits(|n| nodes.get(n)?.parent) {
                    x.gaze.follow(pose, place.inverse().transform_point3(target / tekken::UNITS));
                } else {
                    x.gaze = Default::default();
                }
            } else {
                self.fight.p[k].track_head(active.then(|| (target - Vec3::Y * floors[k]).to_array()));
            }
        }
    }

    pub(super) fn extra_pose(&self, k: usize) -> Option<(Vec<Mat4>, Mat4)> {
        let x = self.extra[k].as_ref()?;
        let (mut pose, place) = self.extra_rig(k)?;
        if let Some(locals) = x.gaze.locals {
            for (n, rot) in tekken::head::TAG_LOOK_NODES.into_iter().zip(locals) {
                tekken::head::set_local(&x.game.bodies[0].character.nodes, &mut pose, n, rot);
            }
        }
        Some((pose, place))
    }

    /// Side `k`'s TTT fighter's pose and placement (m) at [`TTT_SCALE`] about its feet.
    fn extra_rig(&self, k: usize) -> Option<(Vec<Mat4>, Mat4)> {
        let g = &self.extra[k].as_ref()?.game;
        let (pose, place) = g.drawn_pose(0, g.display.is_none());
        let s = g.display.map_or_else(|| g.snapshot(0), |d| d[0]);
        let pivot = Vec3::new(s.root.x, s.floor, s.root.z) / tekken::UNITS;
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
        f.set_extra(0, tekken::Game::load(&assets, [573, 573]).unwrap(), "ANNA".into(), None);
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

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: a TTT fighter walking back is stopped by the arena's walls (a walk grid
    /// blocked outside a 5 m square), not let through them.
    #[test]
    fn a_ttt_fighter_stops_at_the_walls() {
        let (Some(t4), Some(ttt)) = (std::env::var_os("OK_T4_PACK"), std::env::var_os("OK_TTT_ASSETS")) else { return };
        let root = std::path::Path::new(&t4).join("assets");
        let mut f = T4Fight::load(&root, [0, 0], [1, 1], None, Arc::default()).unwrap();
        let assets = kumite_assets::Assets::new(std::path::Path::new(&ttt)).unwrap();
        let (cell, n) = (0.25, 80);
        let inside = |k: usize| ((k as f32 + 0.5) * cell - 10.0).abs() < 2.5;
        let rows = (0..n).map(|z| (0..n / 8).map(|b| (0..8).filter(|i| !(inside(b * 8 + i) && inside(z))).fold(0u8, |m, i| m | 1 << i)).collect()).collect();
        let walls = Arc::new(kumite_sim::Walls { origin: [-10.0, -10.0], cell, size: [n, n], rows, segments: Vec::new() });
        let mut g = tekken::Game::load(&assets, [573, 573]).unwrap();
        g.fight.walls = Some(walls);
        f.set_extra(0, g, "ANNA".into(), None);
        let g = &f;
        f.fight = Fight::new([&*g.lists[0], &*g.lists[1]], [0.0; 2], 0x4000, 900.0, true);
        f.phase = Phase::Fight;
        let root = |f: &T4Fight| f.extra[0].as_ref().map(|x| x.game.fight.fighters[0].root() / 1000.0).unwrap_or_default();
        assert!(root(&f).x.abs() < 2.5 && root(&f).z.abs() < 2.5, "starts inside: {}", root(&f));
        for pad in [Pad { left: true, ..Pad::default() }, Pad { right: true, ..Pad::default() }] {
            for _ in 0..600 {
                f.step([pad, Pad::default()]);
                assert!(root(&f).x.abs() < 2.6 && root(&f).z.abs() < 2.6, "through the wall: {}", root(&f));
            }
        }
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
                let target = span(&a, ["head", "foot_A", "foot_B"])?;
                let reference = super::cross_scale::tag_span(i, 0)?;
                assert!((target - reference).abs() < 0.00001, "Tag model {m}, T4 fighter {i}: {target} vs {reference}");
                Some(span(&b, ["bone_003", "bone_015", "bone_019"])? / tekken::UNITS / target)
            })
            .collect();
        assert_eq!(r.len(), pairs.len());
        let eddy = Character::load(&ttt.join("characters/model_456.glb")).unwrap();
        let target = span(&eddy, ["head", "foot_A", "foot_B"]).unwrap();
        assert!((super::cross_scale::tag_span(8, 2).unwrap() - target).abs() < 0.00001);
        assert_eq!(super::cross_scale::tag_span(8, 0), None);
        r.sort_by(f32::total_cmp);
        let median = (r[r.len() / 2 - 1] + r[r.len() / 2]) / 2.0;
        assert!((median - TTT_SCALE).abs() < 0.001, "{median} of {r:?}");
    }

    /// T4 fighter `me` (or TTT's model record `ttt` in its place) against T4 fighter `opp` in a fight under way, 900 mm
    /// apart; with `cpu` the CPU plays `opp` (VS at MEDIUM, as `the_vs_cpu_keeps_attacking`).
    fn duel(me: usize, ttt: Option<usize>, opp: usize, cpu: bool) -> Option<T4Fight> {
        let (t4, root) = (std::env::var_os("OK_T4_PACK")?, std::env::var_os("OK_TTT_ASSETS")?);
        let mut f = T4Fight::load(&std::path::Path::new(&t4).join("assets"), [if ttt.is_some() { opp } else { me }, opp], [1, 2], None, Arc::default()).ok()?;
        if let Some(r) = ttt {
            let assets = kumite_assets::Assets::new(std::path::Path::new(&root)).ok()?;
            f.set_extra(0, tekken::Game::load(&assets, [r, r]).ok()?, "X".into(), None);
        }
        if cpu {
            f.set_cpu([false, true], Level { mode: 2, difficulty: 1, stage: 7 });
            f.rounds_to_win = u32::MAX;
        } else {
            f.fight = Fight::new([&*f.lists[0], &*f.lists[1]], [0.0; 2], 0x4000, 900.0, true);
            f.phase = Phase::Fight;
            f.seat_extras();
        }
        Some(f)
    }

    #[test]
    fn head_of_guest_fighter_follows_a_grounded_opponent() {
        let Some(mut f) = duel(0, Some(0), 14, false) else { return };
        f.fight.p[1].crossover_down(&f.lists[1]);
        for _ in 0..24 {
            f.track_pair();
        }
        let (pose, place) = f.pose(0);
        let head = place * pose[tekken::head::TAG_LOOK_NODES[1]];
        let face = head.x_axis.truncate().normalize();
        let target = (Vec3::from(f.fight.p[1].bone(4)) / tekken::UNITS - head.w_axis.truncate()).normalize();
        assert!(target.y < -0.25 && face.y < -0.15 && face.dot(target) > 0.85, "face {face:?} target {target:?}");
        f.record_frame();
        f.keep_extras(true);
        f.extra[0].as_mut().unwrap().gaze = Default::default();
        f.phase = Phase::Replay(Some(0), 0);
        f.keep_extras(false);
        let (pose, place) = f.pose(0);
        assert_eq!(place * pose[tekken::head::TAG_LOOK_NODES[1]], head);
    }

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: idle TTT Jun takes the T4 CPU's damage as idle T4 Xiaoyu does, summed over six
    /// CPU fighters' minute of fighting. Measured (T4 health 165 a round): Xiaoyu 1406 against Yoshimitsu, Steve, Paul,
    /// Jin, Lei and Nina (186, 398, 259, 163, 153, 247); Jun 1576 (163, 265, 276, 140, 344, 388), each matchup 0.7-2.3
    /// of Xiaoyu's. Before T4 blows reached a lying TTT fighter (T4's +0x154 bit 4) Jun took 581 (0.41): down, nothing
    /// but the CPU's whiffs reached her. 0.6-1.6 keeps that out and the bodies' and the CPU's spread in.
    #[test]
    fn an_idle_extra_takes_the_t4_cpus_damage() {
        let hurt = |ttt: Option<usize>| {
            let mut sum = 0;
            for opp in [4, 16, 0, 9, 12, 5] {
                let mut f = duel(7, ttt, opp, true)?;
                let (mut n, mut health) = (0, f.fight.p[0].health);
                while n < 3600 {
                    f.step([Pad::default(); 2]);
                    if f.phase == Phase::Fight {
                        n += 1;
                        sum += (health - f.fight.p[0].health).max(0);
                    }
                    health = f.fight.p[0].health;
                }
            }
            Some(sum)
        };
        let (Some(t4), Some(jun)) = (hurt(None), hurt(Some(672))) else { return };
        let r = jun as f32 / t4 as f32;
        assert!((0.6..1.6).contains(&r), "Jun took {jun}, Xiaoyu {t4}");
    }

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: standing TTT Jun guards high and mid, but T4 Paul's d+4 (a low) hits her.
    #[test]
    fn a_t4_low_hits_a_standing_extra() {
        let Some(mut f) = duel(0, Some(672), 0, false) else { return };
        for _ in 0..10 {
            f.step([Pad::default(); 2]);
        }
        assert!(f.view(0).guard && !f.view(0).crouch, "Jun stands guarding");
        let (health, mut low) = (f.fight.p[0].health, false);
        for n in 0..60 {
            let pad = Pad { down: n < 4, buttons: if n < 4 { 8 } else { 0 }, ..Pad::default() };
            f.step([Pad::default(), pad]);
            // (the move's level, +0x154: guarded crouching only)
            low |= f.lists[1].word(f.fight.p[1].mv, 2).unwrap_or(0) & 0x18 == 8;
        }
        assert!(low && f.fight.p[0].health < health, "a low {low}, health {health} -> {}", f.fight.p[0].health);
    }

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: T4 Paul's 1+3 throw grabs standing TTT Jun (guarding, as a throw takes her).
    #[test]
    fn a_t4_throw_grabs_a_standing_extra() {
        let Some(mut f) = duel(0, Some(672), 0, false) else { return };
        for _ in 0..10 {
            f.step([Pad::default(); 2]);
        }
        let mut thrown = false;
        for n in 0..60 {
            f.step([Pad::default(), Pad { buttons: if n < 2 { 5 } else { 0 }, ..Pad::default() }]);
            thrown |= f.paired.pair.as_ref().is_some_and(|p| p.thrower == 1);
        }
        assert!(thrown);
    }

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: TTT Jun throwing T4 Nina toward a wall 1.2 m behind her (Jun's throw puts Nina
    /// back as a new T4 fighter) and kicking her on never puts Nina's hips past the wall. Before the release kept the
    /// arena's walls, the released one had none: Jun's next blows drove her through it (v0.8.1's Underground crates).
    #[test]
    fn a_ttt_blow_never_puts_a_t4_fighter_through_a_wall() {
        let Some(mut f) = duel(5, Some(672), 5, false) else { return };
        let wall = -300.0;
        f.fight.set_walls(Arc::from([([[wall, 0.0, 5000.0], [wall, 0.0, -5000.0], [wall, 3000.0, -5000.0], [wall, 3000.0, 5000.0]], [1.0, 0.0, 0.0])]));
        let (mut deepest, mut thrown) = (f32::MAX, false);
        for n in 0..900 {
            let pad = match n % 90 {
                0..=2 => Pad { buttons: 5, ..Pad::default() },
                30..=32 | 60..=62 => Pad { buttons: 8, ..Pad::default() },
                _ => Pad::default(),
            };
            f.step([pad, Pad::default()]);
            thrown |= f.paired.pair.is_some();
            deepest = deepest.min(f.fight.p[1].hips[0]);
        }
        assert!(thrown && deepest > wall, "thrown {thrown}, Nina's hips at most {deepest} mm (wall at {wall})");
    }

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: a K.O.'d TTT fighter stays down through the round's result, losing to a T4
    /// fighter (Jun to Nina) or to a TTT one (Anna to Jun). Before, the result's seat stood it up with the next round's
    /// health and it played its time-up lose move in front of the winner's pose (v0.8.1, Beach: Anna before Jun).
    #[test]
    fn a_ko_d_extra_stays_down_through_the_result() {
        let Some(ttt) = std::env::var_os("OK_TTT_ASSETS") else { return };
        let Ok(assets) = kumite_assets::Assets::new(std::path::Path::new(&ttt)) else { return };
        for loser in [0, 1] {
            let Some(mut f) = duel(5, Some(672), 5, false) else { return };
            if loser == 1 {
                f.set_extra(1, tekken::Game::load(&assets, [573, 573]).unwrap(), "ANNA".into(), None);
            }
            if let Some(x) = f.extra[loser].as_mut() {
                x.game.fight.fighters[0].health = 0;
            }
            let mut result = 0;
            for _ in 0..1500 {
                f.step([Pad::default(); 2]);
                if let Phase::Result(Some(w), n) = f.phase {
                    assert_eq!(w, 1 - loser);
                    result += 1;
                    assert!(n == 0 || f.view(loser).down, "the loser stands at the result's frame {n}");
                }
            }
            assert!(result > 60, "{result} result frames");
        }
    }

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: the result takes each game's own rules whichever game's fighter wins. A K.O.'d
    /// T4 loser (Nina) plays T4's round_lose from the floor frame for frame as under a T4 winner (T4's gets up: PCSX2's
    /// VS, #567); a time up's standing loser plays T4's lose move, or stands as TTT's does. The match's result holds
    /// once the winner's own win move has run out, a TTT one's too. Before, it held when the stand-in's stance motion
    /// ran out: Jun's win pose froze 27 frames short of its end.
    #[test]
    fn the_result_takes_each_games_rules_whichever_wins() {
        let ko_d = |ttt: Option<usize>| {
            let mut f = duel(5, ttt, 5, false)?;
            f.fight.p[1].health = 0;
            let mut hips = Vec::new();
            for _ in 0..1500 {
                f.step([Pad::default(); 2]);
                if matches!(f.phase, Phase::Result(..)) {
                    hips.push((f.fight.p[1].mv, f.fight.p[1].hips[1] as i32));
                }
            }
            Some(hips)
        };
        let (Some(t4), Some(ttt)) = (ko_d(None), ko_d(Some(672))) else { return };
        assert!(t4.len() > 60 && t4 == ttt, "the K.O.'d T4 loser's move and height under T4 Nina and under TTT Jun differ");
        for loser in [0, 1] {
            let Some(mut f) = duel(5, Some(672), 5, false) else { return };
            f.clock = 1;
            f.fight.p[loser].health -= 10;
            if let Some(x) = f.extra[loser].as_mut() {
                x.game.fight.fighters[0].health = x.game.fight.fighters[0].max_health / 2;
            }
            for _ in 0..600 {
                f.step([Pad::default(); 2]);
                if matches!(f.phase, Phase::Result(_, 1)) {
                    break;
                }
            }
            // (TTT's time-up lose motion is not known: TTT's own loser stands, as its own result has it)
            let down = f.view(loser).down;
            let played = match f.extra[loser].as_ref() {
                Some(_) => !down,
                None => f.data[loser].rounds["lose"].as_array().is_some_and(|a| a.iter().any(|o| o["chain"][0]["move"].as_u64() == Some(u64::from(f.fight.p[loser].mv)))),
            };
            assert!(f.phase == Phase::Result(Some(1 - loser), 1) && played, "side {loser}'s time up: {:?}, lose move {played}", f.phase);
        }
        let Some(mut f) = duel(5, Some(672), 8, false) else { return };
        f.wins = [f.rounds_to_win - 1; 2];
        f.fight.p[1].health = 0;
        for _ in 0..1500 {
            f.step([Pad::default(); 2]);
        }
        let busy = f.extra[0].as_ref().map_or(0, |x| x.busy);
        assert!(f.phase == Phase::Won(0) && busy == 0, "{:?}: the match held with Jun's win pose {busy} frames short", f.phase);
    }

    /// The push a blow by `pad` gives its victim over the 30 frames after it lands, 900 mm apart (mm: away from the
    /// attacker, then to its side, +Y x away): TTT's Jun striking (P1) or struck (P2 strikes) in Tekken 4 against T4's
    /// Nina, or natively (`native`: TTT's Nina against Jun; T4's Nina against Xiaoyu).
    fn push(pad: Pad, jun_strikes: bool, native: bool) -> Option<[f32; 2]> {
        let ttt = std::env::var_os("OK_TTT_ASSETS")?;
        let assets = kumite_assets::Assets::new(std::path::Path::new(&ttt)).ok()?;
        let split = |a: Vec3, v0: Vec3, v1: Vec3| {
            let u = (v0 - a).with_y(0.0).normalize_or_zero();
            let d = (v1 - v0).with_y(0.0);
            [d.dot(u), d.dot(Vec3::Y.cross(u))]
        };
        if native && jun_strikes {
            let mut b = tekken::bout::Bout::new(tekken::Game::load(&assets, [672, 414]).ok()?, tekken::ai_data(&assets).ok()?, 2, false);
            while b.phase != tekken::bout::Phase::Fight {
                b.step([Pad::default(); 2]);
            }
            let f = &mut b.game.fight.fighters;
            let along = (f[1].position - f[0].position).normalize();
            f[1].position = f[0].position + along * 900.0;
            let mut hit = None;
            for n in 0..200 {
                let (a0, v0) = (b.game.fight.fighters[0].root(), b.game.fight.fighters[1].root());
                b.step([if n < 3 { pad } else { Pad::default() }, Pad::default()]);
                hit = hit.or(b.game.fight.fighters[0].landed.map(|_| (n, a0, v0)));
                if let Some((_, a0, v0)) = hit.filter(|h| n == h.0 + 30) {
                    return Some(split(a0, v0, b.game.fight.fighters[1].root()));
                }
            }
            return None;
        }
        // (Nina 5, Xiaoyu 7)
        let mut f = duel(if native { 7 } else { 5 }, (!native).then_some(672), 5, false)?;
        let (s, v) = if jun_strikes { (0, 1) } else { (1, 0) };
        let mut hit = None;
        for n in 0..200 {
            let at = |f: &mut T4Fight, k: usize| if f.is_extra(k) { f.view(k).position } else { Vec3::from(f.fight.p[k].hips) / tekken::UNITS };
            let (a0, v0) = (at(&mut f, s), at(&mut f, v));
            let mut pads = [Pad::default(); 2];
            pads[s] = if (10..13).contains(&n) { pad } else { Pad::default() };
            f.step(pads);
            let struck = match f.extra[v].as_ref() {
                Some(x) => x.game.fight.fighters[0].freeze > 0,
                None => f.fight.p[v].struck_now(),
            };
            hit = hit.or(struck.then_some((n, a0, v0)));
            if let Some((_, a0, v0)) = hit.filter(|h| n == h.0 + 30) {
                return Some(split(a0, v0, at(&mut f, v)).map(|d| d * 1000.0));
            }
        }
        None
    }

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: Jun's 3 (straight back) and 4 (guarded: pushed 43 degrees to the side, TTT's
    /// reaction entry's angle) push T4's Nina as they push TTT's: within 12 degrees and 25 % of TTT's own push. Measured
    /// 3: TTT (769, 16) mm, in T4 (831, 11); 4: TTT (416, 386), in T4 (492, 422), before the fix (462, -381): the T4
    /// stand-in move's guard record turned it 45 degrees the other way.
    #[test]
    fn a_ttt_kick_pushes_a_t4_fighter_as_in_ttt() {
        for b in [4, 8] {
            let kick = Pad { buttons: b, ..Pad::default() };
            let (Some(ttt), Some(t4)) = (push(kick, true, true), push(kick, true, false)) else { return };
            let (a, c) = (glam::Vec2::from(ttt), glam::Vec2::from(t4));
            assert!(a.angle_to(c).abs() < 12f32.to_radians() && (0.75..1.25).contains(&(c.length() / a.length())), "button {b}: TTT {a}, in T4 {c}");
        }
    }

    /// `OK_T4_PACK` and `OK_TTT_ASSETS`: the reverse, T4 Nina's 3 and 4 on TTT's Jun push her the way they push T4's
    /// Xiaoyu (within 12 degrees), by TTT's own curve (0.7-1.4 of T4's length: 4 measured 1.27, Jun's guard curve).
    /// Measured 3: Xiaoyu (619, 9), Jun (723, -2), before (411, -483); 4: Xiaoyu (391, 387), Jun (572, 400), before (712, 1).
    #[test]
    fn a_t4_kick_pushes_a_ttt_extra_as_in_t4() {
        for b in [4, 8] {
            let kick = Pad { buttons: b, ..Pad::default() };
            let (Some(t4), Some(jun)) = (push(kick, false, true), push(kick, false, false)) else { return };
            let (a, c) = (glam::Vec2::from(t4), glam::Vec2::from(jun));
            assert!(a.angle_to(c).abs() < 12f32.to_radians() && (0.7..1.4).contains(&(c.length() / a.length())), "button {b}: T4 {a}, on Jun {c}");
        }
    }
}
