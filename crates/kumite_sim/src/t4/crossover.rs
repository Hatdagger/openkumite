//! A single T4 controller observed by the shared match. No second native fight.
use super::*;
use crate::crossover::{Attack, Contact, Level, Sweep, View};
use glam::Vec3;

fn level(bits: u16) -> Level {
    if bits & 0x18 == 0x18 {
        Level::SpecialLow
    } else if bits & 8 != 0 {
        Level::Low
    } else if bits & 1 == 0 {
        Level::High
    } else {
        Level::Mid
    }
}
fn falls(l: &MoveList, r: u16) -> bool {
    let m = l.dest(u32::from(r));
    l.word(m, 1).unwrap_or(0) & 4 != 0 || l.word(m, 7).unwrap_or(0) >> 8 & 0xff != 0
}

/// Reaction `r`'s rise (Attack::rise): its motion's hips' height over the floor (track 4), the highest over the first.
fn rise(l: &MoveList, r: u16) -> Option<f32> {
    let m = l.dest(u32::from(r));
    let hips = |k: u32| l.sample_at(m, k as f32).0[4];
    let first = hips(0);
    (first > 0.0).then(|| (0..l.len(m)).map(hips).fold(first, f32::max) / first - 1.0)
}

pub(super) fn quadrant(l: &MoveList, off: u16) -> u16 {
    let b = |k: usize| l.moves.bounds.get(k).copied().unwrap_or(0);
    let a = off.wrapping_add(b(0));
    if a <= b(1) {
        0
    } else if a <= b(1).wrapping_add(b(2)) {
        3
    } else if a <= b(1).wrapping_add(b(2)).wrapping_add(b(3)) {
        2
    } else {
        1
    }
}

impl Fight {
    /// A paired result move still needs its authored entry options. Merely
    /// playing its motion skips the partner assigned by the reaction record.
    pub fn crossover_link_victory(&mut self, lists: [&MoveList; 2]) -> bool {
        let [a, b] = &mut self.p;
        let l = lists[0];
        if l.word(a.mv, 2).unwrap_or(0) >> 8 & 255 != 8 {
            return false;
        }
        let Some(entry) = l.moves.cancels.iter().chain(&l.moves.groups).find(|e| l.dest(e[2]) == a.mv && e[3] & 0x3C00 == 0x1800) else { return false };
        let Some((0, rx, ..)) = l.hit_record(a.mv, |c, p| a.test(l, c, p)) else { return false };
        if l.moves.reactions.get(rx as usize).and_then(|r| r.get(0x34..0x36)).is_none() {
            return false;
        }
        a.look(l, b.hips);
        b.look(lists[1], a.hips);
        a.see(b, lists[1]);
        // The round dispatcher has selected the motion already. Its paired
        // entry preserves a same-motion frame, so begin before frame one to
        // start both roles together in the next native step.
        a.at_frame(0);
        a.pend = Some((a.mv, entry[3], 0));
        true
    }

    /// The hit pass precedes the native cancel walk. External contacts arrive
    /// after the single-actor step, so finish that walk on this same frame.
    /// `k`: the thrower's side, the other its partner.
    pub fn crossover_link_grab(&mut self, lists: [&MoveList; 2], k: usize) {
        let [p0, p1] = &mut self.p;
        let (a, b) = if k == 0 { (p0, p1) } else { (p1, p0) };
        a.look(lists[k], b.hips);
        b.look(lists[1 - k], a.hips);
        (a.opp_side, a.opp_state) = (b.side, b.state());
        a.see(b, lists[1 - k]);
        (a.hit, a.done[0]) = (true, Some((1 - k) as u8));
        if a.pend.is_none() {
            a.pend = a.walk(lists[k], a.mv, a.frame);
        }
        // The shared director owns the normal fight view. Its native T4
        // counterpart has not followed movement since the previous pair;
        // restart it on today's actors before easing into the throw event.
        self.event = None;
        self.cam.step((&self.p[0], lists[0]), (&self.p[1], lists[1]), true, None);
    }

    /// `lo`: side 1's list, the stand-in the CPU (when on) reads as its opponent ([`Self::crossover_stand_in`]).
    pub fn crossover_step(&mut self, l: &MoveList, lo: &MoveList, pad: crate::input::Pad, other: &View, axis: Vec3) {
        self.count = self.count.wrapping_add(1);
        if self.cpu.is_some() {
            self.crossover_stand_in(1, lo, other);
        }
        self.crossover_actor(0, [l, lo], pad, other, axis);
    }

    /// TTT fighters in Tekken 4 (EXTRA FIGHTERS, OpenKumite's own): the sides `native` play their own lists against
    /// the foreign fighters `views` (the other side's), the others stand in for theirs; the fight camera and its event
    /// cameras step first as [`Fight::step_lent`]'s, and the walls move the native roots after.
    pub fn extra_step(&mut self, l: [&MoveList; 2], native: [bool; 2], pads: [crate::input::Pad; 2], views: [&View; 2], axis: Vec3) {
        self.count = self.count.wrapping_add(1);
        for f in &mut self.p {
            f.sparks.clear();
            f.named.clear();
            f.floor.clone_from(&self.camera_events.floor);
        }
        if self.sides {
            let shown = self.event.as_ref().filter(|e| e.w > 0.99).map(|_| self.camera().0);
            self.cam.step((&self.p[0], l[0]), (&self.p[1], l[1]), false, shown);
            self.events(l);
        }
        for k in 0..2 {
            if native[k] {
                self.p[k].cpu = self.cpu_sides[k] || (k == 1 && self.dummy);
                self.crossover_actor(k, l, pads[k], views[1 - k], axis);
                let f = &mut self.p[k];
                let o = std::mem::take(&mut f.wall_off);
                f.crossover_shift(o);
            } else {
                self.crossover_stand_in(k, l[k], views[k]);
            }
        }
    }

    /// Side `k`'s frame by its own list `l[k]` against the foreign fighter `other`; the CPU reads side `1 - k` as its
    /// opponent.
    fn crossover_actor(&mut self, k: usize, l: [&MoveList; 2], pad: crate::input::Pad, other: &View, axis: Vec3) {
        let f = &mut self.p[k];
        let at = other.position * 1000.0;
        let hips = [at.x, at.y + 900.0, at.z];
        f.opp_hips = hips;
        // the opponent's head as it stands (0x1B0E78's bone 3); an adapter without one: 1650 mm over its root
        f.opp_head = other.head.map_or([at.x, at.y + 1650.0, at.z], |h| (h * 1000.0).to_array());
        f.opp_place.0 = [at.x, at.z];
        f.opp_place.1 = [at.x, at.z];
        f.dist = ((f.hips[0] - at.x).powi(2) + (f.hips[2] - at.z).powi(2)).sqrt();
        f.opp_state = if other.down {
            4
        } else if other.air {
            0x202
        } else if other.crouch {
            1
        } else {
            2
        };
        f.opp_act = if other.attacking { [1, 60, 1] } else { [0; 3] };
        f.opp_evade = 0;
        // The foreign actor has no native T4 controller to update its side.
        // Classify its observed heading with this move list's native bounds,
        // just as the temporary partner will be classified when a grab links.
        let yaw = other.forward.x.atan2(other.forward.z);
        let to = angle_to(hips, f.hips);
        let off = ((yaw * 10430.378) as i32 as u16).wrapping_sub(to);
        f.opp_side = quadrant(l[k], off);
        f.right = (at - Vec3::new(f.hips[0], 0.0, f.hips[2])).dot(axis) < 0.0;
        f.sparks.clear();
        f.start_points(l[k]);
        f.advance(l[k], None);
        f.timed_effects(l[k]);
        f.update(l[k], hips);
        (f.rise, f.was_y) = (f.hips[1] - f.was_y, f.hips[1]);
        f.end_points(l[k]);
        f.look(l[k], hips);
        f.struck_now = false;
        f.throw_dmg = (0, 0);
        let mut bits = pad_bits(pad, !f.right);
        // the CPU's pad (0x1C3D90, run at the frame's end before the walks as in Fight::step_lent), taken while
        // `cpu_control`
        if let (Some(cpu), true) = (self.cpu.as_mut(), self.cpu_sides[k]) {
            let pad = cpu.pad(&mut self.rand, k, [&self.p[0], &self.p[1]], l, self.count, self.cpu_mode);
            if self.cpu_control {
                bits = pad;
            }
        }
        self.p[k].step(l[k], bits);
    }

    /// The CPU's opponent (crossover-v1, OpenKumite's own): side `j` a fighter of list `lo` standing where the foreign
    /// fighter stands, its health; down when it is down, back in the stance when it stands again, a blow of `lo` of the
    /// same level and nearest damage at its first active frame when the foreign strike is live, and the reactions of
    /// the other side's blows ([`Self::crossover_stand_in_hit`]). The CPU reads its move, frame and posture as a T4
    /// fighter's.
    fn crossover_stand_in(&mut self, j: usize, lo: &MoveList, other: &View) {
        let at = other.position * 1000.0;
        let jin = self.p[1 - j].hips;
        let head = self.p[1 - j].bone(3);
        let b = &mut self.p[j];
        let paired = b.crossover_paired(lo);
        if !paired {
            if other.down && b.state() & 4 == 0 {
                b.crossover_down(lo);
            } else if !other.down && !other.air && (b.state() & 4 != 0 || b.air) {
                let yaw = b.yaw;
                b.crossover_renew(lo, [at.x, at.z], yaw, true);
            } else if let Some(a) = other.attack.as_ref().filter(|_| b.dmg == 0) {
                let damage = a.damage * HEALTH / 10000;
                let proxy = (0..lo.moves.moves.len() as u32)
                    .filter_map(|m| {
                        let (d, ..) = lo.hit_record(m, |_, _| false)?;
                        (d & 0x3fff != 0 && d & 0x4000 == 0 && level(lo.word(m, 2).unwrap_or(0) as u16) == a.level).then_some((((d & 0x3fff) as i32 - damage).abs(), m))
                    })
                    .min();
                if let Some((_, m)) = proxy {
                    b.play(lo, m);
                    b.at_frame((lo.word(m, 12).unwrap_or(0) & 0xFF).max(1));
                }
            }
        }
        (b.opp_hips, b.opp_head, b.health) = (jin, head, other.health * HEALTH / 10000);
        b.start_points(lo);
        b.advance(lo, None);
        b.timed_effects(lo);
        b.update(lo, jin);
        b.end_points(lo);
        b.look(lo, jin);
        b.struck_now = false;
        b.step(lo, 0);
        if !paired {
            b.crossover_shift([at.x - b.hips[0], at.z - b.hips[2]]);
        }
    }

    /// Side 0's blow `hit` on the foreign fighter, taken by the CPU's stand-in as T4's reaction to it.
    pub fn crossover_stand_in_hit(&mut self, lo: &MoveList, hit: &Contact) {
        if self.cpu.is_some() && !self.p[1].crossover_paired(lo) {
            self.p[1].crossover_hit(lo, hit);
        }
    }
}

impl Fighter {
    /// Neutral/movement states that can accept a fresh CPU command. Do not use
    /// another game's dormant controller to decide whether this actor is stunned.
    pub fn crossover_ready(&self, l: &MoveList) -> bool {
        self.crossover_recovered(l) && self.state() & 4 == 0 && self.dmg == 0
    }

    pub fn crossover_grab(&self, l: &MoveList, floor: f32) -> Option<crate::crossover::Grab> {
        let (damage, ..) = l.hit_record(self.mv, |c, p| self.test(l, c, p))?;
        if damage != 0x4000 || self.done[0].is_some() || self.live == 0 {
            return None;
        }
        let world = |p: [i32; 3]| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 1000.0 + Vec3::Y * floor;
        Some(crate::crossover::Grab {
            low: false,
            name: format!("t4_{:04x}", l.motion_of(self.mv)),
            volumes: self.attack.iter().take(self.live.min(2)).map(|s| Sweep { from: world([s[0], s[1], s[2]]), to: world([s[3], s[4], s[5]]), radius: 0.0 }).collect(),
        })
    }

    pub fn crossover_paired(&self, l: &MoveList) -> bool {
        self.pair != 0 || self.thrown || self.throw_due(l).is_some()
    }

    pub fn crossover_recovered(&self, l: &MoveList) -> bool {
        !self.crossover_paired(l) && !self.air && (self.state() & 4 != 0 || self.state() & 0x200 == 0) && l.word(self.mv, 2).unwrap_or(0) >> 8 & 255 < 10
    }

    /// A fresh fighter of `l` in my place (a stand-in back in its stance, a throw's partner, one a throw released),
    /// keeping the arena's walls and the points the walls last held: one put inside a wall is pushed back out by its
    /// first pose ([`Fighter::new`] has no walls, and a first pose tests no path).
    pub fn crossover_renew(&mut self, l: &MoveList, root: [f32; 2], facing: u16, auto_guard: bool) {
        let old = std::mem::replace(self, Fighter::new(l, root, facing, auto_guard));
        (self.walls, self.wall_brk, self.wall_last) = (old.walls, old.wall_brk, old.wall_last);
    }

    pub fn crossover_down(&mut self, l: &MoveList) {
        self.take(l, l.dest(0x8004), 0, 1);
        self.pose(l);
    }

    pub fn crossover_rebound(&mut self) {
        self.pushback.clear();
        self.push_values = 0;
        self.vel = [0; 2];
    }

    pub fn crossover_shift(&mut self, d: [f32; 2]) {
        self.shift(d);
        for p in &mut self.hurt {
            p[0] += d[0] as i32;
            p[2] += d[1] as i32;
        }
        for p in &mut self.attack {
            for i in [0, 3] {
                p[i] += d[0] as i32;
                p[i + 2] += d[1] as i32;
            }
        }
        for p in &mut self.spheres {
            p[0] += d[0];
            p[2] += d[1];
        }
    }

    pub fn crossover_body(&self, floor: f32) -> Vec<Sweep> {
        self.spheres
            .iter()
            .filter(|s| s[3] > 0.0)
            .map(|s| {
                let at = Vec3::new(s[0], s[1], s[2]) / 1000.0 + Vec3::Y * floor;
                Sweep { from: at, to: at, radius: s[3] / 1000.0 }
            })
            .collect()
    }

    pub fn crossover_view(&self, l: &MoveList, floor: f32) -> View {
        let world = |p: [i32; 3]| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 1000.0 + Vec3::Y * floor;
        let hit = l.hit_record(self.mv, |c, p| self.test(l, c, p));
        let blow = hit.filter(|h| self.done[0].is_none() && h.0 & 0x3fff != 0 && h.0 & 0x4000 == 0).map(|(damage, rx, cr, _)| {
            let rec = l.moves.reactions.get(rx as usize).map(Vec::as_slice).unwrap_or_default();
            let down = |strong| reaction(rec, false, strong, false, self.opp_state, 0, cr).is_some_and(|(r, _)| falls(l, r));
            let rise = reaction(rec, false, false, false, self.opp_state, 0, cr).filter(|&(r, _)| falls(l, r)).and_then(|(r, _)| rise(l, r));
            // the push's turn off straight away by the reaction's class (0x1A41B4: away less the record's direction)
            let turn = |guarded, strong| {
                let dir = reaction(rec, guarded, strong, false, self.opp_state, self.opp_side, cr).and_then(|(_, c)| pushback(rec, u32::from(c))).map_or(0, |p| p.1);
                -f32::from(dir as i16) * std::f32::consts::TAU / 65536.0
            };
            Attack {
                name: format!("t4_{:04x}", l.motion_of(self.mv)),
                // (0x1A5C08: a blow reaches the postures its +0x154 shares with the opponent's state, a lying one's 4 too)
                level: if self.opp_state & 4 != 0 && self.level & 4 != 0 { Level::Ground } else { level(self.level) },
                damage: (damage & 0x3fff) as i32 * 10000 / HEALTH,
                native_damage: (damage & 0x3fff) as i32,
                impulses: None,
                turn: Some([turn(false, false), turn(false, true), turn(true, false)]),
                limb: l.word(self.mv, 11).unwrap_or(0) & 0xff,
                stun: (damage & 0x3fff) * 4 / 5 + 8,
                guard_stun: 12,
                counter_stun: (damage & 0x3fff) + 8,
                kick: l.word(self.mv, 11).map(|w| w & 0xff > 12),
                counter_damage: (damage & 0x3fff) as i32 * 10000 / HEALTH * 120 / 100,
                knockdown: down(false),
                counter_knockdown: down(true),
                rise,
                unblockable: self.level & 0x18 == 0,
                volumes: self.attack.iter().take(self.live.min(2)).map(|s| Sweep { from: world([s[0], s[1], s[2]]), to: world([s[3], s[4], s[5]]), radius: 0.0 }).collect(),
            }
        });
        // its first live frame: word 12's low byte (as crossover_stand_in starts a blow there)
        let first = (l.word(self.mv, 12).unwrap_or(0) & 0xFF).max(1);
        let (attack, windup) = match blow {
            Some(a) if self.live > 0 => (Some(a), None),
            Some(a) if self.dmg > 0 && self.frame < first => (None, Some((a, first - self.frame))),
            _ => (None, None),
        };
        let yaw = f32::from(self.yaw) * std::f32::consts::TAU / 65536.0;
        let state = self.state();
        View {
            position: Vec3::new(self.hips[0] / 1000.0, floor, self.hips[2] / 1000.0),
            forward: Vec3::new(yaw.sin(), 0.0, yaw.cos()),
            health: self.health.max(0) * 10000 / HEALTH,
            crouch: state & 1 != 0,
            guard: self.guard != 0 && self.nog == 0,
            down: state & 4 != 0 && !self.air,
            air: self.air || (state & 0x200 != 0 && state & 4 == 0),
            attacking: self.dmg > 0 && self.frame <= l.word(self.mv, 12).unwrap_or(0) >> 8 & 0xff,
            invulnerable: self.thrown,
            hurt: self.hurt.iter().zip(HURT_RADII[self.body.min(2)]).map(|(&p, r)| Sweep { from: world(p), to: world(p), radius: r as f32 / 1000.0 }).collect(),
            attack,
            // game bone 3, the head the native look-at turns to (0x1B0E78)
            head: Some(Vec3::from(self.bone(3)) / 1000.0 + Vec3::Y * floor),
            windup,
        }
    }

    pub fn crossover_connected(&mut self, blocked: bool, counter: bool) {
        self.hit = true;
        self.done[0] = Some(1);
        self.blocked = blocked;
        self.strong = counter;
    }

    pub fn crossover_hit(&mut self, l: &MoveList, hit: &Contact) {
        self.crossover_impact = crate::crossover::Impact::from_hit(hit);
        self.crossover_turn = hit.attack.turn.and_then(|t| t.get(if hit.blocked { 2 } else { usize::from(hit.counter) }).copied());
        let damage = hit.attack.damage * HEALTH / 10000;
        if !hit.blocked {
            self.health = (self.health - damage).max(0);
        }
        // Select a native reaction record, retaining its classes and pushback.
        // Record ids themselves are never shared between games.
        let best = l
            .moves
            .moves
            .iter()
            .enumerate()
            .filter_map(|(i, _)| {
                let (d, rx, cr, _) = l.hit_record(i as u32, |_, _| false)?;
                if d == 0 || d & 0x4000 != 0 {
                    return None;
                }
                let rec = l.moves.reactions.get(rx as usize)?;
                // A Tekken vulnerability window must not turn a foreign non-launcher
                // into a launcher. Preserve airborne/down reactions, but let the
                // source attack decide whether the special float is permitted.
                let state = if hit.attack.knockdown { self.state() } else { self.state() & !0x400 };
                let (r, class) = reaction(rec, hit.blocked, hit.counter, self.counter && hit.attack.knockdown, state, self.side, cr)?;
                let down = falls(l, r) || class & 0x2000 != 0;
                // A lethal jab is still a jab. The native reaction's health-zero
                // cancel takes its KO collapse; choosing a falling attack here
                // instead can replace that knee collapse with an upward tumble.
                let score = ((d & 0x3fff) as i32 - damage).abs() + if !hit.blocked && down != hit.attack.knockdown { 1000 } else { 0 };
                Some((score, r, class, cr, rec))
            })
            .min_by_key(|x| x.0);
        if let Some((_, r, mut class, cr, rec)) = best {
            self.rec = rec.clone();
            self.counter_rec = cr;
            self.struck_by = damage as i16;
            self.swing = hit.attack.volumes.first().map_or(0, |s| ((s.to.y - s.from.y) * 1000.0) as i32);
            self.strong = hit.counter;
            self.struck = true;
            self.struck_now = true;
            if let Some(k) = u32::from(r).checked_sub(0x801a).filter(|k| *k < 6) {
                self.shortcut = k as u16;
                if matches!(k, 2 | 5) && self.juggle == 0 {
                    class |= 0x8000;
                }
            }
            self.code = u32::from(r);
            self.pend = Some((l.dest(u32::from(r)), u32::from(class), self.frame));
            self.pend_end = None;
            self.by_end = 1;
        }
    }
}
