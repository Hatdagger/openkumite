//! BR3 fighter adapter. Runtime frames own their pose and contact data.
//! The crossover owns the clock, contact resolution, arena and health scale.
mod native;
mod presentation;
use super::{Buttons, Contact, Phase, Result, Vec3, View};
use anyhow::ensure;
use glam::Mat4;
use kumite_sim::crossover::{Attack, Level, Sweep};
use presentation::Presentation;
use std::{collections::BTreeMap, sync::Arc};

/// One native move effect, in the same metre space as the fighter's live
/// skin. Kept with the presentation sample so replay needs no running VM.
pub struct AttackEffect {
    pub set: [u8; 3],
    pub id: u16,
    pub matrices: Vec<Mat4>,
    pub hidden: Vec<bool>,
    pub part: Option<u32>,
    pub additive: bool,
    pub alpha: f32,
}

/// Slots in the BR3 skeleton are stable across costumes. The glTF joint indices are not.
pub struct Pose {
    pub slots: [Vec3; 21],
    pub skin: Vec<Mat4>,
}

struct Clip {
    poses: Vec<Pose>,
}

/// The same previous sample and blend drive the skin, contacts and replay.
#[derive(Clone, Copy)]
struct Transition {
    motion: u16,
    frame: u32,
    ticks: u8,
}

#[derive(Clone, Default)]
pub(super) struct State {
    live: Option<Arc<native::Sample>>,
    transition: Option<Transition>,
    pub position: Vec3,
    forward: Vec3,
    health: i32,
    motion: u16,
    frame: u32,
    lock: u32,
    connected: bool,
    last_hurt: Vec<Sweep>,
    // Age of BR3's form effect, including the sparks after control returns.
    change: Option<u32>,
    beast: bool,
    hyper: bool,
    gauge: i32,
    gauge_frame: u32,
    previous: [Vec3; 21],
}

/// Native gauge units (BR3 0x13d558 / 0x13d6c0). A pending reversion
/// and a spent Hyper Beast have distinct sentinel values.
pub const READY: i32 = 0x1e00;
pub const FULL: i32 = 0x3bff;
const EXHAUSTED: i32 = -1;
const SPENT: i32 = -2;
pub(super) const HP_SCALE: i32 = 10000 / 200;

/// Palette entry for paired moves authored on the opponent's rig.
#[derive(Clone, Copy, Default)]
pub struct Bone {
    pub slot: Option<usize>,
    pub parent: Option<usize>,
    pub inverse_bind: Mat4,
}

pub struct Fighter {
    runtime: Option<native::Runtime>,
    presentation: Presentation,
    bones: [Vec<Bone>; 2],
    forms: [BTreeMap<u16, Clip>; 2],
    pub(super) state: State,
}

impl State {
    fn advance_change(&mut self, transforming: bool) {
        self.change = self.change.map(|t| t + 1).filter(|&t| t < if transforming { 76 } else { 16 });
    }
}

impl Fighter {
    pub fn load(vm: Box<crate::bloody_roar::fight::br3::Machine>, code: &str, costume: u8, bones: [Vec<Bone>; 2], sample: impl FnMut(bool, u16) -> Result<Vec<Pose>>) -> Result<Self> {
        let mut fighter = Self::scenes(code, bones, sample)?;
        fighter.runtime = Some(native::Runtime::load(vm, code, costume)?);
        Ok(fighter)
    }
    fn scenes(code: &str, bones: [Vec<Bone>; 2], mut sample: impl FnMut(bool, u16) -> Result<Vec<Pose>>) -> Result<Self> {
        let presentation = Presentation::new(code)?;
        let mut forms = [BTreeMap::new(), BTreeMap::new()];
        for (i, form) in forms.iter_mut().enumerate() {
            for id in [0, 40, 108, 110].into_iter().chain(presentation.clips(i == 1)) {
                let poses = sample(i == 1, id)?;
                ensure!(!poses.is_empty(), "BR3 motion {id} has no frames");
                form.insert(id, Clip { poses });
            }
        }
        let mut fighter = Self { runtime: None, presentation, bones, forms, state: State::default() };
        fighter.reset(Vec3::ZERO, Vec3::NEG_X);
        Ok(fighter)
    }

    /// Training: full health again, in the adapter and the native task's lost life.
    pub(super) fn restore_health(&mut self) {
        self.state.health = 10000;
        if let Some(rt) = &mut self.runtime {
            rt.restore_health(10000);
        }
    }
    pub(super) fn reset(&mut self, position: Vec3, other: Vec3) {
        self.start_round(position, other, false, READY, false);
    }

    fn start_round(&mut self, position: Vec3, other: Vec3, beast: bool, gauge: i32, resume: bool) {
        self.state = State { position, forward: (other - position).with_y(0.).normalize_or(Vec3::NEG_X), health: 10000, beast, gauge, ..Default::default() };
        if let Some(rt) = &mut self.runtime {
            rt.reset(beast, false, gauge, resume);
        }
        self.state.previous = self.joints();
    }

    pub(super) fn next_round(&mut self, position: Vec3, other: Vec3) {
        // BR3 0x136c78 keeps a normal Beast between rounds. Hyper
        // expires even if the round ended before its timer did.
        let beast = self.beast() && !self.hyper();
        let energy = if self.hyper() || self.spent() { SPENT } else { self.energy().max(0) };
        self.start_round(position, other, beast, energy, true);
    }

    fn clip(&self) -> &Clip {
        &self.forms[usize::from(self.shown_beast())][&self.state.motion]
    }

    fn pose(&self) -> &Pose {
        if let Some(l) = self.state.live.as_deref() {
            return &l.pose;
        }
        let frames = &self.clip().poses;
        &frames[(self.state.frame as usize).min(frames.len() - 1)]
    }

    fn placement(&self) -> Mat4 {
        if self.state.live.is_some() {
            return Mat4::from_translation(self.state.position);
        }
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
        if let Some(rt) = &mut self.runtime {
            self.state.gauge = rt.partner_damage(self.state.health - victim.health);
        }
        self.state.health = victim.health;
        self.state.forward = victim.forward;

        self.state.transition = None;
        self.state.previous = self.joints();
    }

    /// Remaining health in basis points (a tag or team battle's carried health).
    pub(super) fn set_health(&mut self, health: i32) {
        self.state.health = health;
    }
    pub(super) fn release(&mut self, victim: &View) {
        self.partner(victim);
        if victim.down && self.beast() && self.energy() == EXHAUSTED {
            // A throw is driven by the other game. The native task never
            // sees this form transition, so start its return cue here.
            self.state.beast = false;
            self.state.change = Some(0);
            self.state.gauge = 0;
        }
        if let Some(rt) = &mut self.runtime {
            rt.reset(self.state.beast, self.state.hyper, self.state.gauge, true);
            rt.restore_health(self.state.health);
        }
        if victim.health <= 0 {
            self.start(108, u32::MAX);
        } else if victim.down {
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
    pub fn shown_beast(&self) -> bool {
        self.state.live.as_ref().map_or(self.beast(), |l| l.form)
    }

    pub fn change_frame(&self) -> Option<u32> {
        self.state.change
    }

    pub fn changing(&self) -> bool {
        self.state.live.as_ref().is_some_and(|l| l.action == 0xbe)
    }

    pub fn attack_effects(&self) -> &[AttackEffect] {
        self.state.live.as_ref().map_or(&[], |s| &s.effects)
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
        self.beast()
    }

    pub fn set_cpu(&mut self, active: bool) {
        if let Some(r) = &mut self.runtime {
            r.cpu = active;
        }
    }
    pub fn decisions(&self) -> super::sparring::Decisions {
        self.runtime.as_ref().map(|r| r.decisions).unwrap_or_default()
    }
    pub fn tick_rate(&self) -> u32 {
        self.runtime.as_ref().map_or(60, native::Runtime::tick_rate)
    }

    pub fn action(&self) -> Option<u32> {
        self.state.live.as_ref().map(|l| l.action)
    }

    pub fn motion(&self) -> u16 {
        self.state.motion
    }
    pub(super) fn frame(&self) -> u32 {
        self.state.frame
    }
    pub fn free(&self) -> bool {
        self.state.lock == 0 && self.state.health > 0 && self.state.live.as_ref().is_none_or(|l| l.free)
    }
    pub fn stunned(&self) -> bool {
        self.state.live.as_ref().map_or(matches!(self.state.motion, 40 | 108 | 110), |l| l.stunned)
    }

    pub(super) fn body(&self) -> Vec<Sweep> {
        let p = self.joints();
        [1, 5].map(|i| Sweep { from: p[i], to: p[i], radius: 0.21 }).to_vec()
    }

    pub(super) fn view(&self) -> View {
        let s = &self.state;
        let joints = self.joints();
        if let Some(l) = s.live.as_deref() {
            let mut v = l.view.clone();
            v.position = s.position;
            v.forward = s.forward;
            v.health = s.health;
            v.head = Some(joints[6]);
            for h in &mut v.hurt {
                h.to += s.position;
                h.from = h.to;
            }
            v.sweep_from(&s.last_hurt);
            if s.connected || s.health <= 0 {
                v.attack = None;
                v.windup = None;
                v.attacking = false;
            }
            if let Some(a) = &mut v.attack {
                for h in &mut a.volumes {
                    h.to += s.position;
                    h.from += s.position;
                }
            }
            return v;
        }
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
        View {
            position: s.position,
            forward: s.forward,
            health: s.health,
            head: Some(joints[6]),
            down: matches!(s.motion, 40 | 108),
            invulnerable: s.motion == 110 && s.frame < 10,
            hurt,
            ..Default::default()
        }
    }

    fn is_scene(id: u16) -> bool {
        matches!(id, 240..=245 | 252 | 253)
    }

    pub fn presenting(&self) -> bool {
        self.state.live.is_none() && Self::is_scene(self.state.motion)
    }

    fn start(&mut self, id: u16, lock: u32) {
        let s = &mut self.state;
        let sampled = s.live.take().is_none();
        s.transition = (sampled && s.motion != id && !Self::is_scene(id) && !Self::is_scene(s.motion)).then_some(Transition {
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
        if self.state.live.is_some() {
            return;
        }
        if self.presenting() {
            self.scene_step();
        } else {
            self.advance_pose(true);
        }
    }

    pub(super) fn stance(&mut self) {
        self.start(0, 0);
    }

    pub(super) fn connected(&mut self, h: &mut Contact) {
        if let Some(rt) = &mut self.runtime {
            rt.connected(h);
        }
        self.state.connected = true;
    }

    pub(super) fn hit(&mut self, h: &Contact, _other: &View) {
        if let Some(rt) = &mut self.runtime {
            rt.hit(h);
        }
        if !h.blocked {
            self.state.health = (self.state.health - h.attack.damage).max(0);
        }
        self.state.connected = true;
        if self.state.health == 0 {
            self.state.change = None;
            self.start(108, u32::MAX);
        }
    }

    pub(super) fn step(&mut self, pad: Buttons, other: &View, right: Vec3, phase: Phase) {
        self.state.previous = self.joints();
        if self.state.live.is_none() && self.state.lock > 0 {
            self.advance_pose(false);
            self.state.advance_change(self.state.beast);
            self.state.lock = self.state.lock.saturating_sub(1);
            return;
        }
        let last = self.state.live.as_ref().map_or_else(Vec::new, |sample| sample.view.hurt.iter().map(|h| Sweep { to: h.to + self.state.position, ..*h }).collect());
        if let Some(rt) = &mut self.runtime {
            self.state.last_hurt = last;
            rt.step(&mut self.state, &self.bones, pad, other, right, phase);
        }
    }
}

pub(super) struct Checkpoint {
    state: State,
    live: Option<native::Checkpoint>,
}
impl Fighter {
    pub(super) fn checkpoint(&self) -> Checkpoint {
        Checkpoint { state: self.state.clone(), live: self.runtime.as_ref().map(native::Runtime::checkpoint) }
    }
    pub(super) fn rewind(&mut self, s: &Checkpoint) {
        self.state.clone_from(&s.state);
        if let (Some(rt), Some(saved)) = (&mut self.runtime, &s.live) {
            rt.rewind(saved);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(super) mod tests {
    use super::*;

    pub(in crate::crossover) fn performer(code: &str) -> Fighter {
        Fighter::scenes(code, [vec![], vec![]], |_, _| Ok((0..160).map(|i| Pose { slots: [Vec3::new(0., 1., i as f32 / 100.); 21], skin: vec![] }).collect())).unwrap()
    }
    /// A fighter's health, for tests elsewhere in the crossover.
    pub(in crate::crossover) fn set_health(f: &mut Fighter, health: i32) {
        f.state.health = health;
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
    fn exhausted_beast_fires_one_return_effect_during_throw_recovery() {
        let mut b = performer("JEN");
        let fallen = View { down: true, health: 6000, forward: Vec3::Z, ..Default::default() };
        b.state.beast = true;
        b.state.gauge = EXHAUSTED;
        b.release(&fallen);
        assert!(!b.shown_beast());
        assert_eq!(b.energy(), 0);
        for tick in 0..30 {
            assert_eq!(b.change_frame(), (tick < 16).then_some(tick));
            b.step(Buttons::default(), &fallen, Vec3::X, Phase::Fight);
        }
        b.release(&fallen);
        assert_eq!(b.change_frame(), None);
        b.state.beast = true;
        b.state.gauge = 1;
        b.release(&fallen);
        assert!(b.shown_beast());
        assert_eq!(b.change_frame(), None);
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
}
