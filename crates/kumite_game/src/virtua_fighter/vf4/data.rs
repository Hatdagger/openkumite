//! The pack's data as the fight reads it (ok_vf4_converter::pack): each fighter's motions (MOTDAT curves), move
//! records (MOTHEAD), command script (CTRL), basic motion table and rig; the shared COMMON bank, the hit reaction
//! tables, physics and collision. Any file may be missing or bad: loading says which, never panics.

use crate::virtua_fighter::vf4;
use anyhow::{bail, Context, Result};
use ok_vf4_converter::rig::{Key, NodeChannels};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn json(root: &Path, file: &str) -> Result<Value> {
    let bytes = kumite_fs::read(&root.join(file)).with_context(|| format!("reading {file}"))?;
    serde_json::from_slice(&bytes).with_context(|| format!("{file}: not JSON"))
}

fn num(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str().and_then(|s| i64::from_str_radix(s.trim_start_matches("0x"), 16).ok()))
}

fn int(v: &Value, k: &str) -> i32 {
    num(&v[k]).unwrap_or(0) as i32
}

fn f(v: &Value, k: &str) -> f32 {
    v[k].as_f64().unwrap_or(0.0) as f32
}

/// One motion's curves (60 Hz frames).
pub struct Motion {
    pub name: String,
    pub frames: u32,
    pub ch: NodeChannels,
}

impl Motion {
    /// The centre node's (46: the hips' anchor, `w[46] = w[0] x t(46)` in 0x185860) translation at `frame`: where
    /// the motion carries the fighter in character space, y its hips' height.
    /// Node 0's authored rotation matters: Jacky's parry turns node 46
    /// through half a turn. Reading its local translation moves the physical
    /// fighter opposite to the skeleton and breaks subsequent collisions.
    pub fn root(&self, frame: f32, mirror: bool) -> [f32; 3] {
        let channel = |node: usize, axis: usize| self.ch.nodes.get(node).and_then(|n| n[axis].as_deref()).map_or(0.0, |k| ok_vf4_converter::rig::eval_keys(k, frame));
        let mut origin = [0, 1, 2].map(|axis| channel(0, axis));
        let mut rotation = [3, 4, 5].map(|axis| channel(0, axis));
        let mut hips = [0, 1, 2].map(|axis| channel(46, axis));
        if mirror {
            origin[0] = -origin[0];
            hips[0] = -hips[0];
            rotation[1] = -rotation[1];
            rotation[2] = -rotation[2];
        }
        if rotation == [0.0; 3] {
            return [0, 1, 2].map(|axis| origin[axis] + hips[axis]);
        }
        let rotated = glam::Mat4::from_cols_array(&ok_vf4_converter::rig::euler(rotation)).transform_point3(hips.into());
        (glam::Vec3::from(origin) + rotated).to_array()
    }
}

/// A motion bank (`assets/motion/<bank>.json`).
#[derive(Default)]
pub struct Bank {
    pub motions: Vec<Motion>,
    by_name: HashMap<String, usize>,
}

impl Bank {
    pub fn load(root: &Path, label: &str) -> Result<Self> {
        let v = json(root, &format!("motion/{}.json", label.to_lowercase()))?;
        let mut bank = Bank::default();
        for m in v["motions"].as_array().context("a motion bank without motions")? {
            let frames = m["frames"].as_u64().unwrap_or(1) as u32;
            let chans = m["ch"].as_array().into_iter().flatten().filter_map(|c| {
                let node = c[0].as_u64()? as u8;
                let kind = c[1].as_str()?;
                let keys: Vec<Key> = c[2]
                    .as_array()?
                    .iter()
                    .filter_map(|k| {
                        let (fr, val) = (k[0].as_u64()? as u16, k[1].as_f64()? as f32);
                        let tin = k[2].as_f64().unwrap_or(0.0) as f32;
                        let tout = k.get(3).and_then(Value::as_f64).map_or(tin, |t| t as f32);
                        Some((fr, val, tin, tout))
                    })
                    .collect();
                Some((node, kind, keys))
            });
            let name = m["name"].as_str().unwrap_or_default().to_string();
            bank.by_name.entry(name.clone()).or_insert(bank.motions.len());
            bank.motions.push(Motion { name, frames, ch: NodeChannels::from_engine(frames, chans) });
        }
        Ok(bank)
    }

    pub fn get(&self, name: &str) -> Option<&Motion> {
        self.by_name.get(name).and_then(|&i| self.motions.get(i))
    }
}

/// MOTHEAD setup type 3: the attack.
#[derive(Clone, Copy, Debug, Default)]
pub struct Attack {
    /// byte 0 (F+0x30): 4 a catch, no strike (the reversals' DMY_*_MISS)
    pub attr: u8,
    pub reaction: u8,
    pub hit_level: i32,
    /// knockback class (u8 3)
    pub class: usize,
    /// F+0x297: one-based shared impact sound group, zero uses character SE.
    pub sound_effect: usize,
    pub damage: i32,
    /// u16 8: stun options (1, 2: hit stun rules; 4, 8: guard stun rules)
    pub opt: i32,
    pub angle: i32,
    pub flags: u32,
}

/// MOTHEAD setup type 2: air timing (0x18f4a8).
#[derive(Clone, Copy, Debug, Default)]
pub struct Air {
    pub takeoff: i32,
    pub land_win: i32,
    pub land_frame: i32,
    pub land_h: f32,
    pub gmul: f32,
    pub vmul: f32,
}

/// MOTHEAD setup 8 (smd_target): jump duration, opponent-relative landing
/// offset and gravity adjustment. These are independent of setup 2.
#[derive(Clone, Copy, Debug, Default)]
pub struct Jump {
    pub frames: i32,
    pub offset: [f32; 2],
    pub gmul: f32,
}

/// pp_target: timed movement toward a wall or an opponent-relative point.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub struct Target {
    pub frame: i32,
    pub end_frame: i32,
    pub flags: u16,
    pub min_distance: f32,
    pub max_distance: f32,
    pub offset_x: f32,
    pub offset_z: f32,
    pub distance_offset: f32,
    pub vertical_speed: f32,
}

/// MOTHEAD setup type 4: stun overrides (guard, hit, counter hit) and the attack spheres' growth.
#[derive(Clone, Copy, Debug, Default)]
pub struct Windows {
    pub guard: i32,
    pub hit: i32,
    pub counter: i32,
    pub grow: f32,
    /// i16 @0x10 / @0x12 / @0x14: the attacker's own recovery end when guarded / hit / counter-hit (-1: keep
    /// recovery_end; `rcc_attack_result_follow2` 0x1fa3c0)
    pub recovery: [i32; 3],
}

/// A timeline event (MOTHEAD's frame-keyed records).
#[derive(Clone, Debug)]
pub struct Event {
    pub frame: i32,
    pub kind: String,
    pub id: i32,
}

/// An authored camera request in a motion timeline (Evolution pp_si_camera).
#[derive(Clone, Debug)]
pub struct CameraEvent {
    pub frame: i32,
    pub camera: i32,
    pub bank: u8,
    pub end_frame: i32,
}

#[derive(Clone, Debug)]
pub struct ThrowCheck {
    pub frame: i32,
    pub motion: u32,
    pub eligibility: u32,
    pub alignment: u16,
    pub reach: f32,
}

#[derive(Clone, Debug)]
pub struct DrinkEvent {
    pub frame: i32,
    pub amount: i32,
    pub condition: u8,
    pub opponent: bool,
}

/// Setup 30: attack classes/levels deflected, side-specific reactions and
/// optional continuation. The active window comes from F+0x24 bit 23.
#[derive(Clone, Copy, Debug)]
pub struct Sabaki {
    pub mask: u32,
    pub reactions: [u32; 2],
    pub relative_side: bool,
    pub follow: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct AttackSound {
    pub kind: u8,
    pub id: u32,
    pub result_mask: u32,
}

/// Authored motion continuation, including the signed grapple counter.
#[derive(Clone, Copy, Debug)]
pub struct NextMotion {
    pub request: u32,
    pub limit: u16,
    pub alternate: u16,
    pub increment: i8,
}

impl NextMotion {
    pub fn is_request(self) -> bool {
        self.request != 0 && self.request & 0x8000_0000 == 0
    }

    /// play_motion (0x1fedb0): increment the byte before comparing its
    /// signed value with the unsigned-short limit. Preserve request flags.
    pub fn advance(self, counter: &mut i8) -> u32 {
        if self.request & 0x2000_0000 != 0 {
            *counter = counter.wrapping_add(self.increment);
            if i32::from(*counter) >= i32::from(self.limit) {
                return (self.request & 0xffff_0000) | u32::from(self.alternate);
            }
        }
        self.request
    }
}

#[cfg(test)]
mod tests {
    use super::{Event, Motion, Move, NextMotion, NodeChannels};

    #[test]
    fn authored_facing_lock_can_release_without_clearing_rate_overrides() {
        let motion = Move { timeline: [(1, 0), (4, 2), (8, 1), (12, 3), (16, 5), (20, 4)].into_iter().map(|(frame, id)| Event { frame, id, kind: "revise".into() }).collect(), ..Default::default() };
        assert_eq!(motion.revise_flags_at(0), 0);
        assert_eq!(motion.revise_flags_at(1), 1);
        assert_eq!(motion.revise_flags_at(7), 3);
        assert_eq!(motion.revise_flags_at(8), 2);
        assert_eq!(motion.revise_flags_at(12), 6);
        assert_eq!(motion.revise_flags_at(16), 14);
        assert_eq!(motion.revise_flags_at(20), 0);
    }

    #[test]
    fn timed_turn_accumulates_signed_angles_and_obeys_flag_events() {
        let mut motion = Move {
            timeline: vec![Event { frame: 40, kind: "add_762".into(), id: 32768 }, Event { frame: 44, kind: "turn".into(), id: -16384 }, Event { frame: 48, kind: "clear_flag_bit".into(), id: 8 }],
            ..Default::default()
        };
        assert_eq!(motion.exit_turn_at(39), 0);
        assert_eq!(motion.exit_turn_at(40), i16::MIN);
        assert_eq!(motion.exit_turn_at(44), 16384);
        assert_eq!(motion.exit_turn_at(48), 0);
        motion.flags = 0x100;
        assert_eq!(motion.exit_turn_at(39), i16::MIN);
        assert_eq!(motion.exit_turn_at(40), 0);
        motion.exit_turn = Some(8192);
        assert_eq!(motion.exit_turn_at(40), -24576);
    }

    #[test]
    fn movement_root_applies_authored_translation_rotation_and_mirroring() {
        let constant = |value| vec![(0, value, 0.0, 0.0)];
        let mut motion = Motion {
            name: "rotating root".into(),
            frames: 2,
            ch: NodeChannels::from_engine(
                2,
                [
                    (0, "tx", constant(2.0)),
                    (0, "ty", constant(3.0)),
                    (0, "tz", constant(4.0)),
                    (0, "ry", vec![(0, std::f32::consts::FRAC_PI_2, 0.0, 0.0), (1, -std::f32::consts::FRAC_PI_2, 0.0, 0.0)]),
                    (46, "tx", constant(1.0)),
                    (46, "ty", constant(5.0)),
                    (46, "tz", constant(6.0)),
                ],
            ),
        };
        for (frame, expected) in [(0.0, [8.0, 8.0, 3.0]), (1.0, [-4.0, 8.0, 5.0])] {
            for mirror in [false, true] {
                let expected = glam::Vec3::from(expected) * glam::Vec3::new(if mirror { -1.0 } else { 1.0 }, 1.0, 1.0);
                assert!(glam::Vec3::from(motion.root(frame, mirror)).distance(expected) < 0.00001);
            }
        }
        motion.ch.nodes[0][4] = None;
        assert_eq!(motion.root(0.0, false), [3.0, 8.0, 10.0]);
    }

    #[test]
    fn grapple_limit_checks_the_updated_signed_byte() {
        let next = NextMotion { request: 0x2000_162b, limit: 3, alternate: 5673, increment: 1 };
        let mut count = 0;
        assert_eq!(next.advance(&mut count), 0x2000_162b);
        assert_eq!(next.advance(&mut count), 0x2000_162b);
        assert_eq!(next.advance(&mut count), 0x2000_1629);
        assert_eq!(count, 3);
        count = i8::MAX;
        assert_eq!(next.advance(&mut count), 0x2000_162b);
        assert_eq!(count, i8::MIN);
        let no_increment = NextMotion { increment: 0, ..next };
        count = 3;
        assert_eq!(no_increment.advance(&mut count), 0x2000_1629);
        assert_eq!(count, 3);
    }
}

/// Contact resistance authored by setup 40 (rcc_resist_check).
#[derive(Clone, Copy, Debug)]
pub struct Resistance {
    pub mask: u32,
    pub damage_floor: i32,
    pub damage_limit: i32,
    pub damage_percent: i32,
    pub reject_knockdown: bool,
    pub slow_frames: u8,
    pub slow_rate: f32,
}

/// A motion's move record.
#[derive(Clone, Debug, Default)]
pub struct Move {
    pub id: u32,
    /// the motion header's flags (F+0x310)
    pub flags: u32,
    pub flags2: u32,
    /// smd_smooth (setup 33), controlling entry/recovery interpolation.
    pub smooth_flags: u16,
    pub next: Option<NextMotion>,
    /// smd_set_rot_num resets the hold counter on entry, not every frame.
    pub rotation_counter: Option<i8>,
    /// Setup type 23 overrides the half-turn on entry (header flag 0x400000).
    pub entry_turn: Option<i16>,
    /// Rotation on leaving the motion (types 6, 7 or 15; header bit 0x100).
    pub exit_turn: Option<i16>,
    /// Setup type 25 (F+0x28), including restricted throw escape attempts.
    pub state_flags_b: u32,
    /// Setup 26, F+0x2c. Bit 3 permits one hit-resistance event.
    pub state_flags_c: u32,
    pub resistance: Option<Resistance>,
    /// smd_kao_mot (setup 27): separate authored facial motion.
    pub face_motion: Option<u32>,
    /// smd_kao_muke (setup 32): zero disables this fighter's tracking;
    /// nonzero asks the opponent not to track this fighter.
    pub gaze_rule: Option<u8>,
    /// smd_ringout: outward speed and vertical speed in gravity units.
    pub ringout_speed: Option<(f32, f32)>,
    pub hit_start: Option<i32>,
    pub hit_end: Option<i32>,
    pub recovery_end: Option<i32>,
    pub attack: Option<Attack>,
    /// setup type 6: the victim's motion id and the damage
    pub throw: Option<(u32, i32)>,
    /// Setup 10: situation mask and replacement motion (search_shift_data_adr).
    pub links: Vec<(u32, u32)>,
    /// Setup 10 also delays a hit-dependent replacement until this frame.
    pub hit_links: Vec<(u32, i32, u32)>,
    pub air: Option<Air>,
    pub jump: Option<Jump>,
    pub targets: Vec<Target>,
    pub windows: Option<Windows>,
    /// setup type 5 of a reaction motion: launch angle and energy (motion_launch_override_type5)
    pub launch: Option<(i32, f32)>,
    /// setup type 11: damage by distance (damage_a, damage_b, dist_a, dist_b, dist_c)
    pub by_distance: Option<(i32, i32, f32, f32, f32)>,
    /// setup type 13, `smd_kaesare`: the attack's class (F+0x31c) and the reversal it forces (F+0x324)
    pub kaesare: Option<(u32, u32)>,
    /// setup type 14, `smd_kaeseru`: what a catch motion reverses (F+0x320)
    pub kaeseru: Option<u32>,
    pub sabaki: Vec<Sabaki>,
    pub attack_sounds: Vec<AttackSound>,
    pub state_flags_a: u32,
    pub timeline: Vec<Event>,
    pub cameras: Vec<CameraEvent>,
    pub throw_checks: Vec<ThrowCheck>,
    pub drinks: Vec<DrinkEvent>,
    pub branches: Vec<Branch>,
    /// Victim animation frame at which the throw's base damage lands (setup type 7).
    pub throw_damage_frame: Option<i32>,
}

impl Move {
    /// pp_revise (0x1fe260): timeline control of automatic facing. Motion
    /// entry clears this byte; each event modifies it until another event.
    pub fn revise_flags_at(&self, frame: i32) -> u8 {
        let mut flags = 0;
        for event in self.timeline.iter().filter(|e| e.frame <= frame && matches!(e.kind.as_str(), "revise" | "state47")) {
            match event.id {
                0 => flags = 1,
                1 => flags &= !1,
                2 => flags |= 2,
                3 => flags |= 4,
                4 => flags = 0,
                5 => flags |= 8,
                _ => {}
            }
        }
        flags
    }

    /// rob_info_sub (SLUS-20616 0x20e370): ground attacks may target
    /// knockdown animations before the victim reaches its lying idle.
    pub fn ground_target_at(&self, frame: i32) -> bool {
        let flags = self.flags_at(frame);
        let lying = flags & 0xc00 != 0;
        flags & 0x44000 != 0x44000 && (self.state_flags_b & 0x40 != 0 || (lying && self.flags_a_at(frame) & 0x40_0000 == 0))
    }

    /// Motion flags modified by the authored set/clear timeline events.
    pub fn flags_at(&self, frame: i32) -> u32 {
        let mut flags = self.flags;
        for event in self.timeline.iter().filter(|e| e.frame <= frame) {
            match event.kind.as_str() {
                "set_flag_bit" if (0..32).contains(&event.id) => flags |= 1 << event.id,
                "clear_flag_bit" if (0..32).contains(&event.id) => flags &= !(1 << event.id),
                "set_flags_c00" => flags |= 0xc00,
                "turn" | "add_762" => flags |= 0x100,
                _ => {}
            }
        }
        flags
    }

    /// pp_turn (0x1fe560) adds a signed angle to F+0x2e4 and enables
    /// the exit turn. rob_info uses this facing immediately; the skeleton's
    /// base yaw takes the turn only when the next motion starts.
    pub fn exit_turn_at(&self, frame: i32) -> i16 {
        let mut angle = self.exit_turn.unwrap_or(if self.flags & 0x100 != 0 { i16::MIN } else { 0 });
        for event in self.timeline.iter().filter(|e| e.frame <= frame && matches!(e.kind.as_str(), "turn" | "add_762")) {
            angle = angle.wrapping_add(event.id as i16);
        }
        if self.flags_at(frame) & 0x100 != 0 {
            angle
        } else {
            0
        }
    }

    /// rob_info (SLUS-20616 0x201558): crouching is a posture reached
    /// partway through a transition, not simply the current down input.
    pub fn crouching_at(&self, frame: i32, len: i32) -> bool {
        let flags = self.flags_at(frame);
        if flags & 1 != 0 {
            return flags & 0x0800_2000 != 0;
        }
        if flags & 0x2000 != 0 {
            flags & 0x4000 != 0 || self.flags2 & 0x80 != 0 || self.flags2 & 0xff == 3 || frame > len / 2
        } else {
            self.flags2 & 0x80 != 0 && frame <= len / 2
        }
    }

    /// F+0x24 motion flags, including sabaki and the stagger grab window.
    pub fn flags_a_at(&self, frame: i32) -> u32 {
        let mut flags = self.state_flags_a;
        for event in self.timeline.iter().filter(|e| e.frame <= frame && (0..32).contains(&e.id)) {
            match event.kind.as_str() {
                "set_bit_24" => flags |= 1 << event.id,
                "clear_bit_24" => flags &= !(1 << event.id),
                _ => {}
            }
        }
        flags
    }

    pub fn flags_b_at(&self, frame: i32) -> u32 {
        self.timeline.iter().filter(|e| e.frame <= frame).fold(self.state_flags_b, |flags, e| match e.kind.as_str() {
            "set_bit_28" => flags | (1 << (e.id as u32 & 31)),
            "clear_bit_28" => flags & !(1 << (e.id as u32 & 31)),
            _ => flags,
        })
    }

    pub fn flags_c_at(&self, frame: i32) -> u32 {
        self.timeline.iter().filter(|e| e.frame <= frame).fold(self.state_flags_c, |flags, e| match e.kind.as_str() {
            "set_bit_2c" => flags | (1 << (e.id as u32 & 31)),
            "clear_bit_2c" => flags & !(1 << (e.id as u32 & 31)),
            _ => flags,
        })
    }
}

/// A MOTHEAD branch record (VF4's 16 bytes, docs/move_input.md 3.2; the pack's `cond`, `mask`, `value` words): the
/// input conditions (table 0x5161e8 indices), the hold condition, the frame window, and its pc-list's instructions,
/// one from each entry (list mode moves to the next entry after each).
#[derive(Clone, Debug, Default)]
pub struct Branch {
    pub flags: u8,
    pub cond: [u8; 2],
    pub hold: u8,
    pub hold_frames: u16,
    pub window: (i32, i32),
    pub ins: Vec<[u32; 2]>,
    pub direction_pattern: Option<vf4::ctrl::Script>,
}

/// Move records by motion name, and names by global id (`gameplay/moves_<bank>.json`).
fn load_moves(root: &Path, bank: &str, moves: &mut HashMap<String, Move>, names: &mut HashMap<u32, String>) -> Result<Option<RecoveryPoses>> {
    let v = json(root, &format!("gameplay/moves_{}.json", bank.to_lowercase()))?;
    for m in v["mothead"]["motions"].as_array().context("no move records")? {
        let name = m["name"].as_str().unwrap_or_default().to_string();
        let id = m["global_id"].as_u64().unwrap_or(0) as u32;
        let mut rec = Move { id, flags: num(&m["flags"]).unwrap_or(0) as u32, flags2: num(&m["flags2"]).unwrap_or(0) as u32, ..Move::default() };
        for s in m["setup"].as_array().into_iter().flatten() {
            match s["type"].as_u64() {
                Some(0) => {
                    rec.next = num(&s["next"]).map(|n| NextMotion {
                        request: n as u32,
                        limit: num(&s["limit"]).unwrap_or(0xffff) as u16,
                        alternate: num(&s["alternate"]["id"]).or_else(|| num(&s["alternate"])).unwrap_or(0) as u16,
                        increment: num(&s["increment"]).unwrap_or(1) as i8,
                    });
                }
                Some(39) => rec.rotation_counter = num(&s["u8_0"]).map(|n| n as i8),
                // (recovery_end -1: none, the motion runs to its end; LAU_TIG_CMB_PU_01 goes on to its next motion)
                Some(1) => (rec.hit_start, rec.hit_end, rec.recovery_end) = (Some(int(s, "hit_start")), Some(int(s, "hit_end")), Some(int(s, "recovery_end")).filter(|&r| r >= 0)),
                Some(2) if rec.air.is_none() => {
                    rec.air = Some(Air {
                        takeoff: num(&s["u16_2"]).map_or(-1, |t| if t == 0xffff { -1 } else { t as i32 }),
                        land_win: int(s, "u16_4"),
                        land_frame: int(s, "u16_6").max(int(s, "u16_4")),
                        land_h: f(s, "f32_12"),
                        gmul: 1.0 + f(s, "f32_16"),
                        vmul: f(s, "f32_20"),
                    })
                }
                Some(8) => rec.jump = Some(Jump { frames: int(s, "u16_0"), offset: [f(s, "f32_4"), f(s, "f32_8")], gmul: 1.0 + f(s, "f32_12") }),
                Some(3) if rec.attack.is_none() => {
                    rec.attack = Some(Attack {
                        attr: int(s, "attr") as u8,
                        reaction: int(s, "reaction") as u8,
                        hit_level: int(s, "hit_level"),
                        class: int(s, "u8_3") as usize,
                        sound_effect: int(s, "u8_5") as usize,
                        damage: int(s, "damage"),
                        opt: int(s, "u16_8"),
                        angle: int(s, "angle"),
                        flags: num(&s["flags"]).unwrap_or(0) as u32,
                    })
                }
                Some(4) => {
                    let w = |k: &str| s[k].as_i64().unwrap_or(-1) as i32;
                    rec.windows = Some(Windows { guard: int(s, "u16_0"), hit: int(s, "u16_2"), counter: int(s, "u16_4"), grow: f(s, "f32_8"), recovery: [w("w16"), w("w18"), w("w20")] })
                }
                Some(13) => rec.kaesare = Some((num(&s["flags_a"]).unwrap_or(0) as u32, num(&s["flags_b"]).unwrap_or(0) as u32)),
                Some(10) => {
                    let mask = num(&s["result_mask"]).or_else(|| num(&s["u32_0"])).unwrap_or(0) as u32;
                    let motion = num(&s["motion"]["id"]).unwrap_or(0) as u32;
                    rec.links.push((mask, motion));
                    let frame = num(&s["frame"]).unwrap_or_else(|| num(&s["u32_4"]).unwrap_or(0) as u16 as i16 as i64) as i32;
                    rec.hit_links.push((mask, frame, motion));
                }
                Some(14) => rec.kaeseru = Some(num(&s["flags"]).unwrap_or(0) as u32),
                Some(11) => rec.by_distance = Some((int(s, "damage_a"), int(s, "damage_b"), f(s, "dist_a"), f(s, "dist_b"), f(s, "dist_c"))),
                Some(6) if rec.throw.is_none() => {
                    rec.throw = Some((s["victim_motion"]["id"].as_u64().unwrap_or(0) as u32, int(s, "damage")));
                    rec.exit_turn = Some(int(s, "u16_4") as u16 as i16);
                }
                Some(7) => {
                    rec.throw_damage_frame = Some(int(s, "u16_0") as u16 as i16 as i32);
                    rec.exit_turn = Some(int(s, "x16_2") as u16 as i16);
                }
                Some(15) => rec.exit_turn = Some(int(s, "u16_0") as u16 as i16),
                Some(23) => rec.entry_turn = Some(int(s, "u16_0") as u16 as i16),
                Some(25) => rec.state_flags_b = num(&s["flags"]).unwrap_or(0) as u32,
                Some(26) => rec.state_flags_c = num(&s["flags"]).or_else(|| num(&s["u16_0"])).unwrap_or(0) as u32,
                Some(40) if s["kind"] == "resist" => {
                    rec.resistance = Some(Resistance {
                        mask: num(&s["mask"]).unwrap_or(0) as u32,
                        damage_floor: int(s, "damage_floor"),
                        damage_limit: int(s, "damage_limit"),
                        damage_percent: int(s, "damage_percent"),
                        reject_knockdown: int(s, "reject_knockdown") != 0,
                        slow_frames: int(s, "slow_frames").max(0) as u8,
                        slow_rate: f(s, "slow_rate"),
                    });
                }
                Some(24) => rec.state_flags_a = num(&s["flags"]).unwrap_or(0) as u32,
                Some(30) => rec.sabaki.push(Sabaki {
                    mask: num(&s["mask"]).unwrap_or(0) as u32,
                    reactions: ["motion_a", "motion_b"].map(|k| num(&s[k]["id"]).unwrap_or(0) as u32),
                    relative_side: int(s, "side") == 1,
                    follow: num(&s["follow"]["id"]).or_else(|| num(&s["follow"])).unwrap_or(0) as u32,
                }),
                Some(35) => {
                    rec.attack_sounds.push(AttackSound { kind: int(s, "sound_kind") as u8, id: num(&s["sound_id"]).unwrap_or(0) as u32, result_mask: num(&s["result_mask"]).unwrap_or(0) as u32 })
                }
                Some(31) => rec.ringout_speed = Some((f(s, "f32_0"), f(s, "f32_4"))),
                Some(27) => rec.face_motion = num(&s["u16_0"]).filter(|&id| id > 0).map(|id| id as u32),
                Some(32) => rec.gaze_rule = Some(int(s, "u8_0") as u8),
                Some(33) => rec.smooth_flags |= int(s, "x16_0") as u16,
                _ => {}
            }
        }
        for e in m["timeline"].as_array().into_iter().flatten() {
            if matches!(e["kind"].as_str(), Some("drink" | "drink_loss" | "opponent_drink_loss")) {
                rec.drinks.push(DrinkEvent {
                    frame: int(e, "frame"),
                    amount: int(e, "amount") * if e["kind"] == "drink" { 1 } else { -1 },
                    condition: int(e, "condition") as u8,
                    opponent: e["kind"] == "opponent_drink_loss",
                });
            }
            if e["kind"] == "throw_check" {
                rec.throw_checks.push(ThrowCheck {
                    frame: int(e, "frame"),
                    motion: num(&e["motion"]["id"]).unwrap_or(0) as u32,
                    eligibility: num(&e["eligibility"]).unwrap_or(0) as u32,
                    alignment: int(e, "alignment") as u16,
                    reach: f(e, "reach"),
                });
            }
            if e["kind"] == "target" {
                rec.targets.push(serde_json::from_value(e.clone()).context("invalid movement target")?);
            }
            if matches!(e["kind"].as_str(), Some("camera" | "camera_reset")) {
                rec.cameras.push(CameraEvent {
                    frame: int(e, "frame"),
                    camera: if e["kind"] == "camera_reset" { -1 } else { int(e, "camera") },
                    bank: int(e, "bank") as u8,
                    end_frame: int(e, "end_frame"),
                });
            }
            // (ex_damage: its damage; b12, pp_set_down_cnt: the lock)
            let id = num(&e["sound_id"])
                .or_else(|| num(&e["style"]))
                .or_else(|| num(&e["face"]))
                .or_else(|| num(&e["eye"]))
                .or_else(|| num(&e["id"]))
                .or_else(|| num(&e["damage"]))
                .or_else(|| num(&e["u16_2"]))
                .or_else(|| num(&e["end_frame"]))
                .or_else(|| num(&e["bit"]))
                .or_else(|| num(&e["value"]))
                .or_else(|| num(&e["mode"]))
                .unwrap_or(-1) as i32;
            rec.timeline.push(Event { frame: int(e, "frame"), kind: if e["type"].as_u64() == Some(38) { "fall".into() } else { e["kind"].as_str().unwrap_or_default().into() }, id });
        }
        for b in m["branches"].as_array().into_iter().flatten() {
            let (cond, mask) = (num(&b["cond"]).unwrap_or(0) as u32, num(&b["mask"]).unwrap_or(0) as u32);
            let mut ins: Vec<_> = b["refs"].as_array().into_iter().flatten().map(|r| [0, 1].map(|k| num(&r["words"][k]).unwrap_or(0) as u32)).collect();
            let direction_pattern = vf4::ctrl::Script::direction_pattern(&ins).map(|(pattern, count)| {
                ins.drain(..count);
                pattern
            });
            let window = ((mask >> 16) as u16 as i16 as i32, num(&b["value"]).unwrap_or(0) as u16 as i16 as i32);
            rec.branches.push(Branch { flags: cond as u8, cond: [(cond >> 8) as u8, (cond >> 16) as u8], hold: (cond >> 24) as u8, hold_frames: mask as u16, window, ins, direction_pattern });
        }
        names.entry(id).or_insert_with(|| name.clone());
        moves.entry(name).or_insert(rec);
    }
    if v["smooth"]["format"] == "vf4_evo_smooth" {
        let poses: RecoveryPoses = serde_json::from_value(v["smooth"].clone())?;
        if !poses.blend_frames.is_finite()
            || poses.blend_frames <= 0.0
            || poses.nodes.iter().any(|&n| n >= 47)
            || poses.poses.iter().flatten().any(|p| p.matrices.len() != poses.nodes.len() || p.matrices.iter().flatten().chain(&p.scalars).any(|v| !v.is_finite()))
        {
            bail!("invalid recovery poses for {bank}");
        }
        Ok(Some(poses))
    } else {
        Ok(None)
    }
}

/// A joint of the fighter's rig (`<costume>.rig.json`): name, parent, the inverse bind it is posed with.
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub inv_bind: [f32; 16],
}

/// A body sphere (collision.json, the character record's 26-sphere table): on a joint, an offset, a radius.
#[derive(Clone, Debug)]
pub struct Sphere {
    pub joint: String,
    pub offset: [f32; 3],
    pub radius: f32,
}

/// A knockback class (physics.json, 0x56dcb0): launch angles and energies.
#[derive(Clone, Copy, Debug, Default)]
pub struct KnockClass {
    pub angle_down_hit: i32,
    pub angle_normal: i32,
    pub angle_airborne: i32,
    pub angle_counter: i32,
    pub angle_crouch: i32,
    pub energy_mult: f32,
    pub down_hit_energy: f32,
    pub launch_normal: f32,
    pub launch_airborne: f32,
    pub launch_counter: f32,
    pub launch_crouch: f32,
}

/// The shared tables.
pub struct Common {
    pub throws: Option<vf4::throws::Rules>,
    pub input: vf4::ctrl::InputRules,
    pub bank: Bank,
    pub moves: HashMap<String, Move>,
    pub names: HashMap<u32, String>,
    /// hit reaction tables (0x45d850): table -> group -> 4 columns of motion ids
    pub reactions: Vec<Vec<[u32; 4]>>,
    pub reaction_names: HashMap<u32, String>,
    /// Standing/crouching and face-down variants of the normal fall.
    pub normal_down: [Option<String>; 4],
    /// Per-character hip-height boundary for an airborne normal reaction.
    pub low_air_height: Vec<f32>,
    pub knock: Vec<KnockClass>,
    pub gravity: f32,
    /// per character id: weight (kg), lowest launch root height
    pub weights: Vec<(f32, f32)>,
    /// Per character: ordinary and small jump flight durations, in frames.
    pub jump_airtime: Vec<[f32; 2]>,
    pub jump_max_distance: Vec<f32>,
    pub jump_retarget_last_frame: i32,
    /// limb (attack reaction) -> sphere mask (0x56dbe0), its mirror limb (0x56dba0)
    pub limbs: Vec<(u32, usize)>,
    pub push: [f32; 6],
    pub collision: Value,
    /// motion name -> launch override (setup type 5 of a reaction motion)
    pub launch: HashMap<String, (i32, f32)>,
    pub basic: Value,
}

impl Common {
    pub fn load(root: &Path) -> Result<Self> {
        let mut moves = HashMap::new();
        let mut names = HashMap::new();
        load_moves(root, "cmn", &mut moves, &mut names)?;
        let r = json(root, "gameplay/reactions.json")?;
        let reactions = r["tables"]
            .as_array()
            .context("no reaction tables")?
            .iter()
            .map(|t| t["groups"].as_array().into_iter().flatten().map(|g| [0, 1, 2, 3].map(|i| g[i].as_u64().unwrap_or(0) as u32)).collect())
            .collect();
        let reaction_names: HashMap<u32, String> = r["names"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?.to_string()))).collect();
        let normal_down = std::array::from_fn(|i| {
            // Older converters combined pairs of u16 IDs into invalid u32s.
            // Leave those entries absent so the runtime can use named defaults.
            let id = r["specials"]["td_normal"][i].as_u64().filter(|&id| id > 0 && id <= u16::MAX as u64)? as u32;
            reaction_names.get(&id).or_else(|| names.get(&id)).cloned()
        });
        let p = json(root, "gameplay/physics.json")?;
        let low_air_height = p["characters"]["entries"].as_array().into_iter().flatten().map(|e| f(e, "low_air_height")).collect();
        let knock = p["knockback_classes"]["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| KnockClass {
                angle_down_hit: int(e, "angle_down_hit"),
                angle_normal: int(e, "angle_normal"),
                angle_airborne: int(e, "angle_airborne"),
                angle_counter: int(e, "angle_counter"),
                angle_crouch: int(e, "angle_crouch"),
                energy_mult: f(e, "energy_mult"),
                down_hit_energy: f(e, "down_hit_energy"),
                launch_normal: f(e, "launch_mult_normal"),
                launch_airborne: f(e, "launch_mult_airborne"),
                launch_counter: f(e, "launch_mult_counter"),
                launch_crouch: f(e, "launch_mult_crouch"),
            })
            .collect();
        let weights = p["characters"]["entries"].as_array().into_iter().flatten().map(|e| (f(e, "weight_kg"), f(e, "launch_min_root_height"))).collect();
        let jump_airtime = p["characters"]["entries"].as_array().into_iter().flatten().map(|e| [f(e, "jump_airtime_frames"), f(e, "small_jump_airtime_frames")]).collect();
        let jump_max_distance = p["characters"]["entries"].as_array().into_iter().flatten().map(|e| f(e, "jump_max_distance")).collect();
        let launch =
            p["motion_launch_override_type5"]["entries"].as_array().into_iter().flatten().filter_map(|e| Some((e["motion"].as_str()?.to_string(), (int(e, "angle"), f(e, "energy"))))).collect();
        let collision = json(root, "gameplay/collision.json")?;
        let limbs = collision["limbs"].as_array().into_iter().flatten().map(|l| (num(&l["mask"]).unwrap_or(0) as u32, l["mirror_limb"].as_u64().unwrap_or(0) as usize)).collect();
        let k = &collision["constants"];
        let c = |key: &str| k.as_object().and_then(|o| o.iter().find(|(n, _)| n.starts_with(key))).and_then(|(_, v)| v.as_f64()).unwrap_or(0.0) as f32;
        let push = [c("push_k_base"), c("push_k_lin"), c("push_k_quad"), c("push_k_per_pair"), c("dir_lock_distance"), c("max_separation")];
        Ok(Self {
            throws: if kumite_fs::exists(&root.join("gameplay/throws.json")) { Some(vf4::throws::Rules::parse(json(root, "gameplay/throws.json")?)?) } else { None },
            input: if kumite_fs::exists(&root.join("gameplay/input.json")) {
                vf4::ctrl::InputRules::from_json(json(root, "gameplay/input.json")?).context("gameplay/input.json")?
            } else {
                vf4::ctrl::InputRules::default()
            },
            bank: Bank::load(root, "cmn")?,
            moves,
            names,
            reactions,
            reaction_names,
            normal_down,
            low_air_height,
            knock,
            gravity: p["constants"]["gravity_per_frame2"]["value"].as_f64().unwrap_or(0.002_994_445) as f32,
            weights,
            jump_airtime,
            jump_max_distance,
            jump_retarget_last_frame: int(&p["constants"]["jump_retarget_last_frame"], "value"),
            limbs,
            push,
            collision,
            launch,
            basic: json(root, "gameplay/basic_motions.json")?,
        })
    }
}

/// Evolution's kamae descriptor: ordinary input permissions and reaction
/// behavior for a special stance. Older packs only used the normal stance.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub struct Style {
    pub guard: bool,
    pub movement: u8,
    pub reaction: u8,
}

impl Default for Style {
    fn default() -> Self {
        Self { guard: true, movement: 3, reaction: 0 }
    }
}

/// A fighter of the pack (its manifest's entry) in one costume.
#[derive(serde::Deserialize)]
pub struct RecoveryPoses {
    pub nodes: Vec<usize>,
    pub blend_frames: f32,
    pub poses: Vec<Option<RecoveryPose>>,
}

#[derive(serde::Deserialize)]
pub struct RecoveryPose {
    pub matrices: Vec<[f32; 16]>,
    pub scalars: [f32; 2],
}

pub struct Fighter {
    pub dir: String,
    pub name: String,
    pub char_id: usize,
    pub costume: usize,
    pub bank: Bank,
    pub moves: HashMap<String, Move>,
    pub names: HashMap<u32, String>,
    pub ctrl: Value,
    pub command_motions: std::collections::BTreeMap<u16, u16>,
    /// the basic motion table's names (stance, crouch, guard, walks, dashes, evades...: basic_motions.json roles)
    pub basic: Vec<Option<String>>,
    /// Normal stance followed by the character's special stance tables.
    pub basic_styles: Vec<Vec<Option<String>>>,
    pub styles: Vec<Style>,
    pub recovery_poses: Option<RecoveryPoses>,
    pub skeleton: usize,
    /// Character record +0x24, applied before entry/recovery interpolation.
    pub hip_offset: f32,
    /// Character record +0x20, used to align attacks to a shorter opponent.
    pub attack_height: f32,
    pub joints: Vec<Joint>,
    pub secondary: vf4::secondary::Rig,
    pub spheres: Vec<Sphere>,
    pub model: PathBuf,
    pub faces: [Option<PathBuf>; 3],
    pub talking_face: Option<(PathBuf, vf4::face::Rig)>,
}

/// The renderable portion of a fighter, also used for scripted appearances
/// where a VF4 match and its motion banks are unnecessary.
pub struct Costume {
    pub skeleton: usize,
    pub joints: Vec<Joint>,
    pub spheres: Vec<Sphere>,
    pub secondary: vf4::secondary::Rig,
    pub model: PathBuf,
}

impl Costume {
    pub fn read(root: &Path, c: &Value, char_id: usize, collision: &Value) -> Result<Self> {
        let rig = json(root, c["rig"].as_str().unwrap_or_default())?;
        let joints = rig["joints"]
            .as_array()
            .context("a rig without joints")?
            .iter()
            .map(|j| Joint {
                name: j["name"].as_str().unwrap_or_default().into(),
                parent: j["parent"].as_u64().map(|p| p as usize),
                inv_bind: std::array::from_fn(|i| j["inv_bind"][i].as_f64().unwrap_or(0.0) as f32),
            })
            .collect::<Vec<_>>();
        if joints.iter().any(|j| j.parent.is_some_and(|p| p >= joints.len())) {
            bail!("a rig's joint has no parent there");
        }
        let spheres: Vec<Sphere> = collision["characters"]
            .as_array()
            .and_then(|cs| cs.iter().find(|c| c["char_id"].as_u64() == Some(char_id as u64)))
            .and_then(|c| c["spheres"].as_array())
            .map(|s| {
                s.iter()
                    .map(|s| Sphere { joint: s["node"].as_str().unwrap_or("k_kosi").into(), offset: std::array::from_fn(|i| s["offset"][i].as_f64().unwrap_or(0.0) as f32), radius: f(s, "radius") })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            skeleton: rig["skeleton"].as_u64().unwrap_or(0) as usize,
            secondary: vf4::secondary::Rig::load(root, &joints, &spheres)?,
            joints,
            spheres,
            model: root.join(c["file"].as_str().context("missing costume model")?),
        })
    }
}

impl Fighter {
    /// The fighter `dir` (AKI, LAU, ...) in costume `costume` (0: 1P) from the pack's game root `root`.
    pub fn load(root: &Path, manifest: &Value, common: &Common, dir: &str, costume: usize) -> Result<Self> {
        let Some(e) = manifest["fighters"].as_array().into_iter().flatten().find(|f| f["dir"].as_str() == Some(dir)) else { bail!("no fighter {dir} in the pack") };
        let label = e["bank"].as_str().context("no motion bank")?;
        let char_id = e["char_id"].as_u64().unwrap_or(0) as usize;
        let mut moves = HashMap::new();
        let mut names = HashMap::new();
        let recovery_poses = load_moves(root, label, &mut moves, &mut names)?;
        let c = e["costumes"].get(costume).or_else(|| e["costumes"].get(0)).context("no costume")?;
        let Costume { skeleton, joints, spheres, secondary, model } = Costume::read(root, c, char_id, &common.collision)?;
        let basic_record = common.basic["characters"].as_array().and_then(|cs| cs.iter().find(|c| c["char_id"].as_u64() == Some(char_id as u64)));
        let basic_styles: Vec<Vec<Option<String>>> = basic_record
            .and_then(|c| c["tables"].as_array())
            .map(|tables| {
                tables.iter().map(|t| t.as_array().into_iter().flatten().map(|id| id.as_u64().and_then(|id| common.basic["names"][id.to_string()].as_str()).map(str::to_string)).collect()).collect()
            })
            .unwrap_or_default();
        let basic = basic_styles.first().cloned().unwrap_or_default();
        let styles = basic_record.and_then(|c| c.get("styles")).map(|v| serde_json::from_value(v.clone())).transpose()?.unwrap_or_default();
        Ok(Self {
            dir: dir.into(),
            name: e["name"].as_str().unwrap_or(dir).into(),
            char_id,
            costume,
            bank: Bank::load(root, label)?,
            moves,
            names,
            ctrl: json(root, e["ctrl"].as_str().unwrap_or_default())?,
            command_motions: vf4::command::Commands::load(root, char_id)?.motion_numbers(),
            basic,
            basic_styles,
            styles,
            recovery_poses,
            skeleton,
            hip_offset: basic_record.map_or(0.0, |r| f(r, "hip_offset")),
            attack_height: basic_record.map_or(0.0, |r| f(r, "attack_height")),
            secondary,
            joints,
            spheres,
            model,
            talking_face: c["talking_face"].as_str().map(|file| vf4::face::Rig::load(root, char_id, costume).map(|rig| (root.join(file), rig))).transpose()?,
            faces: std::array::from_fn(|i| {
                c["faces"].as_array().into_iter().flatten().find(|f| f["name"].as_str().is_some_and(|n| n.ends_with(&format!("_{:02}", i + 1)))).and_then(|f| f["file"].as_str()).map(|f| root.join(f))
            }),
        })
    }
}
