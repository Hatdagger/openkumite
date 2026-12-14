//! BR3 exhibition rules. Use the converted 60 Hz poses for both rendering and collision.
//! The crossover owns the clock, contact resolution, arena and health scale.
mod presentation;
use super::{Buttons, Contact, Phase, Result, Vec3, View};
use anyhow::ensure;
use glam::Mat4;
use kumite_sim::crossover::{Attack, Level, Sweep};
use presentation::Presentation;
use std::collections::BTreeMap;

/// Slots in the BR3 skeleton are stable across costumes. The glTF joint indices are not.
pub struct Pose {
    pub slots: [Vec3; 21],
    pub skin: Vec<Mat4>,
}

struct Clip {
    poses: Vec<Pose>,
    strike: Option<Strike>,
}

#[derive(Clone, Copy)]
struct Strike {
    limb: usize,
    peak: u32,
    level: Level,
    damage: i32,
    heavy: bool,
}

impl Strike {
    fn measure(id: u16, poses: &[Pose]) -> Option<Self> {
        let (limbs, level, damage, heavy) = match id {
            144 => ([10, 14], Level::High, 560, false),
            147 => ([10, 14], Level::Mid, 690, false),
            146 => ([10, 14], Level::Mid, 980, true),
            160 => ([17, 20], Level::High, 850, false),
            162 => ([17, 20], Level::Mid, 1190, true),
            163 => ([17, 20], Level::Low, 710, false),
            _ => return None,
        };
        // Examine the entire clip. Some spinning attacks extend after
        // frame 36, and a folded knee or elbow can lead its foot or hand.
        // Score forward extension relative to the pelvis, favouring a
        // limb driving forward over a similar pose held during recovery.
        let mut best = f32::NEG_INFINITY;
        let mut strike = Self { limb: limbs[0], peak: 0, level, damage, heavy };
        for (frame, pose) in poses.iter().enumerate().skip(3) {
            for limb in limbs {
                for joint in [limb, limb - 1] {
                    let p = pose.slots[joint];
                    let delta = p - pose.slots[1];
                    let drive = (p.z - poses[frame - 3].slots[joint].z).max(0.);
                    // A planted front foot cannot be the peak of a high kick.
                    let low = if id == 160 { (0.8 - p.y).max(0.) } else { 0. };
                    let score = delta.z - delta.x.abs() / 8. + drive / 4. - low;
                    if score > best {
                        best = score;
                        strike.limb = limb;
                        strike.peak = frame as u32;
                    }
                }
            }
        }
        Some(strike)
    }
}

/// The same previous sample and blend drive the skin, contacts and replay.
#[derive(Clone, Copy)]
struct Transition {
    motion: u16,
    frame: u32,
    ticks: u8,
}

#[derive(Clone, Copy, Default)]
pub(super) struct State {
    transition: Option<Transition>,
    pub position: Vec3,
    forward: Vec3,
    health: i32,
    motion: u16,
    frame: u32,
    lock: u32,
    connected: bool,
    transform_held: bool,
    // Age of BR3's form effect, including the sparks after control returns.
    change: Option<u32>,
    beast: bool,
    hyper: bool,
    gauge: i32,
    gauge_frame: u32,
    recoverable: i32,
    recovery: u32,
    push: Vec3,
    previous: [Vec3; 21],
}

/// Native gauge units (BR3 0x13d558 / 0x13d6c0). A pending reversion
/// and a spent Hyper Beast have distinct sentinel values.
pub const READY: i32 = 0x1e00;
pub const FULL: i32 = 0x3bff;
const EXHAUSTED: i32 = -1;
const SPENT: i32 = -2;
const HP_SCALE: i32 = 10000 / 200;
const CHANGE_TICKS: u32 = 49;

/// Palette entry for paired moves authored on the opponent's rig.
#[derive(Clone, Copy, Default)]
pub struct Bone {
    pub slot: Option<usize>,
    pub parent: Option<usize>,
    pub inverse_bind: Mat4,
}

pub struct Fighter {
    presentation: Presentation,
    bones: [Vec<Bone>; 2],
    forms: [BTreeMap<u16, Clip>; 2],
    pub(super) state: State,
}

impl Fighter {
    /// The app supplies poses so the simulation has no graphics or Beast runtime dependency.
    pub fn load(code: &str, bones: [Vec<Bone>; 2], mut sample: impl FnMut(bool, u16) -> Result<Vec<Pose>>) -> Result<Self> {
        let presentation = Presentation::new(code)?;
        let mut forms = [BTreeMap::new(), BTreeMap::new()];
        for (i, form) in forms.iter_mut().enumerate() {
            for id in [0, 1, 2, 16, 26, 28, 32, 36, 40, 64, 65, 108, 110, 144, 146, 147, 160, 162, 163].into_iter().chain(presentation.clips(i == 1)) {
                let poses = sample(i == 1, id)?;
                ensure!(!poses.is_empty(), "BR3 motion {id} has no frames");
                form.insert(id, Clip { strike: Strike::measure(id, &poses), poses });
            }
        }
        let mut fighter = Self { presentation, bones, forms, state: State::default() };
        fighter.reset(Vec3::ZERO, Vec3::NEG_X);
        Ok(fighter)
    }

    pub(super) fn reset(&mut self, position: Vec3, other: Vec3) {
        self.state = State { position, forward: (other - position).with_y(0.).normalize_or(Vec3::NEG_X), health: 10000, gauge: READY, ..Default::default() };
        self.state.previous = self.joints();
    }

    pub(super) fn next_round(&mut self, position: Vec3, other: Vec3) {
        // BR3 0x136c78 keeps a normal Beast between rounds. Hyper
        // expires even if the round ended before its timer did.
        let beast = self.beast() && !self.hyper();
        let energy = if self.hyper() || self.spent() { SPENT } else { self.energy().max(0) };
        self.reset(position, other);
        self.state.beast = beast;
        self.state.gauge = energy;
        self.state.previous = self.joints();
    }

    fn clip(&self) -> &Clip {
        &self.forms[usize::from(self.shown_beast())][&self.state.motion]
    }

    fn pose(&self) -> &Pose {
        let frames = &self.clip().poses;
        &frames[(self.state.frame as usize).min(frames.len() - 1)]
    }

    fn placement(&self) -> Mat4 {
        self.place(self.pose())
    }

    fn place(&self, pose: &Pose) -> Mat4 {
        let f = self.state.forward;
        // Combat supplies world movement. Entrances and victories travel
        // from the first hip sample, including flips, turns and landings.
        let origin = if self.presenting() { &self.clip().poses[0] } else { pose };
        let root = origin.slots[1].with_y(0.);
        Mat4::from_translation(self.state.position) * Mat4::from_rotation_y(f.x.atan2(f.z)) * Mat4::from_translation(-root)
    }

    fn blend(&self) -> Option<(&Pose, Mat4, f32)> {
        let t = self.state.transition?;
        let poses = &self.forms[usize::from(self.shown_beast())][&t.motion].poses;
        let prior = &poses[(t.frame as usize).min(poses.len() - 1)];
        let u = (self.state.frame + 1) as f32 / f32::from(t.ticks);
        Some((prior, self.place(prior), u * u * (3.0 - 2.0 * u)))
    }

    fn joints(&self) -> [Vec3; 21] {
        let world = self.placement();
        let mut joints = self.pose().slots.map(|p| world.transform_point3(p));
        if let Some((from, prior, weight)) = self.blend() {
            for (joint, previous) in joints.iter_mut().zip(from.slots) {
                *joint = prior.transform_point3(previous).lerp(*joint, weight);
            }
        }
        joints
    }

    pub(super) fn bones(&self) -> &[Bone] {
        &self.bones[usize::from(self.shown_beast())]
    }

    pub(super) fn rig(&self) -> super::retarget::Rig {
        super::retarget::Rig::br3(self.bones())
    }

    pub(super) fn world_pose(&self) -> Vec<Mat4> {
        self.skin(None).into_iter().zip(self.bones()).map(|(m, b)| m * b.inverse_bind.inverse()).collect()
    }

    pub(super) fn partner(&mut self, victim: &View) {
        self.state.position = victim.position;
        // The paired view updates repeatedly and again on release.
        self.take_damage(self.state.health - victim.health);
        self.state.health = victim.health;
        self.state.forward = victim.forward;
        self.state.push = Vec3::ZERO;
        self.state.transition = None;
        self.state.previous = self.joints();
    }

    pub(super) fn release(&mut self, victim: &View) {
        self.partner(victim);
        if victim.health <= 0 {
            self.start(108, u32::MAX);
        } else if victim.down {
            self.break_beast();
            self.start(110, 30);
        } else {
            self.stance();
        }
    }

    pub fn skin(&self, paired: Option<&[Mat4]>) -> Vec<Mat4> {
        if let Some(pose) = paired.filter(|p| p.len() == self.bones().len()) {
            return pose.iter().zip(self.bones()).map(|(m, b)| *m * b.inverse_bind).collect();
        }
        let world = self.placement();
        if let Some((from, prior, weight)) = self.blend() {
            // Interpolate at each joint pivot, not the skin matrix origin.
            // Keep the incoming root and facing so a moving fighter can't
            // slide back toward the previous position during the blend.
            return self
                .bones()
                .iter()
                .zip(&from.skin)
                .zip(&self.pose().skin)
                .map(|((bone, a), b)| {
                    let bind = bone.inverse_bind.inverse();
                    let (sa, ra, pa) = (prior * *a * bind).to_scale_rotation_translation();
                    let (sb, rb, pb) = (world * *b * bind).to_scale_rotation_translation();
                    Mat4::from_scale_rotation_translation(sa.lerp(sb, weight), ra.slerp(rb, weight), pa.lerp(pb, weight)) * bone.inverse_bind
                })
                .collect();
        }
        self.pose().skin.iter().map(|m| world * *m).collect()
    }

    pub fn beast(&self) -> bool {
        self.state.beast
    }
    /// BR3 move 0xbe plays motion 26 on both rigs. The human model
    /// alternates with the Beast every two frames after the burst.
    pub fn shown_beast(&self) -> bool {
        if self.state.motion == 26 {
            let t = self.state.frame;
            return t >= 24 && (t - 24) % 4 < 2;
        }
        self.beast()
    }

    pub fn change_frame(&self) -> Option<u32> {
        self.state.change
    }

    pub fn changing(&self) -> bool {
        self.state.motion == 26 && self.state.lock > 0
    }

    pub fn effect_joints(&self) -> [Vec3; 21] {
        self.joints()
    }

    pub fn energy(&self) -> i32 {
        self.state.gauge
    }

    pub fn can_transform(&self) -> bool {
        !self.beast() && self.energy() >= READY
    }

    pub fn hyper(&self) -> bool {
        self.state.hyper
    }

    pub fn spent(&self) -> bool {
        self.energy() == SPENT
    }

    pub fn gauge_frame(&self) -> u32 {
        self.state.gauge_frame
    }

    // The form word changes at the burst, before the rigs finish alternating.
    pub fn gauge_beast(&self) -> bool {
        self.beast() && self.change_frame().is_none_or(|t| t >= 24)
    }

    // 0x13d6c0 / 0x13d820. Low life triples gains only. A hit that
    // takes the gauge exactly to zero still leaves the Beast active.
    fn adjust(&mut self, delta: i32) {
        if self.energy() < 0 || self.hyper() {
            return;
        }
        let gain = if delta > 0 && self.state.health <= 1900 { delta * 3 } else { delta };
        let before = self.energy();
        self.state.gauge = (before + gain).clamp(EXHAUSTED, FULL);
        if (before < READY && self.energy() >= READY) || (before < FULL && self.energy() == FULL) {
            self.state.gauge_frame = 0;
        }
    }

    // 0x13aab4. Convert crossover damage to a 200 HP BR3 round.
    fn take_damage(&mut self, damage: i32) {
        if damage > 0 {
            let d = (damage / HP_SCALE).max(1);
            self.state.recoverable += damage - (d * 60 / 100) * HP_SCALE;
            self.adjust(if self.beast() { -120 * d } else { (d / 3) * 60 });
        }
    }

    // BR3 keeps an exhausted normal Beast through light hit reactions.
    // A fall or throw can break it. Hyper only ends on its own timer.
    fn break_beast(&mut self) {
        if !self.beast() || self.energy() >= 0 {
            return;
        }
        if !self.spent() {
            self.state.gauge = 0;
        }
        self.state.beast = false;
        self.state.hyper = false;
        self.state.change = Some(0);
        self.state.recoverable = 0;
        self.state.recovery = 0;
        self.stance();
        self.state.transition = None;
        // Switching rigs is not a sweep through the intervening space.
        self.state.previous = self.joints();
    }

    fn tick_gauge(&mut self) {
        self.state.gauge_frame = self.state.gauge_frame.wrapping_add(1);
        if !self.gauge_beast() {
            self.adjust(1);
            return;
        }
        // BR3 0x13d86c accumulates 10/256 of a native HP per active
        // frame, up to the recoverable portion of damage, outside hit stun.
        if !self.stunned() && self.state.recoverable > 0 {
            self.state.recovery += 10;
            if self.state.recovery >= 256 {
                let hp = HP_SCALE.min(self.state.recoverable);
                self.state.recoverable -= hp;
                self.state.health = (self.state.health + hp).min(10000);
                self.state.recovery -= 256;
            }
        }
        if self.hyper() && !self.changing() {
            let remaining = self.energy() - 21;
            self.state.gauge = if remaining < 0 { SPENT } else { remaining };
        }
    }

    pub fn motion(&self) -> u16 {
        self.state.motion
    }
    pub(super) fn frame(&self) -> u32 {
        self.state.frame
    }
    pub fn free(&self) -> bool {
        self.state.lock == 0 && self.state.health > 0
    }
    pub fn stunned(&self) -> bool {
        matches!(self.state.motion, 32 | 36 | 40 | 64 | 65 | 108 | 110)
    }

    pub(super) fn body(&self) -> Vec<Sweep> {
        let p = self.joints();
        [1, 5].map(|i| Sweep { from: p[i], to: p[i], radius: 0.21 }).to_vec()
    }

    pub(super) fn view(&self) -> View {
        let s = &self.state;
        let joints = self.joints();
        let sphere = |i: usize, radius| Sweep { from: s.previous[i], to: joints[i], radius };
        // The BR3 rig has widely spaced knees, wrists and ankles. Join the
        // pivots with overlapping samples so a point strike cannot pass
        // through the middle of a shin, forearm or upper arm. Keep these
        // separate from the two torso volumes used for body separation.
        let mut hurt = Vec::with_capacity(56);
        for (a, b, ra, rb) in [
            (1, 4, 0.19, 0.18),
            (4, 5, 0.18, 0.19),
            (5, 6, 0.19, 0.16),
            (8, 12, 0.12, 0.12),
            (8, 9, 0.12, 0.095),
            (9, 10, 0.095, 0.095),
            (12, 13, 0.12, 0.095),
            (13, 14, 0.095, 0.095),
            (15, 16, 0.13, 0.115),
            (16, 17, 0.115, 0.10),
            (18, 19, 0.13, 0.115),
            (19, 20, 0.115, 0.10),
        ] {
            hurt.extend(sphere(a, ra).along(sphere(b, rb)));
        }
        let mut v = View {
            position: s.position,
            forward: s.forward,
            health: s.health,
            head: Some(joints[6]),
            guard: matches!(s.motion, 28 | 32 | 36) || (s.motion == 16 && s.lock == 0),
            crouch: matches!(s.motion, 16 | 36 | 147 | 163),
            down: matches!(s.motion, 40 | 108),
            invulnerable: self.changing() || (s.motion == 110 && s.frame < 10),
            attacking: self.clip().strike.is_some_and(|a| !s.connected && s.frame <= a.peak + 2),
            hurt,
            ..Default::default()
        };
        if let Some(a) = self.clip().strike.filter(|a| !s.connected && s.frame <= a.peak + 2) {
            let damage = if s.beast { a.damage * 5 / 4 } else { a.damage };
            let mut attack = Attack {
                name: format!("br3_{}{:03}", if s.beast { "beast_" } else { "" }, s.motion),
                level: a.level,
                damage,
                native_damage: damage / 50,
                impulses: None,
                turn: None,
                limb: a.limb as u32,
                stun: if a.heavy { 24 } else { 15 },
                counter_stun: 26,
                guard_stun: 9,
                counter_percent: 125,
                knockdown: a.heavy,
                counter_knockdown: a.heavy || a.level == Level::Low,
                rise: None,
                unblockable: false,
                volumes: vec![],
            };
            let until = a.peak.saturating_sub(2 + s.frame);
            if until == 0 {
                // A folding kick or punch can connect along the shin or
                // forearm before the ankle or wrist reaches the target.
                let base = sphere(a.limb - 1, 0.095);
                let tip = sphere(a.limb, if a.limb >= 17 { 0.16 } else { 0.13 });
                attack.volumes.extend(tip.along(base));
                v.attack = Some(attack);
            } else {
                v.windup = Some((attack, until));
            }
        }
        v
    }

    fn is_scene(id: u16) -> bool {
        matches!(id, 240..=245 | 252 | 253)
    }

    pub fn presenting(&self) -> bool {
        Self::is_scene(self.state.motion)
    }

    fn start(&mut self, id: u16, lock: u32) {
        let s = &mut self.state;
        s.transition = (s.motion != id && !Self::is_scene(id) && !Self::is_scene(s.motion)).then_some(Transition {
            motion: s.motion,
            frame: s.frame,
            ticks: if matches!(id, 32 | 36 | 40 | 64 | 65 | 108) { 3 } else { 5 },
        });
        self.state.motion = id;
        self.state.frame = 0;
        self.state.lock = lock;
        self.state.connected = false;
    }

    fn advance_pose(&mut self, looping: bool) {
        self.state.frame += 1;
        if looping {
            self.state.frame %= self.clip().poses.len() as u32;
        }
        if self.state.frame == 0 || self.state.transition.is_some_and(|t| self.state.frame + 1 >= u32::from(t.ticks)) {
            self.state.transition = None;
        }
    }

    pub(super) fn pose_step(&mut self) {
        self.state.previous = self.joints();
        if self.presenting() {
            self.scene_step();
        } else {
            self.advance_pose(true);
        }
    }

    pub(super) fn stance(&mut self) {
        self.start(0, 0);
    }

    pub(super) fn connected(&mut self, strength: i32, blocked: bool) {
        // 0x13dd9c and 0x13aab4 round the contact and clean hit awards separately.
        if !self.state.connected && !self.beast() {
            self.adjust((strength / 8 + if blocked { 0 } else { strength / 2 }) * 60);
        }
        self.state.connected = true;
    }

    pub(super) fn hit(&mut self, h: &Contact, other: &View) {
        let dir = (self.state.position - other.position).with_y(0.).normalize_or(-self.state.forward);
        let crouch = self.view().crouch;
        self.state.push = dir
            * if h.blocked {
                0.018
            } else if h.attack.knockdown {
                0.095
            } else {
                0.042
            };
        if h.blocked {
            let guard = if crouch { 36 } else { 32 };
            let contact = (h.attack.damage / HP_SCALE / 8) * 60;
            let bonus = if self.motion() == guard { 0 } else { 360 };
            self.adjust(if self.beast() { -contact } else { contact + bonus });
            self.start(guard, h.attack.guard_stun.max(1));
        } else {
            self.take_damage(h.attack.damage);
            self.state.health = (self.state.health - h.attack.damage).max(0);
            if self.state.health == 0 {
                self.start(108, u32::MAX);
            } else if h.attack.knockdown {
                self.break_beast();
                self.start(40, 42);
            } else {
                self.start(if h.attack.damage > 700 { 65 } else { 64 }, h.attack.stun.max(1));
            }
        }
    }

    pub(super) fn step(&mut self, pad: Buttons, other: &View, right: Vec3, phase: Phase) {
        self.state.previous = self.joints();
        // The KO tail still animates the bodies. The result and the
        // next round's starting charge were settled on the last live hit.
        if phase == Phase::Fight && self.state.health > 0 {
            self.tick_gauge();
        }
        self.state.change = self.state.change.map(|t| t + 1).filter(|&t| t < if self.beast() { 76 } else { 16 });
        if self.changing() {
            self.advance_pose(false);
            self.state.lock -= 1;
            return;
        }
        self.state.position += self.state.push;
        self.state.push *= 0.84;
        let transform = pad.p && pad.k;
        let pressed = transform && !self.state.transform_held;
        self.state.transform_held = transform;
        if !self.free() {
            let prev = self.pose().slots[1].z;
            self.advance_pose(false);
            self.state.lock = self.state.lock.saturating_sub(1);
            if self.clip().strike.is_some() {
                let dz = (self.pose().slots[1].z - prev).clamp(-0.055, 0.075);
                self.state.position += self.state.forward * dz;
            }
            if self.state.motion == 40 && self.state.lock == 0 {
                self.start(110, 30);
            }
            return;
        }
        self.state.forward = (other.position - self.state.position).with_y(0.).normalize_or(self.state.forward);
        let forward = if self.state.forward.dot(right) > 0. { pad.right } else { pad.left };
        let back = if self.state.forward.dot(right) > 0. { pad.left } else { pad.right };
        if self.hyper() && self.spent() {
            self.break_beast();
        }
        if pressed && self.can_transform() {
            self.state.hyper = pad.g && self.energy() == FULL;
            self.state.beast = true;
            self.start(26, CHANGE_TICKS - 1);
            self.state.change = Some(0);
            self.state.previous = self.joints();
            return;
        }
        if !transform && (pad.p || pad.k) && !pad.g {
            let id = match (pad.p, pad.down, forward) {
                (true, true, _) => 147,
                (true, _, true) => 146,
                (true, _, _) => 144,
                (false, true, _) => 163,
                (false, _, true) => 162,
                (false, _, _) => 160,
            };
            self.start(id, 0);
            self.state.lock = self.clip().poses.len() as u32;
            return;
        }
        let id = if pad.down {
            16
        } else if pad.g {
            28
        } else if forward {
            1
        } else if back {
            2
        } else {
            0
        };
        if self.state.motion == id {
            self.pose_step();
        } else {
            self.start(id, 0);
        }
        match id {
            1 => self.state.position += self.state.forward * 0.041,
            2 => self.state.position -= self.state.forward * 0.032,
            0 if pad.up => self.state.position += self.state.forward.cross(Vec3::Y) * 0.035,
            _ => {}
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use kumite_sim::crossover::contacts;

    // Two mirrored synthetic skeletons, with extension on frame 7. No converted data in the test.
    fn fighter() -> Fighter {
        Fighter::load("YUG", [vec![], vec![]], |beast, _| {
            Ok((0..18)
                .map(|i| {
                    let mut slots = [Vec3::Y; 21];
                    slots[if beast { 10 } else { 14 }].z = if i == 7 { 0.8 } else { 0.1 };
                    Pose { slots, skin: vec![Mat4::IDENTITY] }
                })
                .collect())
        })
        .unwrap()
    }

    fn target() -> View {
        let position = Vec3::NEG_X;
        let p = position + Vec3::Y;
        View { position, forward: Vec3::X, health: 10000, hurt: vec![Sweep { from: p, to: p, radius: 0.2 }], ..Default::default() }
    }

    fn performer(code: &str) -> Fighter {
        Fighter::load(code, [vec![], vec![]], |_, _| Ok((0..160).map(|i| Pose { slots: [Vec3::new(0., 1., i as f32 / 100.); 21], skin: vec![] }).collect())).unwrap()
    }

    #[test]
    fn entrance_travels_from_the_first_sample_and_holds_the_landing() {
        let mut b = performer("BUS");
        let floor = Vec3::new(3., 1.07, -2.);
        assert_eq!(b.entrance(floor, Vec3::X), 160);
        assert_eq!(b.motion(), 241);
        for _ in 0..170 {
            b.pose_step();
        }
        assert!(b.joints()[1].abs_diff_eq(floor + Vec3::Y + Vec3::X * 1.59, 0.0001));
        b.reset(floor, floor + Vec3::X);
        b.pose_step();
        assert!(!b.presenting());
        assert_eq!(b.joints()[1], floor + Vec3::Y);
    }

    #[test]
    fn yugo_continues_the_winning_spin_on_the_human_rig_at_tick_46() {
        let mut b = performer("YUG");
        b.entrance(Vec3::ZERO, Vec3::Z);
        assert_eq!(b.voice(), Some(23));
        b.reset(Vec3::ZERO, Vec3::Z);
        b.state.beast = true;
        b.state.change = Some(10);
        b.victory(Vec3::ZERO, Vec3::Z, true);
        for t in 0..160 {
            assert_eq!(b.motion(), 245);
            assert_eq!(b.motion_frame(), t);
            assert_eq!(b.shown_beast(), t < 46);
            assert_eq!(b.change_frame() == Some(0), t == 46);
            assert_eq!(b.voice(), (t == 137).then_some(15));
            assert_eq!(b.energy(), READY);
            assert!(!b.changing());
            assert!((b.joints()[1].z - t as f32 / 100.).abs() < 0.0001);
            b.pose_step();
        }
    }

    #[test]
    fn every_round_pose_preserves_form_and_charge_for_the_next_round() {
        for code in ["ALI", "BAK", "BUS", "GAD", "JEN", "LON", "MAR", "RON", "SHU", "STU", "ULI", "YUG", "MBA", "URA"] {
            let mut b = performer(code);
            for beast in [false, true] {
                b.state.beast = beast;
                b.state.gauge = 4567;
                b.victory(Vec3::ZERO, Vec3::Z, false);
                assert_eq!(b.motion(), if beast { 253 } else { 252 });
                for _ in 0..160 {
                    b.pose_step();
                }
                b.next_round(Vec3::ZERO, Vec3::Z);
                assert_eq!(b.beast(), beast);
                assert_eq!(b.energy(), 4567);
                assert_eq!(b.motion(), 0);
                b.victory(Vec3::ZERO, Vec3::Z, true);
                assert!(if beast { matches!(b.motion(), 244 | 245) } else { matches!(b.motion(), 242 | 243) });
                for _ in 0..160 {
                    b.pose_step();
                }
                assert_eq!(b.beast(), beast && matches!(code, "BAK" | "BUS" | "LON" | "MAR" | "STU" | "MBA" | "URA"));
            }
        }
    }

    #[test]
    fn crouch_blends_visually_and_restores_the_same_replay_sample() {
        let mut b = Fighter::load("YUG", [vec![Bone::default()], vec![Bone::default()]], |_, id| {
            let h = if id == 16 { 0.5 } else { 1.0 };
            Ok((0..16).map(|_| Pose { slots: [Vec3::Y * h; 21], skin: vec![Mat4::from_translation(Vec3::Y * h)] }).collect())
        })
        .unwrap();
        let crouch = Buttons { down: true, ..Default::default() };
        let other = target();
        let mut heights = vec![1.0];
        for _ in 0..5 {
            b.step(crouch, &other, Vec3::X, Phase::Fight);
            heights.push(b.skin(None)[0].w_axis.y);
            assert!(b.view().crouch);
            let view = b.view();
            assert_eq!(view.head.unwrap().y, *heights.last().unwrap());
            assert_eq!(view.hurt[0].to.y, *heights.last().unwrap());
            assert_eq!(view.hurt[0].from.y, heights[heights.len() - 2]);
        }
        assert!(heights.windows(2).all(|w| w[0] > w[1]));
        assert_eq!(heights[5], 0.5);
        b.step(Buttons::default(), &other, Vec3::X, Phase::Fight);
        let snapshot = b.state;
        let shown = b.skin(None);
        assert!(shown[0].w_axis.y > 0.5 && shown[0].w_axis.y < 1.);
        for _ in 0..20 {
            b.step(Buttons::default(), &other, Vec3::X, Phase::Fight);
        }
        assert_eq!(b.skin(None)[0].w_axis.y, 1.);
        b.state = snapshot;
        assert_eq!(b.skin(None), shown);
    }

    #[test]
    fn punch_tracks_the_moving_wrist_and_connects_once() {
        let mut b = fighter();
        let other = target();
        b.step(Buttons { p: true, ..Default::default() }, &other, Vec3::X, Phase::Fight);
        assert!(b.view().windup.is_some());
        let mut hits = 0;
        for _ in 0..19 {
            b.step(Buttons::default(), &other, Vec3::X, Phase::Fight);
            let hit = contacts([&other, &b.view()]);
            if let Some(h) = hit.first() {
                assert_eq!(h.attack.limb, 14);
                assert_eq!(b.frame(), 7);
                hits += 1;
                b.connected(8, false);
            }
        }
        assert_eq!(hits, 1);
        assert!(b.free());
    }

    #[test]
    fn late_punch_and_leading_knee_win_over_a_planted_foot() {
        let mut poses: Vec<_> = (0..48).map(|_| Pose { slots: [Vec3::Y; 21], skin: vec![] }).collect();
        poses[3].slots[20] = Vec3::new(0., 0.05, 0.8);
        poses[40].slots[14].z = 0.72;
        poses[41].slots[16] = Vec3::new(0., 1.05, 0.57);
        let punch = Strike::measure(146, &poses).unwrap();
        let kick = Strike::measure(160, &poses).unwrap();
        assert_eq!((punch.limb, punch.peak), (14, 40));
        assert_eq!((kick.limb, kick.peak), (17, 41));
    }

    #[test]
    fn coverage_follows_the_whole_arm_without_extending_past_the_hand() {
        let b = Fighter::load("YUG", [vec![], vec![]], |_, _| {
            let mut slots = [Vec3::Y; 21];
            slots[13].z = 0.3;
            slots[14].z = 0.6;
            Ok(vec![Pose { slots, skin: vec![] }])
        })
        .unwrap();
        let body = b.view();
        let touches = |reach: f32| {
            let point = Vec3::Y + body.forward * reach;
            body.hurt.iter().any(|h| h.to.distance(point) <= h.radius)
        };
        for i in 0..=60 {
            assert!(touches(i as f32 / 100.));
        }
        assert!(!touches(0.75));
    }

    #[test]
    fn recovery_has_no_live_strike_or_counter_bonus() {
        let mut b = fighter();
        b.start(144, 18);
        b.state.frame = 7;
        assert!(b.view().attacking && b.view().attack.is_some());
        b.state.frame = 10;
        assert!(!b.view().attacking && b.view().attack.is_none());
        b.state.frame = 7;
        b.connected(8, false);
        assert!(!b.view().attacking && b.view().attack.is_none());
    }

    #[test]
    fn normal_beast_stays_until_damage_breaks_the_gauge() {
        let mut b = fighter();
        let pad = Buttons { p: true, k: true, ..Default::default() };
        b.step(pad, &target(), Vec3::X, Phase::Fight);
        assert!(b.beast());
        assert_eq!(b.energy(), READY + 1);
        for t in 0..CHANGE_TICKS {
            assert_eq!(b.change_frame(), Some(t));
            assert_eq!(b.motion(), 26);
            assert_eq!(b.shown_beast(), matches!(t, 24 | 25 | 28 | 29 | 32 | 33 | 36 | 37 | 40 | 41 | 44 | 45 | 48));
            assert_eq!(b.gauge_beast(), t >= 24);
            assert_eq!(b.energy(), READY + (t as i32 + 1).min(25));
            if t + 1 < CHANGE_TICKS {
                b.step(pad, &target(), Vec3::X, Phase::Fight);
            }
        }
        assert!(!b.changing());
        for _ in 0..2 * FULL {
            b.step(pad, &target(), Vec3::X, Phase::Fight);
        }
        assert!(b.beast());
        assert_eq!(b.energy(), READY + 25);
        b.take_damage(64 * HP_SCALE);
        assert_eq!(b.energy(), 25);
        b.take_damage(HP_SCALE);
        b.step(pad, &target(), Vec3::X, Phase::Fight);
        assert!(b.beast());
        assert_eq!(b.energy(), EXHAUSTED);
        let victim = View { down: true, ..b.view() };
        b.release(&victim);
        assert!(!b.beast());
        assert_eq!(b.energy(), 0);
        for _ in 0..READY {
            b.step(pad, &target(), Vec3::X, Phase::Fight);
        }
        assert!(b.can_transform());
        b.step(Buttons::default(), &target(), Vec3::X, Phase::Fight);
        b.step(pad, &target(), Vec3::X, Phase::Fight);
        assert!(b.beast());
        b.reset(Vec3::ZERO, Vec3::X);
        assert!(!b.beast());
        assert_eq!(b.view().forward, Vec3::X);
    }

    #[test]
    fn beast_recovers_only_the_recoverable_damage_and_carries_to_next_round() {
        let mut b = fighter();
        b.state.beast = true;
        let mut victim = b.view();
        victim.health -= 10 * HP_SCALE;
        b.partner(&victim);
        b.partner(&victim);
        assert_eq!(b.energy(), READY - 1200);
        for _ in 0..25 {
            b.tick_gauge();
        }
        assert_eq!(b.state.health, victim.health);
        b.tick_gauge();
        assert_eq!(b.state.health, victim.health + HP_SCALE);
        for _ in 0..180 {
            b.tick_gauge();
        }
        assert_eq!(b.state.health, 10000 - 6 * HP_SCALE);
        b.next_round(Vec3::ZERO, Vec3::X);
        assert!(b.beast());
        assert_eq!(b.energy(), READY - 1200);
        assert_eq!(b.state.health, 10000);
    }

    #[test]
    fn ko_animation_cannot_heal_the_winner_or_change_the_next_charge() {
        for (beast, hyper) in [(false, false), (true, false), (true, true)] {
            let mut b = fighter();
            b.state.health = 4500;
            b.state.recoverable = 500;
            b.state.beast = beast;
            b.state.hyper = hyper;
            b.start(144, 15);
            let before = b.energy();
            for _ in 0..90 {
                b.step(Buttons::default(), &target(), Vec3::X, Phase::Ko);
            }
            assert!(b.free());
            assert_eq!(b.view().health, 4500);
            assert_eq!(b.energy(), before);
            b.next_round(Vec3::ZERO, Vec3::X);
            assert_eq!(b.energy(), if hyper { SPENT } else { before });
        }
    }

    #[test]
    fn native_gauge_awards_and_low_health_multiplier() {
        let mut b = fighter();
        assert_eq!(b.energy(), READY);
        // Bakuryu's standing punch (strength 8), clean and guarded.
        b.connected(8, false);
        assert_eq!(b.energy(), READY + 300);
        b.connected(8, false);
        assert_eq!(b.energy(), READY + 300);
        b.start(144, 0);
        b.connected(8, true);
        assert_eq!(b.energy(), READY + 360);
        b.take_damage(8 * HP_SCALE);
        assert_eq!(b.energy(), READY + 480);
        b.state.health = 1901;
        b.tick_gauge();
        b.state.health = 1900;
        b.tick_gauge();
        b.take_damage(8 * HP_SCALE);
        assert_eq!(b.energy(), READY + 844);
        b.next_round(Vec3::ZERO, Vec3::X);
        assert_eq!(b.energy(), READY + 844);
        assert_eq!(b.state.health, 10000);
        b.adjust(FULL);
        assert_eq!(b.energy(), FULL);
        b.state.beast = true;
        b.state.gauge = 120;
        b.take_damage(HP_SCALE);
        assert_eq!(b.energy(), 0);
        b.tick_gauge();
        assert!(b.beast());
    }

    #[test]
    fn hyper_drain_waits_for_change_and_locks_out_until_rematch() {
        let mut b = fighter();
        b.adjust(FULL);
        let pad = Buttons { p: true, k: true, g: true, ..Default::default() };
        for _ in 0..CHANGE_TICKS {
            b.step(pad, &target(), Vec3::X, Phase::Fight);
        }
        assert!(b.hyper());
        b.take_damage(600);
        assert_eq!(b.energy(), FULL);
        for n in 1..=FULL / 21 {
            b.step(pad, &target(), Vec3::X, Phase::Fight);
            assert_eq!(b.energy(), FULL - 21 * n);
        }
        b.step(pad, &target(), Vec3::X, Phase::Fight);
        assert!(!b.beast() && b.spent());
        b.next_round(Vec3::ZERO, Vec3::X);
        b.adjust(FULL);
        b.tick_gauge();
        assert!(b.spent());
        b.reset(Vec3::ZERO, Vec3::X);
        assert_eq!(b.energy(), READY);
    }

    #[test]
    fn guard_respects_height_and_knockdown_recovers() {
        let mut b = fighter();
        let mut other = target();
        b.step(Buttons { g: true, ..Default::default() }, &other, Vec3::X, Phase::Fight);
        let mut attacker = fighter();
        attacker.start(146, 12);
        attacker.state.frame = 7;
        let mut a = attacker.view().attack.unwrap();
        a.volumes = b.view().hurt;
        other.attack = Some(a);
        let hit = contacts([&other, &b.view()]).remove(0);
        assert!(hit.blocked);
        let before = b.energy();
        b.hit(&hit, &other);
        assert_eq!(b.energy(), before + 360 + 120);
        assert_eq!(b.view().health, 10000);
        for _ in 0..12 {
            b.step(Buttons { down: true, g: true, ..Default::default() }, &other, Vec3::X, Phase::Fight);
        }
        let hit = contacts([&other, &b.view()]).remove(0);
        assert!(!hit.blocked);
        b.hit(&hit, &other);
        assert!(b.view().down);
        for _ in 0..80 {
            b.step(Buttons::default(), &other, Vec3::X, Phase::Fight);
        }
        assert!(b.free() && !b.view().down && b.view().health < 10000);
    }
}
