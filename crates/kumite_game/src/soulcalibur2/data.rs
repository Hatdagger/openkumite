//! Binding the US version's action, motion and impact tables to the playable subset.
use super::{
    commands::{Commands, Scripts},
    routes::{Link, MotionClock, PoseTurn},
    Action,
};
use anyhow::{ensure, Context, Result};
use glam::{Mat4, Quat, Vec3};
use ok_soulcalibur2_converter::{
    archive::sections,
    fighter_slot,
    motion::{Bank, Clip, Pose},
    FIGHTER_IDS,
};
use std::{f32::consts::TAU, path::Path};

pub fn record(root: &Path, group: usize, slot: usize) -> Result<Vec<u8>> {
    let path = root.join(format!("olk/{group}-{slot}.bin"));
    kumite_fs::read(&path).with_context(|| format!("Missing Soulcalibur II record {group}/{slot}"))
}
pub fn roster(root: &Path) -> Result<Vec<String>> {
    let manifest: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("sc2.json"))?)?;
    ensure!(manifest["version"] == 1 && manifest["serial"] == ok_soulcalibur2_converter::SERIAL, "Expected a Soulcalibur II US pack");
    FIGHTER_IDS
        .iter()
        .enumerate()
        .map(|(i, &id)| {
            let f = &manifest["fighters"][i];
            ensure!(f["id"] == id && f["slot"] == fighter_slot(i), "invalid fighter index");
            Ok(f["name"].as_str().context("missing name")?.to_owned())
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Attachment {
    parent: u8,
    position: Vec3,
    rotation: Quat,
}
impl Attachment {
    fn blend(a: Option<Self>, b: Option<Self>, t: f32) -> Option<Self> {
        // Parent changes put the two keys in different coordinate spaces.
        match (a, b) {
            (Some(a), Some(b)) if a.parent == b.parent => Some(Self { parent: a.parent, position: a.position.lerp(b.position, t), rotation: a.rotation.slerp(b.rotation, t) }),
            _ if t < 0.5 => a,
            _ => b,
        }
    }
    fn matrix(self, world: Mat4, root: Mat4, body: &[Mat4], earlier: &[Mat4]) -> Option<Mat4> {
        // In motion space the two root channels precede 21 body joints.
        // A chain such as Ivy's can refer back to an earlier weapon link.
        let parent = match self.parent {
            0 => world,
            1 => root,
            2..=22 => *body.get(usize::from(self.parent - 2))?,
            id => *earlier.get(usize::from(id - 23))?,
        };
        Some(parent * Mat4::from_rotation_translation(self.rotation, self.position))
    }
}

#[derive(Clone)]
pub struct Frame {
    pub pose: Pose,
    weapons: [Option<Attachment>; 3],
}
pub(super) fn body_width(mask: u32) -> usize {
    4 + (2..23).filter(|i| mask & (1 << i) != 0).map(|i| if matches!(i, 8 | 12 | 16 | 20) { 1 } else { 3 }).sum::<usize>()
}
impl Frame {
    fn new(raw: &[i16], clip: &Clip<'_>) -> Result<Self> {
        let mut pose = clip.pose(raw)?;
        // The body joints already include the authored turn. In the US
        // game the parent of the hip keeps the actor's world heading even
        // when the motion heading changes. Use pose.yaw for scripted turns or a change
        // of reference frame during blending (e.g. a throw side swap).
        pose.yaw = 0.;
        let mask = clip.mask;
        let mut weapons = [None; 3];
        let mut p = body_width(mask) + 3 * ((mask >> 23) & 3).count_ones() as usize;
        for (id, weapon) in weapons.iter_mut().enumerate() {
            if mask & (3 << (25 + 2 * id)) != (3 << (25 + 2 * id)) {
                continue;
            }
            let Some(v) = raw.get(p..p + 6) else { break };
            let t = Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32) * clip.translation_scale;
            let angles = Vec3::new(v[3] as f32, v[4] as f32, v[5] as f32) * (TAU / 65536.);
            let (s, c) = angles.y.sin_cos();
            let (y, r) = angles.z.sin_cos();
            *weapon = Some(Attachment { parent: clip.attachment_parents[id], position: t, rotation: Quat::from_axis_angle(Vec3::new(c * r, y, -s * r), angles.x) });
            p += 6;
        }
        Ok(Self { pose, weapons })
    }
    pub fn blend(&self, other: &Self, t: f32) -> Self {
        let mut out = self.clone();
        out.pose.root = self.pose.root.lerp(other.pose.root, t);
        out.pose.yaw += ((other.pose.yaw - self.pose.yaw + TAU * 1.5) % TAU - TAU * 0.5) * t;
        for (i, x) in out.pose.joints.iter_mut().enumerate() {
            if let (Some(a), Some(b)) = (*x, other.pose.joints[i]) {
                *x = Some(a.slerp(b, t))
            }
        }
        out.weapons = std::array::from_fn(|i| Attachment::blend(self.weapons[i], other.weapons[i], t));
        out
    }
    pub(super) fn held_by(&self, parent: u8) -> bool {
        self.weapons.iter().flatten().any(|key| key.parent == parent)
    }
    fn root_matrix(&self, world: Mat4) -> Mat4 {
        world * Mat4::from_translation(Vec3::Y * self.pose.root.y) * Mat4::from_rotation_y(self.pose.yaw)
    }
    // Necrid uses a third motion attachment for collision even when
    // the visible model only has two roots. Never invent an unkeyed tip.
    pub(super) fn extra_attachment(&self, world: Mat4, body: &[Mat4], earlier: &[Mat4]) -> Option<Mat4> {
        self.weapons.get(earlier.len())?.as_ref()?.matrix(world, self.root_matrix(world), body, earlier)
    }
    pub fn weapon_matrices(&self, style: &Style, model: &ok_soulcalibur2_converter::model::Model, world: Mat4, body: &[Mat4]) -> Result<Vec<Mat4>> {
        self.weapon_joints(style, &model.joints, world, body)
    }
    pub(super) fn weapon_joints(&self, style: &Style, joints: &[ok_soulcalibur2_converter::model::Joint], world: Mat4, body: &[Mat4]) -> Result<Vec<Mat4>> {
        let root = self.root_matrix(world);
        let mut out = Vec::with_capacity(joints.len());
        for (i, joint) in joints.iter().enumerate() {
            let key = match i {
                0 | 1 => self.weapons[i].or(style.scabbards[i]),
                2 => style.scabbards[0].or(self.weapons[2]),
                3 => style.scabbards[1],
                _ => None,
            };
            let base = if let Some(m) = key.and_then(|track| track.matrix(world, root, body, &out)) {
                m
            } else if let Some(parent) = joint.parent {
                *out.get(parent).context("invalid weapon rig")?
            } else {
                let palm = body.get(if i == 0 { 7 } else { 11 }).context("missing weapon attachment")?;
                *palm * Mat4::from_rotation_translation(Quat::from_rotation_y(-1.2), Vec3::new(0.06, 0.03, 0.))
            };
            out.push(base * joint.local());
        }
        Ok(out)
    }
    pub fn matrices(&self, model: &ok_soulcalibur2_converter::model::Model, world: Mat4) -> Result<Vec<Mat4>> {
        self.joint_matrices(&model.joints, world)
    }
    pub(super) fn joint_matrices(&self, joints: &[ok_soulcalibur2_converter::model::Joint], world: Mat4) -> Result<Vec<Mat4>> {
        let mut out = Vec::with_capacity(joints.len());
        for (i, b) in joints.iter().enumerate() {
            let mut local = if let Some(Some(q)) = self.pose.joints.get(i) { Mat4::from_rotation_translation(*q, b.translation) } else { b.local() };
            if let Some(parent) = b.parent {
                local = *out.get(parent).context("invalid parent")? * local
            } else {
                local = self.root_matrix(world) * local;
            }
            out.push(local);
        }
        Ok(out)
    }
}

pub struct Animation {
    pub frames: Vec<Frame>,
    pub ticks: usize,
    pub step: usize,
    /// VTB sequence selected by the presentation action, if present.
    pub voice: Option<usize>,
    pub(super) wrists: super::hands::Wrists,
    pub(super) clock: MotionClock,
    hand_events: Vec<(usize, usize, usize)>,
}
impl Animation {
    fn load(bank: &Bank<'_>, id: usize) -> Result<Self> {
        let clip = bank.clip(id)?;
        let frames = clip.samples()?.iter().map(|s| Frame::new(s, &clip)).collect::<Result<_>>()?;
        Ok(Self { frames, clock: MotionClock::default(), ticks: clip.frames, step: clip.step, voice: None, wrists: Default::default(), hand_events: Vec::new() })
    }
    /// Bake the action's clip window and constant playback speed once.
    /// The run script advances a separate, variable clock at runtime.
    fn stride(mut self, record: &[u8], lead: Option<&Animation>) -> Result<Self> {
        let start = half(record, 2)?;
        let end = half(record, 4)?;
        let rate = f32::from_bits(word(record, 12)? as u32);
        ensure!(start <= self.ticks && (1.0..=200.).contains(&rate), "invalid stride start or rate");
        if start == 0 && rate == 100. {
            return Ok(self);
        }
        let duration = half(record, 52)?;
        let count = if duration == 0xfffe { end.saturating_sub(start) } else { duration };
        ensure!((1..=300).contains(&count), "invalid stride window");
        let offset = start * 100;
        let rate = rate.round() as usize;
        let mut root = Vec3::ZERO;
        let mut prev = if start == 0 { Vec3::ZERO } else { self.root_at(offset) };
        let mut frames = Vec::with_capacity(count);
        for tick in 0..count {
            let time = offset + (tick + usize::from(start != 0)) * rate;
            let mut f = self.sample_at(time);
            let mut delta = f.pose.root - prev;
            prev = f.pose.root;
            if let Some(walk) = lead
                && tick < 2
            {
                // The forward run has a second track that continues the
                // opening walk. Approximate the two-tick hand-off in US Practice.
                let at = (half(record, 18)? + tick) * 100;
                let step = walk.root_at(at) - walk.root_at(at.saturating_sub(100));
                delta = step.lerp(delta, tick as f32 * 0.5);
            }
            root += delta;
            f.pose.root = root;
            frames.push(f);
        }
        self.frames = frames;
        self.ticks = count;
        self.step = 1;
        Ok(self)
    }
    pub fn sample(&self, tick: usize) -> Frame {
        self.sample_at(self.clock.position(tick.min(self.ticks - 1)))
    }
    pub(super) fn sample_at(&self, i: usize) -> Frame {
        let (a, b, t) = self.keys(i);
        self.frames[a].blend(&self.frames[b], t)
    }
    pub(super) fn root_at(&self, i: usize) -> Vec3 {
        let (a, b, t) = self.keys(i);
        self.frames[a].pose.root.lerp(self.frames[b].pose.root, t)
    }
    fn keys(&self, i: usize) -> (usize, usize, f32) {
        let step = self.step * 100;
        let a = (i / step).min(self.frames.len() - 1);
        let b = (a + 1).min(self.frames.len() - 1);
        (a, b, (i % step) as f32 / step as f32)
    }
    pub(super) fn hand_pose(&self, side: usize, tick: usize) -> Option<(usize, usize)> {
        let mut gesture = None;
        for &(at, hand, selector) in &self.hand_events {
            if at <= tick && hand == side {
                gesture = match selector {
                    3 => Some((at, 3)),
                    0 if matches!(gesture, Some((_, 3))) => Some((at, 0)),
                    _ => None,
                };
            }
        }
        gesture
    }
    pub fn displacement(&self, tick: usize) -> Vec3 {
        if tick == 0 {
            return Vec3::ZERO;
        }
        self.sample(tick).pose.root - self.sample(tick - 1).pose.root
    }
}

/// The hit record's target mask also distinguishes the three basic
/// attack levels. Keep unusual combinations unlabelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    High,
    Mid,
    Low,
    Unknown,
}
impl Level {
    fn from_targets(targets: usize) -> Self {
        match targets {
            0x49 => Self::High,
            0x4b | 0x6f => Self::Mid,
            0x37 | 0x13 => Self::Low,
            _ => Self::Unknown,
        }
    }
}

pub struct Attack {
    pub(super) blow: super::reaction::Blow,
    pub row: usize,
    pub(super) links: Vec<Link>,
    pub(super) next: Option<Action>,
    pub clip: Animation,
    pub start: usize,
    pub end: usize,
    pub damage: i32,
    pub duration: usize,
    pub(super) recover_at: usize,
    pub(super) jump_kick: bool,
    pub(super) turn: Option<PoseTurn>,
    pub(super) motion: usize,
    pub(super) orbit: Option<std::ops::RangeInclusive<usize>>,
    pub mask: u32,
    pub level: Level,
}
pub struct Style {
    pub(super) reactions: super::reaction::Reactions,
    pub(super) collision: super::collision::Rig,
    pub(crate) rest_lift: f32,
    pub(crate) rig: Vec<ok_soulcalibur2_converter::model::Joint>,
    scabbards: [Option<Attachment>; 2],
    pub owner: usize,
    pub weapon: usize,
    pub idle: Animation,
    pub guard: Animation,
    pub crouch: Animation,
    pub forward: Animation,
    pub back: Animation,
    pub(super) movement: super::movement::Bank,
    pub impact: Animation,
    pub entrances: Vec<Animation>,
    pub victories: Vec<Animation>,
    pub strikes: Vec<Attack>,
    pub(super) commands: Commands,
    pub guide: super::practice::Guide,
    pub(super) cpu: super::cpu::Library,
    pub(super) throws: Vec<super::grapple::Throw>,
    pub(super) turned: [usize; 12],
    pub(super) ground: Vec<super::ground::GroundMove>,
    pub(super) floor_entries: Vec<super::ground::FloorEntry>,
    pub(super) jump: [Animation; 3],
    pub(super) defense: [Animation; 4],
}
fn half(b: &[u8], a: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(b.get(a..a + 2).context("truncated move table")?.try_into()?) as usize)
}
fn word(b: &[u8], a: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(b.get(a..a + 4).context("truncated offset")?.try_into()?) as usize)
}

impl Style {
    pub fn load(root: &Path, index: usize) -> Result<Self> {
        Self::for_body(root, index, index)
    }
    pub(super) fn for_body(root: &Path, index: usize, body_index: usize) -> Result<Self> {
        Self::equipped(root, index, body_index, 0)
    }
    pub(super) fn equipped(root: &Path, index: usize, body_index: usize, weapon_id: usize) -> Result<Self> {
        ensure!(weapon_id < 12, "invalid weapon");
        ensure!(index < FIGHTER_IDS.len() && !matches!(index, 18 | 19), "missing discipline");
        let bytes = record(root, 4, fighter_slot(index) + 28)?;
        let parts = sections(&bytes);
        let commands = parts.first().context("no action table")?;
        let bank = Bank::read(parts.get(1).context("no motion bank")?)?;
        let moves = commands.get(word(commands, 48)?..word(commands, 52)?).context("invalid actions")?;
        let hits = commands.get(word(commands, 56)?..word(commands, 60)?).context("invalid impacts")?;
        ensure!(moves.len() % 96 == 0 && hits.len() % 96 == 0, "bad record sizes");
        let code = commands.get(word(commands, 52)?..word(commands, 56)?).context("invalid command scripts")?;
        let scripts = Scripts::new(moves, code);
        let routable = half(commands, 42)?;
        ensure!(routable <= moves.len() / 96 && routable > 0, "invalid local action count");
        let selectors = scripts.bindings()?;
        let shared_bytes = record(root, 4, 0)?;
        let shared_parts = sections(&shared_bytes);
        let shared = Bank::read(shared_parts.get(1).context("missing common motion bank")?)?;
        let load = |track: usize| -> Result<Animation> {
            if track & 0xf000 == 0x1000 {
                Animation::load(&shared, track & 0xfff)
            } else {
                Animation::load(&bank, track)
            }
        };
        let clip = |i: usize| load(half(moves, i * 96)?);
        let reactions = super::reaction::Reactions::read(shared_parts.get(3).context("missing common reactions")?, |id| half(moves, (routable + id) * 96), load)?;
        let base = half(commands, 204)?;
        let count = half(commands, 206)?;
        ensure!(base + count <= moves.len() / 96, "invalid presentation actions");
        let [intro, victory] = scripts.performances(base, count)?;
        let presentation = |i| -> Result<Animation> {
            let mut anim = clip(i)?;
            if index == body_index {
                // The first sword draw uses clavicle-relative wrist IK in
                // the US executable. The idle and strike clips use FK.
                if index == 0 && half(moves, i * 96)? == 320 {
                    anim.wrists = super::hands::Wrists::read(&bank.clip(320)?)?;
                }
                let program = scripts.get(i)?;
                // Compare the action clock with a literal tick, then call
                // 0x28 with a hand, channel and gesture. Other calls may
                // use expressions or different channels and are left alone.
                for w in program.windows(27) {
                    if w[..4] == [0x8b, 0, 8, 0x89]
                        && w[6..10] == [0xa5, 1, 2, 0x28]
                        && w[12..17] == [0x8b, 0, 0x28, 0x8b, 0]
                        && w[17] < 2
                        && w[18..23] == [0x8b, 0, 0, 0x8b, 0]
                        && w[24..] == [0x25, 3, 4]
                    {
                        anim.hand_events.push((usize::from(u16::from_be_bytes([w[4], w[5]])), usize::from(w[17]), usize::from(w[23])));
                    }
                }
                anim.voice = program.windows(6).find(|w| w[..5] == [0x8b, 7, 0xdf, 0x8b, 0]).map(|w| usize::from(w[5]));
            }
            Ok(anim)
        };
        let entrances = intro.into_iter().map(presentation).collect::<Result<Vec<_>>>()?;
        let victories = victory.into_iter().map(presentation).collect::<Result<Vec<_>>>()?;
        let power = commands.get(word(commands, 60)?..word(commands, 64)?).context("throw damage table")?;
        let throws = super::grapple::Throw::read(&moves[..routable * 96], hits, power, &scripts, &selectors, load)?;
        let mut strikes = Vec::new();
        let mut indices = vec![None; routable];
        let mut seen = vec![false; routable];
        let mut cancels = vec![false; routable];
        let mut todo: std::collections::VecDeque<_> = selectors.iter().map(|k| k.1).collect();
        let turned = scripts.turned(routable)?;
        todo.extend(turned);
        let mut ground = super::ground::GroundMove::read(&scripts, routable)?;
        let mut floor_entries = super::ground::FloorEntry::read(&scripts, routable, &selectors)?;
        todo.extend(floor_entries.iter().map(|m| m.attack));
        todo.extend(ground.iter().map(|m| m.attack));
        // Only decode reachable attacks. Stance, helper and reaction rows
        // share the table, but are not standalone player commands.
        while let Some(row) = todo.pop_front() {
            if row >= routable || std::mem::replace(&mut seen[row], true) {
                continue;
            }
            let action = &moves[row * 96..][..96];
            let hit = half(action, 88)?;
            let roll = if ground.iter().any(|m| m.attack == row) { super::ground::GroundMove::roll(scripts.get(row)?, routable) } else { None };
            let (start, end, damage, mask, level) = if roll.is_some() || (index == super::maxi::STYLE && row == 397 && half(action, 0)? == 242) {
                // Canyon Carve's windup ends on tick 18, before the listed
                // hit on tick 40. Its release and hold clips own the hit.
                (0, 0, 0, 0, Level::Unknown)
            } else if let Some(r) = hits.get(hit * 96..hit * 96 + 96) {
                (half(r, 54)?, half(r, 56)?, half(r, 58)? as i32, word(r, 0)? as u32, Level::from_targets(half(r, 50)?))
            } else if hit == 0xffff {
                (0, 0, 0, 0, Level::Unknown)
            } else {
                continue;
            };
            let stance = damage == 0 && start == 0 && end == 0;
            if !stance && (start == 0 || start > end || end > 240 || !(1..=120).contains(&damage)) {
                continue;
            }
            // The directional branches below are verified for Raphael’s
            // Preparation and its two lateral transitions in the US bank.
            let preparation = index == 13 && stance && matches!(row, 180 | 181 | 388 | 396);
            let (mut links, mut next) = if let Some((_, target)) = roll { (vec![], Some(target)) } else { scripts.followups(row, routable, stance, preparation)? };
            if index == super::maxi::STYLE {
                let code = scripts.get(row)?;
                super::maxi::calls(&scripts, row, code, routable, &mut links);
                // The trailing loop entry omits the explicit return.
                if row == 364 && code.ends_with(&[0x8b, 1, 0x6d, 0x25, 7, 1, 2]) && routable > 365 {
                    next = Some(365);
                }
            }
            // Xianghua ends Guei and the held Reverse Shui Shian cancel
            // in the second lying posture. Keep the non-damaging cancel.
            let ends_down = index == 8 && scripts.get(row)?.ends_with(&[0x8b, 0x30, 0xd0, 0x25, 0x0d, 1, 2]);
            // A selectable dodge, counter or weapon change can have
            // its own animation without a hit record or a follow-up.
            if stance && (links.is_empty() && next.is_none() && !ends_down && !cancels[row] && !selectors.iter().any(|(_, r)| *r == row) || half(action, 0)? == 0xffff) {
                continue;
            }
            let mut animation = clip(row)?;
            let duration = match (roll, half(action, 52)?) {
                (Some((ticks, _)), _) => ticks,
                (_, 0xfffe) => animation.ticks,
                (_, t) => t,
            };
            if !(1..=300).contains(&duration) || start > duration {
                continue;
            }
            for link in &links {
                if link.button == 8 || matches!(link.trigger, super::routes::Trigger::Direction | super::routes::Trigger::DirectionChange) {
                    cancels[link.row] = true;
                }
            }
            todo.extend(next);
            todo.extend(links.iter().map(|l| l.row));
            indices[row] = Some(strikes.len());
            // A front catch by Kilik's up-run B turns the victim sideways
            // in US Practice. The other launch directions need separate checks.
            let lateral_launch = index == 7 && row == 234;
            let blow = hits.get(hit * 96..hit * 96 + 96).map(|r| super::reaction::Blow::read(r, lateral_launch)).unwrap_or_default();
            let recover_at = duration.saturating_sub(scripts.recovery(row)?).max(end + 1);
            let jump_kick =
                selectors.iter().any(|(k, target)| *target == row && k.buttons == 4 && k.direction >= 7 && matches!(k.motion, super::commands::Motion::Standing | super::commands::Motion::LateJump));
            let script = scripts.get(row)?;
            let turn = PoseTurn::read(script);
            let clock = MotionClock::read(script);
            animation.ticks = clock.elapsed(animation.ticks);
            for (tick, _, _) in &mut animation.hand_events {
                *tick = clock.elapsed(*tick);
            }
            for link in &mut links {
                link.from = clock.elapsed(link.from);
                if link.until != usize::MAX {
                    link.until = clock.elapsed(link.until + 1).saturating_sub(1);
                }
                link.switch = clock.elapsed(link.switch);
            }
            let recover_at = clock.elapsed(recover_at);
            let duration = clock.elapsed(duration);
            let start = clock.elapsed(start);
            let end = clock.elapsed(end + 1).saturating_sub(1);
            animation.clock = clock;
            let motion = half(action, 0)?;
            let orbit = super::routes::orbit(script);
            strikes.push(Attack {
                motion,
                orbit,
                turn,
                blow,
                row,
                recover_at,
                jump_kick,
                links,
                next: next.map(Action::Strike).or(ends_down.then_some(Action::Down)),
                clip: animation,
                start,
                end: end.min(duration),
                damage,
                duration,
                mask,
                level,
            });
        }
        let durations: Vec<_> = strikes.iter().map(|s| s.clip.clock.position(s.duration) / 100).collect();
        for hit in &mut strikes {
            if let Some(Action::Strike(row)) = hit.next {
                hit.next = indices[row].map(Action::Strike).or_else(|| throws.iter().position(|t| t.reach_for(row)).map(Action::Reach));
            }
            hit.links.retain_mut(|link| {
                if (link.button > 8 || (hit.damage == 0 && link.button == 0))
                    && let Some(id) = throws.iter().position(|t| t.reach_for(link.row))
                {
                    link.row = id;
                    link.grab = true;
                    return link.switch < hit.duration && link.enter < throws[id].reach.ticks;
                }
                if let Some(id) = indices[link.row] {
                    link.row = id;
                    return link.switch < hit.duration && link.enter < durations[id];
                }
                false
            });
        }
        // Some styles also dispatch to non-attacking stance programs
        // from here. Only expose a command for a loaded action.
        ground.retain_mut(|m| {
            if let Some(id) = indices[m.attack] {
                m.attack = id;
                true
            } else {
                false
            }
        });
        for m in &mut floor_entries {
            m.attack = indices[m.attack].context("missing floor strike")?;
        }
        let turned = turned.map(|row| indices.get(row).copied().flatten());
        ensure!(turned.iter().all(Option::is_some), "missing turning attack");
        let turned = turned.map(Option::unwrap);
        // A reach can also have damage for its paired contact. Its
        // controller binding belongs to the throw selector just once.
        let commands = Commands(
            selectors
                .into_iter()
                .filter_map(|(key, row)| {
                    if super::grapple::Throw::resolve(&throws, key).is_some_and(|i| throws[i].start == row) {
                        return None;
                    }
                    Some((key, (*indices.get(row)?)?))
                })
                .collect(),
        );
        ensure!(commands.0.iter().take(3).map(|(k, _)| k.buttons).eq([1, 2, 4]), "missing primary strikes");
        let book = record(root, 1, FIGHTER_IDS[index] as usize)?;
        let cpu = super::cpu::Library::read(&book, &commands, &strikes, &throws)?;
        let guide = super::practice::guide(&book).unwrap_or_default();
        let defense = [clip(138)?, clip(146)?, clip(140)?, clip(147)?];
        let idle = clip(0)?;
        let mut scabbards = [None; 2];
        if index == 0 {
            // Mitsurugi's second root is the sheath. Many motions only
            // key the sword. Keep the idle hip mount for the missing track.
            scabbards[1] = idle.frames.first().and_then(|frame| frame.weapons[1]).filter(|a| a.parent == 14);
        } else if index == 2 {
            // Taki's four independent roots are two swords and two scabbards.
            // Retain the torso and hip mounts when she draws a sword.
            for (i, parent) in [3, 14].into_iter().enumerate() {
                scabbards[i] = std::iter::once(&idle).chain(strikes.iter().map(|s| &s.clip)).filter_map(|clip| clip.frames.first()?.weapons[i]).find(|track| track.parent == parent);
            }
        }
        use ok_soulcalibur2_converter::{model, texture};
        let read = |data: &[u8]| model::read(data, &texture::textures(data)?);
        let body_bytes = record(root, 4, fighter_slot(body_index))?;
        let body_parts = sections(&body_bytes);
        let body = read(body_parts.first().context("missing combat rig")?)?;
        let rig = body.joints.get(..21).context("missing combat joints")?.to_vec();
        let weapon_bytes = record(root, 4, fighter_slot(index) + 16 + weapon_id)?;
        let weapon_parts = sections(&weapon_bytes);
        let weapon = read(weapon_parts.first().context("missing weapon rig")?)?;
        let collision =
            super::collision::Rig::new(body_parts.get(1).context("missing hurt volumes")?, weapon_parts.get(if index == 16 { 1 } else { 2 }).context("missing strike volumes")?, weapon.joints)?;
        let forward = clip(48)?;
        let stride_clip = |row: usize| -> Result<Animation> {
            let action = moves.get(row * 96..row * 96 + 96).context("missing movement record")?;
            let lead = if row == 61 && half(action, 16)? == half(moves, 48 * 96)? { Some(&forward) } else { None };
            clip(row)?.stride(action, lead)
        };
        let back = stride_clip(49)?;
        let movement = super::movement::Bank::load(&scripts, stride_clip, |row| Ok((half(moves, row * 96 + 50)?, half(moves, row * 96 + 52)?)))?;
        let idle_pose = idle.sample(0).matrices(&body, Mat4::IDENTITY)?;
        let feet = super::feet::Feet::new(&body);
        // A borrowed idle may begin in a deep lunge. Also measure the
        // neutral stride so that pose cannot hold both shoes in the air.
        let stride = forward.sample(0).matrices(&body, Mat4::IDENTITY)?;
        let rest = feet.rest_lift(&body, &idle_pose);
        let rest_lift = feet.rest_lift(&body, &stride).clamp(rest - 0.11, rest);
        Ok(Self {
            commands,
            reactions,
            cpu,
            guide,
            ground,
            floor_entries,
            turned,
            jump: [clip(35)?, clip(36)?, clip(37)?],
            defense,
            throws,
            rig,
            collision,
            rest_lift,
            owner: index,
            weapon: weapon_id,
            scabbards,
            idle,
            guard: clip(5)?,
            crouch: clip(6)?,
            forward,
            back,
            movement,
            impact: clip(11)?,
            entrances,
            victories,
            strikes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires OK_SC2"]
    fn us_move_coverage() -> Result<()> {
        use std::collections::BTreeSet;
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").context("missing OK_SC2")?);
        let (mut missing, mut variants) = (0, 0);
        for i in (0..24).filter(|n| !matches!(n, 18 | 19)) {
            let style = Style::load(&root, i)?;
            let rows: BTreeSet<_> = style.strikes.iter().map(|a| a.row).collect();
            let motions: BTreeSet<_> = style.strikes.iter().map(|a| a.motion).collect();
            let bytes = record(&root, 4, fighter_slot(i) + 28)?;
            let parts = sections(&bytes);
            let commands = parts.first().context("no actions")?;
            let moves = &commands[word(commands, 48)?..word(commands, 52)?];
            let hits = &commands[word(commands, 56)?..word(commands, 60)?];
            // Inspect the entire local action range, including rows with
            // no known incoming edge. Different rows can share a clip.
            let mut unbound = Vec::new();
            for row in 167..half(commands, 42)? {
                let id = half(moves, row * 96 + 88)?;
                if rows.contains(&row) || id >= hits.len() / 96 || half(hits, id * 96 + 58)? == 0 {
                    continue;
                }
                unbound.push(row);
                variants += usize::from(motions.contains(&half(moves, row * 96)?));
            }
            eprintln!("style {i} has {} unbound damage rows {unbound:?}", unbound.len());
            missing += unbound.len();
        }
        eprintln!("{missing} unbound damage rows, {variants} with a known motion");
        assert!(missing <= 1332, "lost coverage of US attack rows");
        Ok(())
    }

    fn key(parent: u8, position: Vec3) -> Attachment {
        Attachment { parent, position, rotation: Quat::IDENTITY }
    }

    #[test]
    fn attachments_use_their_own_joint_space_and_only_prior_links() {
        let world = Mat4::from_translation(Vec3::Y);
        let root = Mat4::from_translation(Vec3::Z);
        let body: [Mat4; 21] = std::array::from_fn(|id| Mat4::from_translation(Vec3::X * id as f32));
        let earlier = [Mat4::from_translation(Vec3::X * 50.)];
        for (id, parent) in [(0, world), (1, root), (3, body[1]), (9, body[7]), (13, body[11]), (14, body[12]), (23, earlier[0])] {
            let attachment = key(id, Vec3::Z);
            assert_eq!(attachment.matrix(world, root, &body, &earlier), Some(parent * Mat4::from_translation(Vec3::Z)));
        }
        for id in [24, 253, 255] {
            assert!(key(id, Vec3::ZERO).matrix(world, root, &body, &earlier).is_none());
        }
    }

    #[test]
    fn a_change_of_grip_never_blends_unrelated_spaces() {
        let right = Some(key(9, Vec3::X));
        let hip = Some(key(14, Vec3::Y));
        assert_eq!(Attachment::blend(right, hip, 0.4).unwrap().position, Vec3::X);
        assert_eq!(Attachment::blend(right, hip, 0.6).unwrap().position, Vec3::Y);
        assert!(Attachment::blend(right, None, 1.).is_none());
        assert_eq!(Attachment::blend(right, Some(key(9, Vec3::Y)), 0.5).unwrap().position, Vec3::new(0.5, 0.5, 0.));
    }

    #[test]
    #[ignore = "needs an exported US disc in OK_SC2"]
    fn disc_attachments_move_between_the_hand_chest_and_hip() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").expect("set OK_SC2"));
        let mitsurugi = Style::load(&root, 0)?;
        assert_eq!(mitsurugi.idle.sample(0).weapons.map(|k| k.map(|a| a.parent)), [Some(9), Some(14), None]);
        // With no second track the sheath must still follow a moving hip.
        let bytes = record(&root, 4, fighter_slot(0) + 16)?;
        let data = sections(&bytes).first().copied().context("missing weapon model")?;
        let images = ok_soulcalibur2_converter::texture::textures(data)?;
        let model = ok_soulcalibur2_converter::model::read(data, &images)?;
        let mut body = [Mat4::IDENTITY; 21];
        let idle = mitsurugi.idle.sample(0).weapon_matrices(&mitsurugi, &model, Mat4::IDENTITY, &body)?;
        body[12] = Mat4::from_translation(Vec3::Z);
        for clip in [&mitsurugi.guard, &mitsurugi.forward, &mitsurugi.strikes[0].clip] {
            let frame = clip.sample(0);
            assert!(frame.weapons[1].is_none());
            let pose = frame.weapon_matrices(&mitsurugi, &model, Mat4::IDENTITY, &body)?;
            assert!(pose[1].abs_diff_eq(body[12] * idle[1], 0.0001));
        }
        let taki = Style::load(&root, 2)?;
        assert_eq!(taki.scabbards.map(|k| k.map(|a| a.parent)), [Some(3), Some(14)]);
        assert_eq!(taki.strikes[0].clip.sample(0).weapons[0].unwrap().parent, 9);
        let nightmare = Style::load(&root, 10)?;
        assert_eq!(nightmare.idle.sample(0).weapons[0].unwrap().parent, 13);
        Ok(())
    }
}

#[cfg(test)]
mod presentation_tests {
    use super::*;
    #[test]
    #[ignore = "requires OK_SC2"]
    fn mitsurugi_turns_match_us_practice_joint_positions() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").context("missing OK_SC2")?);
        let style = Style::load(&root, 0)?;
        // Wrist and ankle locations relative to the actor transform, in
        // metres. Match the sampled motion pose, independently of hit stop.
        for (row, frame, joint, target) in [(196, 10, 15, [0., 0.129, 0.408]), (197, 14, 7, [0.372, 1.458, -0.344]), (246, 10, 11, [0.187, 1.049, 0.499]), (245, 11, 19, [0.660, 0.527, -0.237])] {
            let hit = style.strikes.iter().find(|a| a.row == row).context("missing turn")?;
            let pose = hit.clip.sample(frame).joint_matrices(&style.rig, Mat4::IDENTITY)?;
            let point = pose[joint].w_axis.truncate();
            assert!(point.distance(Vec3::from(target)) < 0.025, "action {row}, joint {joint} at {point:?}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires OK_SC2"]
    fn all_us_disciplines_supply_entrances_and_victories() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").context("missing OK_SC2")?);
        let mut totals = [0; 2];
        for i in 0..FIGHTER_IDS.len() {
            if matches!(i, 18 | 19) {
                continue;
            }
            let style = Style::load(&root, i)?;
            let sizes = [style.entrances.len(), style.victories.len()];
            eprintln!("presentation {i} {sizes:?}");
            for j in 0..2 {
                totals[j] += sizes[j];
            }
            assert!(sizes[0] >= 2 && sizes[1] >= 3, "style {i}");
            for clip in style.entrances.iter().chain(&style.victories) {
                assert!((30..=600).contains(&clip.ticks), "{i} {}", clip.ticks);
                for frame in [0, clip.ticks / 2, clip.ticks - 1] {
                    let pose = clip.sample(frame).pose;
                    assert!(pose.root.is_finite() && pose.joints.into_iter().flatten().all(|q| q.is_finite()));
                }
            }
            if i == 0 {
                assert_eq!(style.entrances[0].ticks, 150);
                assert_eq!(style.victories[0].ticks, 210);
            }
        }
        assert_eq!(totals, [60, 114]);
        Ok(())
    }
}
