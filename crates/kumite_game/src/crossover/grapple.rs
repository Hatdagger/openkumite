//! Paired actions use the thrower's native controller for both authored roles.
//! The other role is a pose/damage adapter, not a second simulated opponent.
use super::*;
use crate::tekken;
use crate::virtua_fighter::vf4;
use kumite_sim::crossover::{Attack, Level};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Tekken,
    Virtua,
    /// The DOA2 seat's throw or hold, its stand-in the partner.
    Doa2,
}

pub(super) struct Pair {
    pub source: Source,
    pub attacker: usize,
    pub camera: vf4::camera::Camera,
    pub previous_flags: [u32; 2],
    pub camera_request: Option<(usize, u32, i32, usize)>,
    pub frames: u32,
    pub connected: bool,
    pub name: String,
    pub health: i32,
    pub source_rig: super::retarget::Rig,
    pub target_rig: super::retarget::Rig,
}

pub(super) struct Fade {
    pub seat: usize,
    pub frame: u32,
    pub pose: Vec<glam::Mat4>,
}

fn tekken_pad(p: Buttons) -> Pad {
    Pad { left: p.left, right: p.right, up: p.up, down: p.down, buttons: u8::from(p.p) | (u8::from(p.k) << 1), ..Default::default() }
}
fn virtua_pad(p: Pad) -> Buttons {
    Buttons { left: p.left, right: p.right, up: p.up, down: p.down, p: p.buttons & 3 != 0, k: p.buttons & 8 != 0, g: p.buttons & 4 != 0 }
}

impl Match {
    pub(super) fn release_grapple(&mut self) {
        let Some(attacker) = self.grappling() else { return };
        let victim = self.views[1 - attacker].clone();
        if attacker == 1 {
            if let Some(t) = &mut self.t4 {
                t.crossover_release(victim.position, victim.forward, victim.health, victim.down);
            } else {
                self.tekken.fight.crossover_release(victim.position, victim.forward, victim.health, victim.down);
            }
        } else if let Some(b) = &mut self.br3 {
            b.release(&victim);
        } else if let Some(d) = &mut self.doa2 {
            d.release(victim.position, victim.forward, victim.health, victim.down);
        } else {
            self.virtua.crossover_release(&self.setup, victim.position, victim.forward, victim.health, victim.down);
        }
        if let Some(d) = &mut self.doa2 {
            d.paired = false;
        }
        if let Some(pose) = self.pose_override[1 - attacker].take() {
            self.pose_fade = Some(Fade { seat: 1 - attacker, frame: 0, pose });
        }
        self.pair = None;
        self.refresh();
    }

    // Keep authored grip spacing when a wall moves a paired action. Separation
    // is deliberately disabled, but walls and low-body ring-out remain active.
    pub(super) fn grapple_boundaries(&mut self, before: [Vec3; 2]) {
        let Some(attacker) = self.grappling() else { return };
        for seat in 0..2 {
            let view = &self.views[seat];
            let mut push = self.cage_position(view.position) - view.position;
            if self.vf4_walls {
                if self.enclosed {
                    push = self.setup.stage.crossover_wall_position(before[seat], view.position, 0.35) - view.position;
                } else {
                    let delta = view.position - before[seat];
                    let body: Vec<_> = view.hurt.iter().map(|b| kumite_sim::crossover::Sweep { from: b.to - delta, ..*b }).collect();
                    push = self.virtua.crossover_external_walls(&self.setup, &body, false).0;
                }
            }
            if let Some(w) = &self.walls {
                let from = before[seat];
                let to = view.position + push;
                let steps = (from.distance(to) / 0.05).ceil().clamp(1.0, 512.0) as u32;
                let mut safe = from;
                for n in 1..=steps {
                    let at = from.lerp(to, n as f32 / steps as f32);
                    if w.blocked(at * tekken::UNITS) {
                        break;
                    }
                    safe = at;
                }
                push += (safe - to).with_y(0.0);
            }
            if push.length_squared() > 1e-8 {
                self.wall_contacts[seat] += 1;
                if let (true, Some(d)) = (self.doa2_seat() == Some(attacker), &mut self.doa2) {
                    d.pair_shift(push);
                    self.shift(1 - attacker, push);
                } else if attacker == 1 {
                    self.virtua.crossover_pair_shift(push);
                    self.shift(0, push);
                } else {
                    if let Some(t) = &mut self.t4 {
                        for seat in 0..2 {
                            t.crossover_shift(seat, push);
                        }
                    } else {
                        for f in &mut self.tekken.fight.fighters {
                            f.position += push * tekken::UNITS;
                        }
                    }
                    self.shift(1, push);
                }
                self.refresh();
            }
        }
        // A throw bypasses normal separation and ground sampling. Follow
        // the deck after any wall correction, retaining the lift animation.
        if let Some(g) = &self.doa2_ground {
            let floor = self.views.each_ref().map(|v| g.height(v.position.x, v.position.z));
            if let (true, Some(d)) = (self.doa2_seat() == Some(attacker), &mut self.doa2) {
                d.pair_shift(Vec3::Y * (floor[attacker] - d.ground().height(0., 0.)));
                d.set_floor(floor[attacker]);
            } else if attacker == 0 {
                if let Some(t) = &mut self.t4 {
                    t.crossover_set_floor(floor[0]);
                } else {
                    for (f, y) in self.tekken.fight.fighters.iter_mut().zip(floor) {
                        f.floor = y * tekken::UNITS;
                    }
                }
            } else {
                self.virtua.crossover_pair_shift(Vec3::Y * (floor[1] - self.setup.stage.floor_y));
                self.setup.stage.floor_y = floor[1];
            }
            self.refresh();
        }
        if self.vf4_walls
            && !self.enclosed
            && self.phase == Phase::Fight
            && let Some(loser) = (0..2).find(|&i| self.setup.stage.crossover_ringout(&self.views[i].hurt))
        {
            self.grapple_pose();
            self.release_grapple();
            self.award_ringout(loser);
        }
    }

    pub fn grappling(&self) -> Option<usize> {
        self.pair.as_ref().map(|p| p.attacker)
    }

    pub(super) fn try_grab(&mut self) {
        let doa = self.doa2_seat();
        if let Some(i) = doa.filter(|_| self.pair.is_none() && self.doa2.as_ref().is_some_and(|d| d.held)) {
            // the DOA2 seat's hold took the last frame's blow: the attacker is its partner now
            self.begin_pair(i, Source::Doa2, "doa2_hold".into(), true);
            self.throws[i] += 1;
            return;
        }
        if self.pair.is_some() || !self.hits.is_empty() {
            return;
        }
        let left = if let Some(d) = self.doa2.as_ref().filter(|_| doa == Some(0)) {
            d.grab(&self.views[1])
        } else if let Some(t) = &self.t4 {
            t.crossover_grab()
        } else {
            self.tekken.fight.crossover_grab(&self.tekken.spheres()[0])
        };
        let right = if self.br3.is_some() {
            None
        } else if let Some(d) = &self.doa2 {
            d.grab(&self.views[0])
        } else {
            self.virtua.crossover_grab(&self.setup)
        };
        // A simultaneous grab is resolved in alternating seat order.
        let grabs = [left, right];
        for i in if self.frame & 1 == 0 { [0, 1] } else { [1, 0] } {
            let Some(g) = &grabs[i] else { continue };
            if !g.touches(&self.views[1 - i]) {
                continue;
            }
            let source = if doa == Some(i) {
                Source::Doa2
            } else if i == 0 {
                Source::Tekken
            } else {
                Source::Virtua
            };
            let connected = match source {
                Source::Doa2 => {
                    if let Some(d) = &mut self.doa2 {
                        d.begin_throw(&self.views[1 - i]);
                    }
                    false
                }
                Source::Virtua => {
                    if !self.virtua.crossover_begin_throw(&self.setup, &self.views[0]) {
                        continue;
                    }
                    true
                }
                Source::Tekken => {
                    if let Some(t) = &mut self.t4 {
                        t.crossover_begin_throw(&self.views[1]);
                    } else {
                        self.tekken.fight.crossover_begin_throw(&self.views[1]);
                    }
                    false
                }
            };
            self.begin_pair(i, source, g.name.clone(), connected);
            if connected {
                self.throws[i] += 1;
            }
            break;
        }
    }

    fn begin_pair(&mut self, i: usize, source: Source, name: String, connected: bool) {
        // The authored partner can wear a different costume, with a different
        // joint order. Its palette must be decoded using that partner's rig.
        let tekken_slot = usize::from(source == Source::Tekken);
        let virtua_slot = usize::from(source == Source::Virtua);
        let doa = self.doa2_seat();
        let left = if let Some(c) = self.doa2_character.as_ref().filter(|_| doa == Some(0)) {
            super::retarget::Rig::doa2(c)
        } else {
            super::retarget::Rig::character(self.t4.as_ref().map_or(&self.tekken.bodies[tekken_slot].character, |t| &*t.characters[tekken_slot]), self.t4.as_ref().map(|t| t.crossover_scale()))
        };
        let right = match (&self.br3, &self.doa2_character) {
            (Some(b), _) => b.rig(),
            (_, Some(c)) if doa == Some(1) => super::retarget::Rig::doa2(c),
            _ => super::retarget::Rig::vf4(&self.setup.fighters[virtua_slot].joints),
        };
        let (source_rig, target_rig) = if i == 0 { (left, right) } else { (right, left) };
        self.pair = Some(Pair {
            source,
            attacker: i,
            camera: self.new_grapple_camera(),
            camera_request: None,
            previous_flags: std::array::from_fn(|i| self.setup.info(i, &self.virtua.f[i].mot.name).map_or(0, |m| m.flags)),
            frames: 0,
            connected,
            name: name.clone(),
            health: self.views[1 - i].health,
            source_rig,
            target_rig,
        });
        log::info!("crossover grab P{} {}", i + 1, name);
        self.refresh();
    }

    pub(super) fn pair_view(&mut self) {
        let Some(p) = &self.pair else { return };
        match p.source {
            Source::Doa2 => {
                if let Some(d) = &self.doa2 {
                    self.views[1 - p.attacker] = d.view_of(1);
                }
            }
            Source::Virtua => self.views[0] = self.virtua.crossover_view_at(&self.setup, 1),
            Source::Tekken => {
                self.views[1] = if let Some(t) = &self.t4 { t.crossover_partner_view() } else { self.tekken.fight.crossover_view_at(&self.tekken.spheres()[1], 1) };
            }
        }
        // The paired controller is the only hit pass while these roles are bound.
        for v in &mut self.views {
            v.attack = None;
        }
    }

    pub(super) fn step_grapple(&mut self, pads: (Pad, Buttons)) {
        let Some(mut pair) = self.pair.take() else { return };
        pair.frames += 1;
        if let Some(t) = &mut self.t4 {
            t.sounds.clear();
        }
        let (connected, recovered) = match pair.source {
            Source::Doa2 => {
                self.participants().pair_step(pair.attacker, pads);
                self.doa2.as_ref().map_or((false, true), |d| (d.f.sides[1].b32 == 1, d.pair_recovered()))
            }
            Source::Virtua => {
                let mut p = [pads.1, virtua_pad(pads.0)];
                for (p, f) in p.iter_mut().zip(&self.virtua.f) {
                    if f.state.free() {
                        *p = Buttons::default();
                    }
                }
                pair.previous_flags = std::array::from_fn(|i| self.setup.info(i, &self.virtua.f[i].mot.name).map_or(0, |m| m.flags));
                self.virtua.crossover_pair_step(&self.setup, p);
                (true, self.virtua.crossover_pair_recovered())
            }
            Source::Tekken => {
                if let Some(t) = &mut self.t4 {
                    t.crossover_pair_step([pads.0, tekken_pad(pads.1)]);
                    (t.crossover_pair_connected(), t.crossover_pair_recovered())
                } else {
                    self.tekken.crossover_pair_step([pads.0, tekken_pad(pads.1)]);
                    (self.tekken.fight.fighters.iter().any(|f| f.locked || f.thrown), self.tekken.fight.crossover_pair_recovered())
                }
            }
        };
        if connected && !pair.connected {
            self.throws[pair.attacker] += 1;
            pair.connected = true;
        }
        let attacker = pair.attacker;
        let old_health = pair.health;
        self.pair = Some(pair);
        self.refresh();
        let victim = self.views[1 - attacker].clone();
        if attacker == 1 {
            if let Some(t) = &mut self.t4 {
                t.fight.p[0].health = (victim.health * kumite_sim::t4::HEALTH + 9999) / 10000;
                let current = self.player_position();
                self.shift(0, victim.position - current);
            } else {
                let f = &mut self.tekken.fight.fighters[0];
                f.health = ((i64::from(victim.health) * i64::from(f.max_health) + 9999) / 10000) as i32;
                f.position = victim.position.with_y(0.0) * tekken::UNITS;
                f.offset = Vec3::ZERO;
                f.floor = victim.position.y * tekken::UNITS;
            }
        } else if let Some(b) = &mut self.br3 {
            b.partner(&victim);
        } else if let Some(d) = &mut self.doa2 {
            d.health = victim.health;
            let current = d.position();
            d.shift(victim.position - current);
        } else {
            self.virtua.f[0].hp = (victim.health * vf4::fight::MAX_HP + 9999) / 10000;
            self.virtua.f[0].pos = victim.position;
        }
        if victim.health < old_health {
            let amount = old_health - victim.health;
            let native = if self.doa2_seat() == Some(attacker) {
                amount * crate::dead_or_alive::doa2::action::crossover::HEALTH / 10000
            } else if attacker == 1 {
                amount * vf4::fight::MAX_HP / 10000
            } else if self.t4.is_some() {
                amount * kumite_sim::t4::HEALTH / 10000
            } else {
                (i64::from(amount) * i64::from(self.tekken.fight.fighters[0].max_health) / 10000 / i64::from(kumite_sim::ONE)) as i32
            };
            self.hit_count[attacker] += 1;
            self.hits.push(Contact {
                attacker,
                blocked: false,
                counter: false,
                point: victim.position + Vec3::Y * 0.4,
                attack: Attack {
                    name: self.pair.as_ref().map_or_else(String::new, |p| p.name.clone()),
                    level: Level::Mid,
                    damage: amount,
                    native_damage: native,
                    impulses: None,
                    turn: None,
                    limb: 0,
                    stun: 0,
                    knockdown: victim.down,
                    counter_knockdown: false,
                    rise: None,
                    counter_stun: 0,
                    guard_stun: 0,
                    kick: None,
                    counter_damage: amount,
                    unblockable: true,
                    volumes: Vec::new(),
                },
            });
            if let Some(t) = &mut self.t4 {
                t.crossover_impacts(&self.hits);
            }
        }
        self.grapple_pose();
        let Some(pair) = &mut self.pair else { return };
        pair.health = victim.health;
        let finish = (pair.connected && recovered) || (!pair.connected && pair.frames > 20);
        if finish {
            log::info!("crossover grapple recovered P{} after {} frames", attacker + 1, pair.frames);
            self.release_grapple();
        }
    }
}

impl Match {
    pub(super) fn own_world_pose(&self, seat: usize) -> Vec<glam::Mat4> {
        if let (1, Some(b)) = (seat, &self.br3) {
            return b.world_pose();
        }
        if let (true, Some(d)) = (self.doa2_seat() == Some(seat), &self.doa2) {
            return doa2_pose(d, 0, self.doa2_character.as_ref());
        }
        if seat == 1 {
            return self.setup.pose(0, &self.virtua.f[0]);
        }
        let (pose, place) = self.t4.as_ref().map_or_else(|| self.tekken.pose(0), |t| t.crossover_pose(0));
        pose.into_iter().map(|m| place * m).collect()
    }
    pub(super) fn grapple_pose(&mut self) {
        if let Some(pair) = &self.pair {
            let (seat, source) = match pair.source {
                Source::Doa2 => (1 - pair.attacker, self.doa2.as_ref().map_or_else(Vec::new, |d| doa2_pose(d, 1, self.doa2_character.as_ref()))),
                Source::Virtua => (0, self.setup.pose(1, &self.virtua.f[1])),
                Source::Tekken => {
                    let (pose, place) = self.t4.as_ref().map_or_else(|| self.tekken.pose(1), |t| t.crossover_pose(1));
                    (1, pose.into_iter().map(|m| place * m).collect())
                }
            };
            self.pose_override[seat] = Some(pair.target_rig.map(&pair.source_rig, &source));
        } else if let Some(mut fade) = self.pose_fade.take() {
            fade.frame += 1;
            let weight = (fade.frame as f32 / 8.0).min(1.0);
            let pose = self.own_world_pose(fade.seat);
            self.pose_override[fade.seat] = Some(
                pose.iter()
                    .zip(&fade.pose)
                    .map(|(to, from)| {
                        let (scale, a, p) = from.to_scale_rotation_translation();
                        let (_, b, q) = to.to_scale_rotation_translation();
                        glam::Mat4::from_scale_rotation_translation(scale, a.slerp(b, weight), p.lerp(q, weight))
                    })
                    .collect(),
            );
            if fade.frame < 8 {
                self.pose_fade = Some(fade);
            } else {
                self.pose_override[fade.seat] = None;
            }
        }
        // Retargeting moves the major joints. T4's skin also weights helper
        // bones beside those joints; bind-local helpers leave forearm/wrist
        // vertices following the upper arm during an elbow bend. Re-solve
        // them for both the foreign pose and its fade back to native control.
        if let (Some(t4), Some(pose)) = (&self.t4, &mut self.pose_override[0]) {
            t4.crossover_helpers(pose);
        }
    }
}

/// A DOA2 side's bones as world matrices per costume node (nodes past the 23 bones stay identity).
pub(super) fn doa2_pose(d: &crate::dead_or_alive::doa2::action::crossover::Cross, side: usize, c: Option<&kumite_assets::Character>) -> Vec<glam::Mat4> {
    let bones = &d.f.sides[side].sk.bones;
    (0..c.map_or(bones.len(), |c| c.nodes.len())).map(|b| bones.get(b).map_or(glam::Mat4::IDENTITY, |m| glam::Mat4::from_cols_slice(&m.0.concat()))).collect()
}
