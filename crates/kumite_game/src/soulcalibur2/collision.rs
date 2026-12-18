//! Collision tables in US body section 1 and the default weapon record.
//! The low 16 mask bits address body groups, the upper 16 include the
//! weapon and leg segments. Several shapes may belong to the same group.
use super::{Actor, Mat4, Vec3};
use anyhow::{ensure, Context, Result};
use ok_soulcalibur2_converter::model::Joint;

#[derive(Clone, Copy)]
struct Point {
    bone: usize,
    offset: Vec3,
}

#[derive(Clone, Copy)]
struct Shape {
    mask: u32,
    ends: [Point; 2],
    radius: f32,
}

fn read(mut bytes: &[u8], last_bone: usize) -> Result<Vec<Shape>> {
    let mut shapes = Vec::new();
    loop {
        let kind = u16::from_le_bytes(bytes.get(..2).context("unterminated collision table")?.try_into()?);
        if kind == u16::MAX {
            break;
        }
        let size = match kind {
            0 => 32,
            1 => 40,
            _ => anyhow::bail!("invalid collision shape"),
        };
        let row = bytes.get(..size).context("truncated collision shape")?;
        let group = u16::from_le_bytes([row[2], row[3]]);
        ensure!(group < 32 && shapes.len() < 64, "invalid collision group");
        let word = |i: usize| u32::from_le_bytes([row[i], row[i + 1], row[i + 2], row[i + 3]]);
        let float = |i| f32::from_bits(word(i));
        let point = |i, joint| -> Result<Point> {
            let bone = word(joint) as usize;
            let offset = Vec3::new(float(i), float(i + 4), float(i + 8));
            ensure!((2..=last_bone).contains(&bone) && offset.length_squared() <= 16., "invalid collision attachment");
            Ok(Point { bone, offset })
        };
        let (ends, radius) = if kind == 0 {
            let radius = float(20);
            ensure!((0.0..=2.0).contains(&radius), "invalid collision sphere");
            ([point(8, 28)?; 2], radius)
        } else {
            ([point(8, 20)?, point(24, 36)?], 0.)
        };
        shapes.push(Shape { mask: 1 << group, ends, radius });
        bytes = &bytes[size..];
    }
    ensure!(!shapes.is_empty(), "empty collision table");
    Ok(shapes)
}

pub(super) struct Rig {
    body: Vec<Shape>,
    attacks: Vec<Shape>,
    weapon: Vec<Joint>,
}

impl Rig {
    pub fn new(body: &[u8], attacks: &[u8], weapon: Vec<Joint>) -> Result<Self> {
        let body = read(body, 22)?;
        ensure!(body.iter().all(|s| s.radius > 0.), "expected body spheres");
        // Unarmed banks also include optional props on joints 25 and 26.
        // Do not synthesize a contact for an absent attachment.
        let attacks = read(attacks, (22 + weapon.len()).max(26))?;
        Ok(Self { body, attacks, weapon })
    }
}

#[derive(Clone, Copy, Debug)]
struct Volume {
    ends: [Vec3; 2],
    radius: f32,
}

#[derive(Clone)]
pub(super) struct Pose {
    boot: Vec3,
    forearm: bool,
    body: Vec<Mat4>,
    weapon: Vec<Mat4>,
}

impl Pose {
    pub fn sample(actor: &Actor, armed: bool) -> Option<Self> {
        Self::at(actor, armed, actor.frame)
    }

    fn at(actor: &Actor, armed: bool, tick: usize) -> Option<Self> {
        let frame = actor.pose_at(tick);
        let world = actor.world();
        let body = frame.joint_matrices(&actor.style.rig, world).ok()?;
        let mut weapon = Vec::new();
        if armed {
            weapon = frame.weapon_joints(&actor.style, &actor.style.collision.weapon, world, &body).ok()?;
            if let Some(m) = frame.extra_attachment(world, &body, &weapon) {
                weapon.push(m);
            }
        }
        // In US Practice the early jumping kick reaches at 1.785 m
        // but whiffs at 1.862 m. For that discipline extend the foot
        // sphere to the toe along the committed heading, never sideways.
        let boot = if armed && actor.style.owner == 0 && matches!(actor.action,super::Action::Strike(i) if actor.style.strikes[i].jump_kick) { world.transform_vector3(Vec3::Z) } else { Vec3::ZERO };
        // Ivy's rising strike crosses the head with her forearm.
        // The wrist alone passes above the defender at close range.
        let forearm = armed && actor.style.owner == 6 && matches!(actor.action, super::Action::Strike(i) if actor.style.strikes[i].row == 296);
        Some(Self { body, weapon, boot, forearm })
    }
    fn place(&self, shape: Shape) -> Option<Volume> {
        let point = |p: Point| {
            let matrix = if p.bone < 23 { self.body.get(p.bone - 2)? } else { self.weapon.get(p.bone - 23)? };
            Some(matrix.transform_point3(p.offset))
        };
        // Sword segments in the disc table are centre lines. Include the
        // edge in both native and mixed bouts (Mitsurugi 2A needs 26 mm).
        let radius = if shape.radius == 0. && shape.ends.iter().any(|p| p.bone >= 23) { 0.03 } else { shape.radius };
        let mut ends = [point(shape.ends[0])?, point(shape.ends[1])?];
        if matches!(shape.ends[0].bone, 17 | 21) && shape.radius > 0. {
            ends[1] += self.boot * radius;
        }
        if self.forearm && shape.ends[0].bone == 9 && shape.radius > 0. {
            ends[1] = self.body.get(6)?.w_axis.truncate();
        }
        Some(Volume { ends, radius })
    }
}

impl Pose {
    pub(super) fn volumes(&self, actor: &Actor, previous: Option<&Self>, attack: Option<u32>) -> Vec<kumite_sim::crossover::Sweep> {
        use kumite_sim::crossover::Sweep;
        let rig = &actor.style.collision;
        let shapes = if attack.is_some() { &rig.attacks } else { &rig.body };
        let mut out = Vec::new();
        for &shape in shapes.iter().filter(|s| attack.is_none_or(|mask| mask & s.mask != 0)) {
            let Some(now) = self.place(shape) else { continue };
            let old = previous.and_then(|p| p.place(shape)).unwrap_or(now);
            let part = |i| Sweep { from: old.ends[i], to: now.ends[i], radius: now.radius.max(0.02) };
            if now.ends[0] == now.ends[1] {
                out.push(part(0))
            } else {
                out.extend(part(0).along(part(1)));
            }
        }
        out
    }
}
// Sweep relative to the moving defender. Attacking spheres have coincident
// ends. A blade can pass entirely through a wrist between two rendered poses.
fn sweep(prev: Volume, now: Volume, old_target: Vec3, target: Vec3, radius: f32) -> Option<Vec3> {
    let [a, b] = prev.ends.map(|v| v - old_target);
    let [c, d] = now.ends.map(|v| v - target);
    let range = radius + now.radius;
    let speed = a.distance(c).max(b.distance(d));
    let steps = (2. * speed / range.max(0.02)).ceil().clamp(1., 64.) as usize;
    for n in 0..=steps {
        let t = n as f32 / steps as f32;
        let start = a.lerp(c, t);
        let edge = b.lerp(d, t) - start;
        let u = (-start.dot(edge) / edge.length_squared().max(1e-9)).clamp(0., 1.);
        let closest = start + edge * u;
        if closest.length_squared() <= range * range {
            return Some(old_target.lerp(target, t) + closest.clamp_length_max(radius));
        }
    }
    None
}

pub(super) fn contact(attacker: &Actor, defender: &Actor, mask: u32, prev: [Option<&Pose>; 2]) -> Option<Vec3> {
    let a = Pose::sample(attacker, true)?;
    let b = Pose::sample(defender, false)?;
    let [old_a, old_b] = [prev[0].unwrap_or(&a), prev[1].unwrap_or(&b)];
    // A hit/whiff branch replaces the action before the next sample.
    // Finish the last interval of this swing up to that boundary, at
    // the resolved root. Never sweep into the destination clip.
    let boundary = match attacker.action {
        super::Action::Strike(i) => {
            let hit = &attacker.style.strikes[i];
            let next = attacker.frame + 1;
            if attacker.frame == hit.end && hit.links.iter().any(|l| l.contact.is_some() && l.switch == next) {
                Pose::at(attacker, true, next)
            } else {
                None
            }
        }
        _ => None,
    };
    let rig = &attacker.style.collision;
    for &shape in rig.attacks.iter().filter(|s| mask & s.mask != 0) {
        let Some(end) = a.place(shape) else { continue };
        let start = old_a.place(shape).unwrap_or(end);
        let last = boundary.as_ref().and_then(|p| p.place(shape));
        for &ball in &defender.style.collision.body {
            let target = b.place(ball)?.ends[0];
            if let Some(hit) = sweep(start, end, old_b.place(ball)?.ends[0], target, ball.radius).or_else(|| sweep(end, last?, target, target, ball.radius)) {
                return Some(hit);
            }
        }
    }
    None
}

pub(super) fn trail(actor: &Actor, mask: u32) -> Option<[Vec3; 2]> {
    let rig = &actor.style.collision;
    let shape = rig.attacks.iter().find(|s| s.mask & mask != 0 && s.radius == 0.)?;
    Some(Pose::sample(actor, true)?.place(*shape)?.ends)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_and_parallel_motion() {
        let slice = |x| Volume { ends: [Vec3::new(x, 1., -1.), Vec3::new(x, 1., 0.2)], radius: 0. };
        let test = |a, b| sweep(slice(-0.8), slice(0.8), a, b, 0.12);
        assert!(test(Vec3::Y, Vec3::Y).is_some());
        assert!(test(Vec3::Y * 2., Vec3::Y * 2.).is_none());
        assert!(test(Vec3::Y + Vec3::Z, Vec3::Y + Vec3::Z).is_none());
        assert!(test(Vec3::Y - Vec3::X, Vec3::Y + Vec3::X * 0.6).is_none());
        let fist = Volume { ends: [Vec3::ZERO; 2], radius: 0.1 };
        assert!(sweep(fist, fist, -Vec3::X, Vec3::X, 0.1).is_some());
        assert!(sweep(fist, fist, Vec3::X, Vec3::X, 0.1).is_none());
    }
    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn basic_contacts_use_equipped_shapes_for_every_style() -> Result<()> {
        use super::super::{Fight, Pad};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for slot in (0..24).filter(|s| !matches!(s, 18 | 19)) {
            let mut f = Fight::on_stage(&root, [slot, 0], 20)?;
            f.training = true;
            for id in 0..f.actors[0].style.strikes.len() {
                let actor = &mut f.actors[0];
                let hit = &actor.style.strikes[id];
                if hit.damage == 0 {
                    continue;
                }
                actor.action = super::super::Action::Strike(id);
                actor.frame = hit.start;
                let pose = Pose::sample(actor, true).context("missing collision pose")?;
                let valid = actor.style.collision.attacks.iter().any(|&s| s.mask & hit.mask != 0 && pose.place(s).is_some_and(|shape| shape.ends.iter().all(|v| v.is_finite())));
                assert!(valid, "style {slot} action {} has no hit volume", hit.row);
            }
            for buttons in [1, 2, 4] {
                for (distance, expected) in [(1.25, true), (4., false)].into_iter().chain((slot == 23 && buttons == 1).then_some((0.7, true))) {
                    f.reset();
                    f.practice_distance(distance)?;
                    for tick in 0..72 {
                        f.step([Pad { buttons: if tick == 0 { buttons } else { 0 }, ..Default::default() }, Pad::default()]);
                        if f.last_damage > 0 {
                            break;
                        }
                    }
                    assert_eq!(f.last_damage > 0, expected, "style {slot} attack {buttons} distance {distance}");
                    if expected {
                        assert!(f.impacts[1].as_ref().and_then(|h| h.contact).is_some_and(|v| v.is_finite()));
                    }
                }
            }
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn standing_attacks_can_reach_a_live_target() -> Result<()> {
        use super::super::{commands::Motion, Action, Fight, Pad};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut tested = 0;
        for slot in (0..24).filter(|s| !matches!(s, 18 | 19)) {
            let mut f = Fight::on_stage(&root, [slot, 0], 20)?;
            f.training = true;
            let style = &f.actors[0].style;
            let mut pending = std::collections::BTreeMap::new();
            for &(key, id) in &style.commands.0 {
                let hit = &style.strikes[id];
                if key.motion == Motion::Standing && hit.damage > 0 {
                    pending.entry(hit.row).or_insert(key);
                }
            }
            tested += pending.len();
            // Vary posture and movement as well as range. In particular,
            // Xianghua's down-back+B+K targets a sidestepping opponent.
            // Also let the step develop before aiming the strike.
            for (target, step, delay) in [(0, false, 0), (3, false, 0), (0, true, 0), (0, true, 14)] {
                if pending.is_empty() {
                    break;
                }
                if f.actors[1].slot != target {
                    f = Fight::on_stage(&root, [slot, target], 20)?;
                    f.training = true;
                }
                pending.retain(|&row, key| {
                    let dir = key.direction;
                    let press = Pad { buttons: key.buttons, down: dir <= 3, up: dir >= 7, left: matches!(dir, 1 | 4 | 7), right: matches!(dir, 3 | 6 | 9), ..Default::default() };
                    for distance in [1.25, 0.95, 1.65, 2., 0.7, 2.35, 2.7, 3.2, 3.7, 4.3, 0.65, 0.75, 0.8, 0.85, 0.9, 1., 1.1, 1.3, 1.45, 1.6] {
                        f.reset();
                        f.practice_distance(distance).unwrap();
                        for tick in 0..120 {
                            f.step([if tick == delay { press } else { Pad::default() }, Pad { up: step && tick < 18, ..Default::default() }]);
                            if tick < delay {
                                continue;
                            }
                            let actor = &f.actors[0];
                            let Action::Strike(i) = actor.action else { break };
                            // Some openings (e.g. Mitsurugi 1A) transfer
                            // to the released variant before they can hit.
                            if tick == delay {
                                assert_eq!(actor.style.strikes[i].row, row);
                            }
                            if actor.landed && f.last_damage > 0 {
                                return false;
                            }
                        }
                    }
                    true
                });
            }
            assert!(pending.is_empty(), "style {slot} missed {pending:?}");
        }
        eprintln!("checked {tested} standing attack rows");
        Ok(())
    }
    #[test]
    fn malformed_records_are_rejected() {
        let mut row = [0; 42];
        row[2] = 20;
        row[0] = 1;
        row[20] = 23;
        row[36] = 23;
        row[40..].fill(255);
        for n in 0..42 {
            assert!(read(&row[..n], 23).is_err());
        }
        assert_eq!(read(&row, 23).unwrap()[0].mask, 1 << 20);
        assert!(read(&row, 22).is_err());
        row[2] = 40;
        assert!(read(&row, 23).is_err());
        row[2] = 20;
        row[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(read(&row, 23).is_err());
    }
}
