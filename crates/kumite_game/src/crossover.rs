//! Crossover singles. One clock and contact pass for Tekken, VF4, DOA2 and BR3.
//! VF4 stages retain their native walls and ring regardless of who occupies the second seat.
use crate::Game;
use anyhow::Result;
use glam::Vec3;
use kumite_assets::Assets;
use kumite_sim::{
    crossover::{contacts, Contact, View},
    input::Pad,
    Floor, Walls,
};
use kumite_vf4::fight::{Buttons, Fight, Setup};
use std::{path::Path, sync::Arc};

pub mod br3;
mod camera;
pub use camera::ActionCamera;
mod grapple;
mod intro;
mod result;
mod result_contact;
pub(crate) mod retarget;
pub mod sparring;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Intro,
    Ready,
    Fight,
    Ko,
    Replay,
    Result,
    Over,
}

/// A DOA2 side as replayed: its fighters and their faces, hands and chests (the voices' mouths play back with them).
type Doa2Shown = ([kumite_doa2::commands::Side; 2], [[kumite_doa2::face::Morph; 2]; 2], [[kumite_doa2::face::Hand; 2]; 2], [kumite_doa2::face::Chest; 2]);

fn doa2_shown(f: &kumite_doa2::commands::Fight) -> Doa2Shown {
    (f.sides, f.faces, f.hands, f.chests)
}

fn doa2_show(f: &mut kumite_doa2::commands::Fight, s: Doa2Shown) {
    (f.sides, f.faces, f.hands, f.chests) = s;
}

struct ReplayFrame {
    hits: Vec<Contact>,
    tekken: [crate::Snapshot; 2],
    virtua: kumite_vf4::fight::Fighter,
    positions: [Vec3; 2],
    axis: Vec3,
    fences: [bool; 24],
    t4: Option<crate::t4::CrossoverSnapshot>,
    br3: Option<br3::State>,
    doa2: Option<Doa2Shown>,
    pose_override: [Option<Vec<glam::Mat4>>; 2],
    camera: Option<ActionCamera>,
}

pub struct Match {
    pub tekken: Game,
    pub t4: Option<crate::t4::T4Fight>,
    /// The Tekken 4 fighter has no Tag namesake to be sized to: Tekken 4's own size.
    pub t4_own_size: bool,
    pub setup: Setup,
    pub virtua: Fight,
    pub br3: Option<br3::Fighter>,
    br3_after_replay: Option<br3::State>,
    /// The DOA2 fighter. Against BR3 it plays P1, against Tekken it plays P2.
    pub doa2: Option<kumite_doa2::action::crossover::Cross>,
    /// Its costume, for retargeting paired actions.
    pub doa2_character: Option<kumite_assets::Character>,
    pub views: [View; 2],
    pub phase: Phase,
    pub frame: u64,
    pub phase_frame: u32,
    intro_seat: usize,
    intro_frames: u32,
    ready_frames: u32,
    pub clock: u32,
    pub round_frames: u32,
    pub rounds: u32,
    pub wins: [u32; 2],
    pub winner: Option<usize>,
    pub hits: Vec<Contact>,
    pair: Option<grapple::Pair>,
    pub throws: [u32; 2],
    pub pose_override: [Option<Vec<glam::Mat4>>; 2],
    pose_fade: Option<grapple::Fade>,
    pub hit_count: [u32; 2],
    pub blocked_count: [u32; 2],
    /// Actual active strikes, including whiffs; not the AI's requested inputs.
    pub attacks_seen: [std::collections::BTreeSet<String>; 2],
    pub wall_contacts: [u32; 2],
    pub floor: Option<Arc<Floor>>,
    pub walls: Option<Arc<Walls>>,
    pub doa2_cage: Option<kumite_doa2::ground::Cage>,
    pub doa2_ground: Option<Arc<kumite_doa2::ground::Ground>>,
    pub vf4_walls: bool,
    enclosed: bool,
    /// Loser of a ring-out, independent of remaining health.
    pub ring_out: Option<usize>,
    pub ring_outs: [u32; 2],
    fence_break_window: u32,
    fence_rebound: bool,
    after_fences: Option<[bool; 24]>,
    /// Per seat: how far below the ring floor its body has dropped off the ring, and its fall speed.
    out_drop: [f32; 2],
    out_speed: [f32; 2],
    pub spawn: [Vec3; 2],
    pub screen_right: Vec3,
    replay: std::collections::VecDeque<ReplayFrame>,
    replay_start: usize,
    ko_move_frames: u32,
    after_replay: Option<kumite_vf4::fight::Fighter>,
    doa2_after_replay: Option<Doa2Shown>,
    t4_after_replay: Option<crate::t4::CrossoverSnapshot>,
    result_frames: u32,
    result_pair: Option<(retarget::Rig, retarget::Rig)>,
    result_contact: Option<result_contact::ContactPose>,
    timeout_loser_frames: u32,
    loser_camera: Option<kumite_sim::camera::EndCam>,
    pub result_camera: Option<kumite_sim::camera::View>,
    pub action_camera: Option<ActionCamera>,
    pub air_frames: [u64; 2],
    pub down_frames: [u64; 2],
}

impl Match {
    pub fn load(ttt: &Assets, model: usize, vf4: &Path, fighter: &str) -> Result<Self> {
        Self::load_stage(ttt, model, vf4, fighter, "ARE", false)
    }

    /// VF4 stages share their floor edges, finite-height walls and fence state.
    pub fn load_vf4_stage(ttt: &Assets, model: usize, vf4: &Path, fighter: &str, stage: &str) -> Result<Self> {
        Self::load_stage(ttt, model, vf4, fighter, stage, true)
    }

    fn load_stage(ttt: &Assets, model: usize, vf4: &Path, fighter: &str, stage: &str, vf4_walls: bool) -> Result<Self> {
        let mut tekken = Game::load(ttt, [model, model])?;
        // Slot one supplies the native authored partner during a paired action.
        tekken.bodies[1] = tekken.bodies[0].clone();
        let mut setup = kumite_vf4::setup(vf4, [fighter, fighter], stage)?;
        if !vf4_walls {
            setup.stage.crossover_external_arena();
        }
        let enclosed = if vf4_walls {
            let table: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&vf4.join("gameplay/stages.json"))?)?;
            table["stages"].as_array().into_iter().flatten().any(|s| s["code"] == stage && s["ring"]["kind"] == "wall")
        } else {
            false
        };
        let floor = if vf4_walls { setup.stage.floor_y } else { 0.0 };
        let virtua = Fight::new(&setup);
        let mut m = Self {
            tekken,
            t4: None,
            t4_own_size: false,
            setup,
            virtua,
            br3: None,
            br3_after_replay: None,
            doa2: None,
            doa2_character: None,
            doa2_after_replay: None,
            views: Default::default(),
            phase: Phase::Ready,
            frame: 0,
            phase_frame: 0,
            intro_seat: 0,
            intro_frames: 0,
            ready_frames: 100,
            clock: 3600,
            round_frames: 3600,
            rounds: 2,
            wins: [0; 2],
            winner: None,
            hits: vec![],
            pair: None,
            throws: [0; 2],
            pose_override: [None, None],
            pose_fade: None,
            hit_count: [0; 2],
            blocked_count: [0; 2],
            attacks_seen: Default::default(),
            wall_contacts: [0; 2],
            floor: None,
            walls: None,
            doa2_cage: None,
            doa2_ground: None,
            vf4_walls,
            enclosed,
            ring_out: None,
            ring_outs: [0; 2],
            fence_break_window: 0,
            fence_rebound: false,
            after_fences: None,
            out_drop: [0.0; 2],
            out_speed: [0.0; 2],
            screen_right: Vec3::X,
            replay: Default::default(),
            replay_start: 0,
            ko_move_frames: 0,
            after_replay: None,
            t4_after_replay: None,
            result_frames: 180,
            result_pair: None,
            result_contact: None,
            timeout_loser_frames: 0,
            loser_camera: None,
            result_camera: None,
            action_camera: None,
            air_frames: [0; 2],
            down_frames: [0; 2],
            spawn: [Vec3::new(-0.8, floor, 0.0), Vec3::new(0.8, floor, 0.0)],
        };
        m.reset_round();
        Ok(m)
    }

    /// The DOA2 controller always simulates its own fighter as local side zero.
    /// BR3 occupies the right seat, so DOA2 moves to the left in that pairing.
    pub fn doa2_seat(&self) -> Option<usize> {
        self.doa2.as_ref().map(|_| usize::from(self.br3.is_none()))
    }

    fn step_doa2(&mut self, pads: (Pad, Buttons)) {
        let Some(i) = self.doa2_seat() else { return };
        let Some(d) = &mut self.doa2 else { return };
        let b = if i == 0 {
            let p = pads.0;
            Buttons { left: p.left, right: p.right, up: p.up, down: p.down, g: p.buttons & 1 != 0, p: p.buttons & 2 != 0, k: p.buttons & 4 != 0 }
        } else {
            pads.1
        };
        d.step([b.g, b.p, b.k], [b.left, b.right, b.up, b.down], &self.views[1 - i], self.screen_right);
    }

    pub fn reset_round(&mut self) {
        self.result_pair = None;
        self.result_contact = None;
        self.replay.clear();
        self.timeout_loser_frames = 0;
        self.loser_camera = None;
        self.result_camera = None;
        self.action_camera = None;
        self.after_replay = None;
        self.t4_after_replay = None;
        self.tekken.display = None;
        self.pair = None;
        self.pose_override = [None, None];
        self.pose_fade = None;
        self.tekken.reset_round();
        self.virtua = Fight::new(&self.setup);
        self.phase = Phase::Ready;
        self.phase_frame = 0;
        self.clock = self.round_frames;
        self.winner = None;
        self.ring_out = None;
        self.pair = None;
        self.pose_override = [None, None];
        self.pose_fade = None;
        self.fence_break_window = 0;
        self.fence_rebound = false;
        self.after_fences = None;
        self.out_drop = [0.0; 2];
        self.out_speed = [0.0; 2];
        let doa = self.doa2_seat();
        let f = &mut self.tekken.fight.fighters[0];
        // Tekken adds floor separately in Fighter::root; VF4 anchors include it.
        f.position = self.spawn[0].with_y(0.0) * 1000.0;
        let dir = self.spawn[1] - self.spawn[0];
        self.screen_right = dir.with_y(0.0).normalize_or(Vec3::X);
        f.yaw = dir.x.atan2(dir.z);
        f.root_yaw = f.yaw;
        f.floor = self.spawn[0].y * 1000.0;
        self.setup.stage.floor_y = self.spawn[1].y;
        self.virtua.crossover_place(&self.setup, self.spawn[1], self.spawn[0]);
        if let (Some(i), Some(d)) = (doa, &mut self.doa2) {
            d.reset(self.spawn[i], self.spawn[1 - i]);
        }
        if let Some(b) = &mut self.br3 {
            if self.wins == [0, 0] {
                b.reset(self.spawn[1], self.spawn[0]);
            } else {
                b.next_round(self.spawn[1], self.spawn[0]);
            }
        }
        self.br3_after_replay = None;
        self.doa2_after_replay = None;
        if let Some(t4) = &mut self.t4 {
            if !self.t4_own_size {
                t4.crossover_calibrate(&self.tekken.bodies[0].character);
            }
            t4.crossover_reset(self.spawn[0], (f.yaw * 65536.0 / std::f32::consts::TAU) as i32 as u16);
        }
        self.refresh();
    }

    pub fn rematch(&mut self) {
        self.wins = [0; 2];
        self.reset_round();
    }

    fn refresh(&mut self) {
        let player = if let Some(d) = self.doa2.as_ref().filter(|_| self.br3.is_some()) {
            d.view()
        } else if let Some(t4) = &self.t4 {
            t4.crossover_view(0)
        } else {
            self.tekken.fight.crossover_view(&self.tekken.spheres()[0])
        };
        let other = if let Some(b) = &self.br3 {
            b.view()
        } else if let Some(d) = &self.doa2 {
            d.view()
        } else {
            self.virtua.crossover_view(&self.setup)
        };
        self.views = [player, other];
        self.pair_view();
    }

    fn shift(&mut self, k: usize, delta: Vec3) {
        if let (true, Some(d)) = (self.doa2_seat() == Some(k), &mut self.doa2) {
            d.shift(delta);
        } else if k == 0 {
            if let Some(t4) = &mut self.t4 {
                t4.crossover_shift(0, delta);
            } else {
                self.tekken.fight.fighters[0].position += delta * 1000.0;
            }
        } else if let Some(b) = &mut self.br3 {
            b.state.position += delta;
        } else {
            self.virtua.crossover_shift(delta);
        }
    }

    /// The second seat's root.
    fn other_position(&self) -> Vec3 {
        if let Some(b) = &self.br3 {
            b.state.position
        } else {
            self.doa2.as_ref().map_or(self.virtua.f[0].pos, |d| d.position())
        }
    }

    fn foreign_opponent(&self) -> bool {
        self.br3.is_some() || self.doa2.is_some()
    }

    pub fn cage_position(&self, p: Vec3) -> Vec3 {
        let Some(cage) = &self.doa2_cage else { return p };
        let [x, z] = cage.confine(p.x, p.z);
        Vec3::new(x, p.y, z)
    }

    fn constrain(&mut self, before: [Vec3; 2]) {
        if self.ring_out.is_some() || self.pair.is_some() {
            return;
        }
        let mut now = [self.player_position(), self.other_position()];
        let d = (now[1] - now[0]).with_y(0.0);
        let dist = d.length();
        let axis = d.normalize_or(self.screen_right);
        let player_body = if let Some(d) = self.doa2.as_ref().filter(|_| self.br3.is_some()) {
            d.body()
        } else if let Some(t4) = &self.t4 {
            t4.crossover_body()
        } else {
            self.tekken.spheres()[0].push.iter().map(|s| kumite_sim::crossover::Sweep { from: s.centre / 1000.0, to: s.centre / 1000.0, radius: s.radius / 1000.0 }).collect()
        };
        let other_body = if let Some(b) = &self.br3 {
            b.body()
        } else if let Some(d) = &self.doa2 {
            d.body()
        } else {
            self.virtua.crossover_body()
        };
        let overlap = kumite_sim::crossover::body_overlap(&player_body, &other_body, axis);
        // Native T4 push-out resolves half the penetration each frame. Keep a
        // root minimum too, while gradual limb separation avoids a visual snap.
        let distance = (0.72 - dist).max((overlap * 0.5).min(0.2)).max(0.0);
        let rising = if self.foreign_opponent() {
            self.views[1].down
        } else {
            matches!(self.virtua.f[0].state, kumite_vf4::fight::State::Down | kumite_vf4::fight::State::Landed | kumite_vf4::fight::State::Rising)
        };
        let share = if rising && !self.views[0].down {
            1.0
        } else if self.views[0].down && !rising {
            0.0
        } else {
            0.5
        };
        now[0] -= axis * distance * share;
        now[1] += axis * distance * (1.0 - share);
        for k in 0..2 {
            if self.enclosed || self.doa2_cage.is_some() {
                let corrected = if self.enclosed { self.setup.stage.crossover_wall_position(before[k], now[k], 0.35) } else { self.cage_position(now[k]) };
                if corrected.distance_squared(now[k]) > 1e-8 {
                    self.wall_contacts[k] += 1;
                }
                now[k] = corrected;
            }
            if let Some(w) = &self.walls {
                // Sweep the root through the walk grid so a fast lunge cannot tunnel.
                let from = before[k];
                let to = now[k];
                let steps = (from.distance(to) / 0.05).ceil().clamp(1.0, 512.0) as u32;
                let mut safe = from;
                for j in 1..=steps {
                    let p = from.lerp(to, j as f32 / steps as f32);
                    // A millimetre of clearance prevents root-offset rounding from
                    // putting the corrected fighter back across a cell boundary.
                    if [Vec3::ZERO, Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z].iter().any(|d| w.blocked(p * 1000.0 + *d)) {
                        self.wall_contacts[k] += 1;
                        break;
                    }
                    safe = p;
                }
                now[k].x = safe.x;
                now[k].z = safe.z;
            }
            let old = if k == 0 { self.player_position() } else { self.other_position() };
            self.shift(k, now[k] - old);
            let floor = if let Some(ground) = &self.doa2_ground {
                ground.height(now[k].x, now[k].z)
            } else {
                self.floor.as_ref().map_or(self.spawn[k].y, |f| f.under(now[k] * 1000.0, self.spawn[k].y * 1000.0) / 1000.0)
            };
            if let (true, Some(d)) = (self.doa2_seat() == Some(k), &mut self.doa2) {
                d.set_floor(floor);
            } else if k == 0 {
                self.tekken.fight.fighters[0].floor = floor * 1000.0;
                if let (Some(_), Some(t)) = (&self.doa2_ground, &mut self.t4) {
                    t.crossover_set_floor(floor);
                }
            } else if let Some(b) = &mut self.br3 {
                b.state.position.y = floor;
            } else {
                self.setup.stage.floor_y = floor;
                if !self.virtua.f[0].air {
                    self.virtua.crossover_shift(Vec3::Y * (floor - self.virtua.f[0].pos.y));
                }
            }
        }
    }

    fn stage_boundaries(&mut self, before: [Vec3; 2]) {
        if self.pair.is_some() && self.ring_out.is_none() {
            self.grapple_boundaries(before);
            return;
        }
        if !self.vf4_walls || self.enclosed || self.ring_out.is_some() {
            return;
        }
        self.refresh();
        let delta = self.views[0].position - before[0];
        let body: Vec<_> = self.views[0].hurt.iter().map(|b| kumite_sim::crossover::Sweep { from: b.to - delta, ..*b }).collect();
        let (push, broke) = self.virtua.crossover_external_walls(&self.setup, &body, self.fence_break_window > 0);
        if push.length_squared() > 1e-8 {
            self.wall_contacts[0] += 1;
            self.shift(0, push);
        }
        if broke {
            self.fence_break_window = 0;
            self.fence_rebound = true;
            if let Some(t4) = &mut self.t4 {
                t4.fight.p[0].crossover_rebound();
            } else {
                self.tekken.fight.crossover_rebound();
            }
        }
        let vf_out = if self.foreign_opponent() {
            // the visiting fighter meets the VF4 polygons and ring as a foreign body, as the Tekken seat does
            let delta = self.views[1].position - before[1];
            let body: Vec<_> = self.views[1].hurt.iter().map(|b| kumite_sim::crossover::Sweep { from: b.to - delta, ..*b }).collect();
            let (push, _) = self.virtua.crossover_external_walls(&self.setup, &body, false);
            if push.length_squared() > 1e-8 {
                self.wall_contacts[1] += 1;
                self.shift(1, push);
                self.refresh();
            }
            self.setup.stage.crossover_ringout(&self.views[1].hurt)
        } else {
            let vf_before = self.virtua.f[0].pos;
            let out = self.virtua.crossover_stage(&self.setup, self.phase == Phase::Fight);
            if self.virtua.f[0].pos.distance_squared(vf_before) > 1e-8 {
                self.wall_contacts[1] += 1;
            }
            out
        };
        self.refresh();
        // VF4's first break rebounds inside until that knockdown recovers.
        // Foreign bodies use their own falling/get-up motion with its outward
        // push stopped. The gap is already open to the other fighter.
        if self.fence_rebound {
            if !broke && !self.views[0].down && !self.views[0].air {
                self.fence_rebound = false;
            } else if let Some([x0, x1, z0, z1]) = self.setup.stage.ring {
                let mut keep = Vec3::ZERO;
                for b in &self.views[0].hurt {
                    let d = b.to.clamp(Vec3::new(x0 + 0.01, f32::NEG_INFINITY, z0 + 0.01), Vec3::new(x1 - 0.01, f32::INFINITY, z1 - 0.01)) - b.to;
                    if d.x.abs() > keep.x.abs() {
                        keep.x = d.x;
                    }
                    if d.z.abs() > keep.z.abs() {
                        keep.z = d.z;
                    }
                }
                self.shift(0, keep);
                self.refresh();
            }
        }
        let tekken_out = !self.fence_rebound && self.setup.stage.crossover_ringout(&self.views[0].hurt);
        if self.phase == Phase::Fight && (tekken_out || vf_out) {
            self.award_ringout(usize::from(!tekken_out));
        }
    }

    fn award_ringout(&mut self, loser: usize) {
        self.ring_out = Some(loser);
        self.ring_outs[loser] += 1;
        self.winner = Some(1 - loser);
        self.wins[1 - loser] += 1;
        self.phase = Phase::Ko;
        self.phase_frame = 0;
        self.ko_move_frames = 0;
        if loser == 0 || self.foreign_opponent() {
            // No VF4 animation IDs cross the boundary. Enter this fighter's
            // native knockdown and let the shared arena lower its floor.
            use kumite_sim::crossover::{Attack, Level};
            let hit = Contact {
                attacker: 1 - loser,
                blocked: false,
                counter: false,
                point: self.views[loser].position,
                attack: Attack {
                    name: "ring_out".into(),
                    level: Level::Mid,
                    damage: 0,
                    native_damage: 0,
                    impulses: None,
                    turn: None,
                    limb: 0,
                    stun: 0,
                    knockdown: true,
                    counter_knockdown: true,
                    rise: None,
                    counter_stun: 0,
                    guard_stun: 0,
                    counter_percent: 100,
                    unblockable: true,
                    volumes: vec![],
                },
            };
            if let (true, Some(d)) = (self.doa2_seat() == Some(loser), &mut self.doa2) {
                d.hit(&hit, &self.views[1 - loser]);
            } else if loser == 1 {
                if let Some(b) = &mut self.br3 {
                    b.hit(&hit, &self.views[0]);
                }
            } else if let Some(t4) = &mut self.t4 {
                t4.crossover_hit(0, &hit);
            } else {
                self.tekken.fight.crossover_hit(&hit, self.views[1].position);
            }
        }
        log::info!("crossover ring out P{}: winner P{}, score {:?}", loser + 1, 2 - loser, self.wins);
    }

    /// A foreign body off the ring floor falls to the floor outside (out_floor_y): the ring-out's loser, and after the
    /// fight's end either foreign seat whose root left the ring (VF4 judges ring-outs in the fight only, 0x11c3b0).
    fn step_ringout_drop(&mut self) {
        for k in 0..2 {
            // (a native VF4 seat falls by its own fight)
            if k == 1 && !self.foreign_opponent() {
                continue;
            }
            // (its root off the ring floor: a limb over a walled edge is not)
            let p = self.views[k].position;
            let off = self.setup.stage.ring.is_some_and(|[x0, x1, z0, z1]| p.x < x0 || p.x > x1 || p.z < z0 || p.z > z1);
            if self.ring_out == Some(k) && !off {
                // VF4's ring-out carries the loser over the edge before it falls (0x11c3b0: launched out by its ring-out
                // speed, 0.03 a frame): a body still over the ring floor never drops through it
                let out = if p.x.abs() > p.z.abs() { Vec3::new(p.x.signum(), 0.0, 0.0) } else { Vec3::new(0.0, 0.0, p.z.signum()) };
                self.shift(k, out * 0.03);
                continue;
            }
            if self.phase == Phase::Fight || !off {
                continue;
            }
            self.out_speed[k] += self.setup.common.gravity;
            self.out_drop[k] = (self.out_drop[k] - self.out_speed[k]).max(self.setup.stage.out_floor_y - self.spawn[k].y);
            let floor = self.spawn[k].y + self.out_drop[k];
            if let (true, Some(d)) = (self.doa2_seat() == Some(k), &mut self.doa2) {
                d.set_floor(floor);
            } else if k == 1 {
                if let Some(b) = &mut self.br3 {
                    b.state.position.y = floor;
                }
            } else if let Some(t4) = &mut self.t4 {
                t4.crossover_set_floor(floor);
            } else {
                self.tekken.fight.fighters[0].floor = floor * 1000.0;
            }
        }
    }

    fn player_position(&self) -> Vec3 {
        if let Some(d) = self.doa2.as_ref().filter(|_| self.br3.is_some()) {
            return d.position();
        }
        self.t4.as_ref().map_or_else(|| self.tekken.fight.fighters[0].root() / 1000.0, |t4| t4.crossover_position())
    }

    pub const REPLAY_CAPACITY: usize = 300;

    fn record(&mut self) {
        if self.replay.len() == Self::REPLAY_CAPACITY {
            self.replay.pop_front();
        }
        self.replay.push_back(ReplayFrame {
            hits: self.hits.clone(),
            tekken: [self.tekken.snapshot(0), self.tekken.snapshot(1)],
            virtua: self.virtua.f[0].clone(),
            positions: self.views.each_ref().map(|v| v.position),
            axis: self.screen_right,
            fences: self.virtua.crossover_fences(),
            t4: self.t4.as_ref().map(|t| t.crossover_snapshot()),
            br3: self.br3.as_ref().map(|b| b.state),
            doa2: self.doa2.as_ref().map(|d| doa2_shown(&d.f)),
            pose_override: self.pose_override.clone(),
            camera: self.action_camera,
        });
    }

    fn start_result(&mut self) {
        self.begin_result();
    }

    fn replay_index(&self) -> usize {
        self.replay_start + self.phase_frame as usize / 2
    }

    /// Number of recorded fight ticks back from the last live frame.
    /// The transition tick still displays the end of the knockout.
    pub fn replay_age(&self) -> Option<usize> {
        if self.phase != Phase::Replay || self.phase_frame == 0 {
            return None;
        }
        self.replay.len().checked_sub(1 + self.replay_index())
    }

    /// Presentation alone can replay contacts. Live damage, hit counts and
    /// audio use the simulation events exactly once.
    pub fn displayed_hits(&self) -> &[Contact] {
        if self.phase == Phase::Replay && self.phase_frame > 0 {
            return self.replay.get(self.replay_index()).map_or(&[], |f| f.hits.as_slice());
        }
        &self.hits
    }

    /// The same result call policy used by Tekken 3's round machine.
    pub fn announcement(&self) -> crate::bout::Announcement {
        use crate::bout::Announcement as A;
        match self.winner {
            _ if self.clock == 0 => A::TimeUp,
            None => A::DoubleKo,
            Some(w) if self.views[w].health == 10000 => A::Perfect,
            Some(w) if self.views[w].health < 500 => A::Great,
            Some(_) => A::Ko,
        }
    }

    /// Only the BR3 change animation advances during its cut-in.
    pub fn changing_form(&self) -> bool {
        self.phase == Phase::Fight && self.br3.as_ref().is_some_and(br3::Fighter::changing)
    }

    pub fn step(&mut self, pads: (Pad, Buttons)) {
        self.frame += 1;
        self.phase_frame += 1;
        self.hits.clear();
        if self.phase == Phase::Intro {
            self.step_intro();
            return;
        }
        if self.phase == Phase::Ready {
            self.step_preparation();
            return;
        }
        if self.phase == Phase::Over {
            return;
        }
        if self.phase == Phase::Replay {
            let index = self.replay_index();
            if index + 1 >= self.replay.len() {
                self.start_result();
                return;
            }
            let a = &self.replay[index];
            let b = &self.replay[index + 1];
            let half = self.phase_frame % 2 == 1;
            self.tekken.display = Some(if half { std::array::from_fn(|i| crate::Snapshot { root: (a.tekken[i].root + b.tekken[i].root) * 0.5, ..a.tekken[i] }) } else { a.tekken });
            self.virtua.f[0] = a.virtua.clone();
            self.pose_override = a.pose_override.clone();
            self.action_camera = a.camera;
            self.virtua.crossover_restore_fences(a.fences);
            if let (Some(t), Some(f)) = (&mut self.t4, &a.t4) {
                t.crossover_restore(f);
            }
            if let (Some(d), Some(shown)) = (&mut self.doa2, a.doa2) {
                doa2_show(&mut d.f, shown);
            }
            if half {
                self.virtua.f[0].pos = (a.virtua.pos + b.virtua.pos) * 0.5;
            }
            for i in 0..2 {
                self.views[i].position = if half { (a.positions[i] + b.positions[i]) * 0.5 } else { a.positions[i] };
            }
            if let (Some(f), Some(state)) = (&mut self.br3, a.br3) {
                f.state = state;
                f.state.position = self.views[1].position;
            }
            self.screen_right = a.axis;
            return;
        }
        if self.phase == Phase::Result {
            self.step_result();
            return;
        }
        if let Some(b) = self.br3.as_mut().filter(|b| self.phase == Phase::Fight && b.changing()) {
            b.step(Buttons::default(), &self.views[0], self.screen_right, self.phase);
            self.views[1] = b.view();
            self.record();
            return;
        }
        let active = self.phase == Phase::Fight;
        let pads = if active { pads } else { (Pad::default(), Buttons::default()) };
        let before = self.views.each_ref().map(|v| v.position);
        self.tekken.fight.screen_right = self.screen_right;
        let doa = self.doa2_seat();
        let was_paired = self.pair.is_some();
        if was_paired {
            self.step_grapple(pads);
        } else {
            if doa == Some(0) {
                self.step_doa2(pads);
            } else if let Some(t4) = &mut self.t4 {
                t4.crossover_step(pads.0, &self.views[1], self.screen_right);
            } else {
                self.tekken.crossover_step(pads.0, &self.views[1]);
            }
            if let Some(b) = &mut self.br3 {
                b.step(pads.1, &self.views[0], self.screen_right, self.phase);
            } else if doa == Some(1) {
                self.step_doa2(pads);
            } else {
                self.virtua.crossover_step(&self.setup, pads.1, &self.views[0], self.screen_right);
            }
        }
        // A VF4 stage may resample the poses several times while resolving
        // walls. Keep the last completed frame for the relative sweep.
        let previous = if active && !was_paired { std::mem::take(&mut self.views[0].hurt) } else { Vec::new() };
        self.constrain(before);
        self.stage_boundaries(before);
        self.step_ringout_drop();
        let axis = (self.other_position() - self.player_position()).with_y(0.0).normalize_or(self.screen_right);
        // Crossing fighters exchange screen sides; the normal camera must
        // not orbit 180 degrees just to keep the same seat on the left.
        let axis = if axis.dot(self.screen_right) < 0.0 { -axis } else { axis };
        self.screen_right = self.screen_right.lerp(axis, 0.06).normalize_or(axis);
        self.refresh();
        for i in 0..2 {
            self.air_frames[i] += u64::from(self.views[i].air);
            self.down_frames[i] += u64::from(self.views[i].down);
        }
        if active && self.phase == Phase::Fight {
            self.fence_break_window = self.fence_break_window.saturating_sub(1);
            for (seen, view) in self.attacks_seen.iter_mut().zip(&self.views) {
                if let Some(a) = &view.attack {
                    seen.insert(a.name.clone());
                }
            }
            if !was_paired {
                self.views[0].sweep_from(&previous);
                self.hits = contacts([&self.views[0], &self.views[1]]);
                // A trade marks both attacks connected before either reaction replaces a move.
                for h in &self.hits {
                    if let (true, Some(d)) = (doa == Some(h.attacker), &mut self.doa2) {
                        d.connected();
                    } else if h.attacker == 0 {
                        if let Some(t4) = &mut self.t4 {
                            t4.fight.p[0].crossover_connected(h.blocked, h.counter);
                        } else {
                            self.tekken.fight.crossover_connected(h.blocked, h.counter);
                        }
                    } else if let Some(b) = &mut self.br3 {
                        b.connected(h.attack.native_damage, h.blocked);
                    } else {
                        self.virtua.crossover_connected(&self.setup, h.blocked, h.counter);
                    }
                }
                for h in &self.hits {
                    let at = self.views[h.attacker].position;
                    if h.attacker == 0 {
                        if let Some(t4) = &mut self.t4 {
                            t4.crossover_hit(1, h);
                        }
                        if let Some(b) = &mut self.br3 {
                            b.hit(h, &self.views[0]);
                        } else if let Some(d) = &mut self.doa2 {
                            d.hit(h, &self.views[0]);
                        } else {
                            self.virtua.crossover_hit(&self.setup, h, at);
                        }
                    } else {
                        if !h.blocked {
                            let breaks = self.setup.info(0, &h.attack.name).and_then(|m| m.attack).is_some_and(|a| a.flags & 0x2000_0000 != 0);
                            self.fence_break_window = if h.attack.knockdown && breaks { 20 } else { 0 };
                        }
                        if let Some(d) = self.doa2.as_mut().filter(|_| doa == Some(0)) {
                            d.hit(h, &self.views[1]);
                        } else if let Some(t4) = &mut self.t4 {
                            t4.crossover_hit(0, h);
                        } else {
                            // A BR3 counter can replace a high attack with a low reaction
                            // immediately. Show the actual contact pose as the spark starts,
                            // then use the same short blend as a released throw.
                            if self.br3.is_some() && self.pose_fade.is_none() {
                                self.pose_fade = Some(grapple::Fade { seat: 0, frame: 0, pose: self.own_world_pose(0) });
                            }
                            self.tekken.fight.crossover_hit(h, at);
                        }
                    }
                    if h.blocked {
                        self.blocked_count[h.attacker] += 1;
                    } else {
                        self.hit_count[h.attacker] += 1;
                    }
                    log::info!("crossover frame {} P{} {} {}", self.frame, h.attacker + 1, h.attack.name, if h.blocked { "blocked" } else { "hit" });
                }
                if let Some(t4) = &mut self.t4 {
                    t4.crossover_impacts(&self.hits);
                }
                if !self.hits.is_empty() {
                    self.constrain(before);
                    self.refresh();
                }
                self.try_grab();
            }
            self.clock = self.clock.saturating_sub(1);
            if self.clock == 0 || self.views.iter().any(|v| v.health <= 0) {
                self.winner = match self.views[0].health.cmp(&self.views[1].health) {
                    std::cmp::Ordering::Greater => Some(0),
                    std::cmp::Ordering::Less => Some(1),
                    _ => None,
                };
                if let Some(w) = self.winner {
                    self.wins[w] += 1;
                }
                self.ko_move_frames = self.winner.map_or(0, |w| {
                    if doa == Some(w) {
                        0
                    } else if w == 0 {
                        self.tekken.fight.fighters[0].frame
                    } else if let Some(b) = &self.br3 {
                        b.frame()
                    } else {
                        self.virtua.f[0].mot.f as u32
                    }
                });
                self.phase = Phase::Ko;
                self.phase_frame = 0;
                log::info!("crossover round ends: winner {:?}, score {:?}, health {:?}", self.winner, self.wins, self.views.each_ref().map(|v| v.health));
            }
        }
        if let Some(t4) = &mut self.t4 {
            t4.crossover_visual_step();
        }
        self.grapple_pose();
        self.step_grapple_camera();
        self.record();
        // Tekken 3: 90 live KO frames, a half-speed replay, then the winner pose.
        if self.phase == Phase::Ko && self.phase_frame >= 90 {
            if self.clock == 0 || self.replay.len() < 2 {
                self.start_result();
            } else {
                self.after_replay = Some(self.virtua.f[0].clone());
                self.br3_after_replay = self.br3.as_ref().map(|b| b.state);
                self.doa2_after_replay = self.doa2.as_ref().map(|d| doa2_shown(&d.f));
                self.after_fences = Some(self.virtua.crossover_fences());
                self.t4_after_replay = self.t4.as_ref().map(|t| t.crossover_snapshot());
                let frames = (self.ko_move_frames + 30 + 90).max(150) as usize;
                self.replay_start = self.replay.len().saturating_sub(frames);
                self.phase = Phase::Replay;
                self.phase_frame = 0;
            }
        }
    }
}
