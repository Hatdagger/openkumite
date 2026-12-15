//! Crossover singles. One clock and contact pass for Tekken, VF4, DOA2 and BR3.
//! VF4 stages retain their native walls and ring regardless of who occupies the second seat.
use crate::dead_or_alive::doa2;
use crate::tekken;
use crate::tekken::Game;
use crate::virtua_fighter::vf4;
use crate::virtua_fighter::vf4::fight::{Buttons, Fight, Setup};
use anyhow::Result;
use glam::Vec3;
use kumite_assets::Assets;
use kumite_sim::{
    crossover::{contacts, Contact, View},
    input::Pad,
    Floor, Walls,
};
use std::{path::Path, sync::Arc};

pub mod br3;
mod camera;
pub use camera::ActionCamera;
mod grapple;
mod intro;
mod participants;
pub mod registry;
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

mod arena;
mod replay;
pub use kumite_catalog::Game as Title;
pub use participants::{action_pad, actions, Fighter, Virtua};
use replay::{Presentation, ReplayFrame};

pub struct Match {
    pub fighters: [Fighter; 2],
    // A VF arena needs its own fence state when neither player is from VF4.
    arena_vf: Option<Box<Virtua>>,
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
    // Presentation-only bone indices, separately cached for both forms.
    water: [[retarget::Water; 2]; 2],
    pub pose_override: [Option<Vec<glam::Mat4>>; 2],
    pose_fade: Option<grapple::Fade>,
    pub hit_count: [u32; 2],
    pub blocked_count: [u32; 2],
    /// Actual active strikes, including whiffs; not the AI's requested inputs.
    pub attacks_seen: [std::collections::BTreeSet<String>; 2],
    pub wall_contacts: [u32; 2],
    pub floor: Option<Arc<Floor>>,
    pub walls: Option<Arc<Walls>>,
    pub doa2_cage: Option<doa2::ground::Cage>,
    pub doa2_ground: Option<Arc<doa2::ground::Ground>>,
    pub vf4_walls: bool,
    enclosed: bool,
    /// Loser of a ring-out, independent of remaining health.
    pub ring_out: Option<usize>,
    pub ring_outs: [u32; 2],
    fence_break_window: [u32; 2],
    fence_rebound: [bool; 2],
    after_fences: Option<[bool; 24]>,
    /// Per seat: how far below the ring floor its body has dropped off the ring, and its fall speed.
    out_drop: [f32; 2],
    out_speed: [f32; 2],
    pub spawn: [Vec3; 2],
    pub screen_right: Vec3,
    replay: std::collections::VecDeque<ReplayFrame>,
    replay_start: usize,
    ko_move_frames: u32,
    after_replay: Option<[Presentation; 2]>,
    result_frames: u32,
    result_pair: Option<(retarget::Rig, retarget::Rig)>,
    result_contact: Option<result_contact::ContactPose>,
    timeout_loser_frames: u32,
    loser_data: Option<Arc<kumite_sim::camera::CameraData>>,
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
        let fighters = [Fighter::tekken(Title::Ttt, ttt, model)?, Fighter::Virtua(Box::new(Virtua::load(vf4, fighter, vf4_walls.then_some(stage))?))];
        Ok(Self::new(fighters, None, vf4_walls))
    }

    pub fn new(fighters: [Fighter; 2], arena_vf: Option<Box<Virtua>>, vf4_walls: bool) -> Self {
        let vf = arena_vf.as_deref().or_else(|| fighters.iter().find_map(|f| if let Fighter::Virtua(v) = f { Some(&**v) } else { None }));
        let vf4_walls = vf4_walls && vf.is_some();
        let floor = if vf4_walls { vf.map_or(0., |v| v.setup.stage.floor_y) } else { 0. };
        let enclosed = vf4_walls && vf.is_some_and(|v| v.enclosed);
        let mut m = Self {
            fighters,
            arena_vf,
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
            water: Default::default(),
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
            fence_break_window: [0; 2],
            fence_rebound: [false; 2],
            after_fences: None,
            out_drop: [0.0; 2],
            out_speed: [0.0; 2],
            screen_right: Vec3::X,
            replay: Default::default(),
            replay_start: 0,
            ko_move_frames: 0,
            after_replay: None,

            result_frames: 180,
            result_pair: None,
            result_contact: None,
            timeout_loser_frames: 0,
            loser_camera: None,
            loser_data: None,
            result_camera: None,
            action_camera: None,
            air_frames: [0; 2],
            down_frames: [0; 2],
            spawn: [Vec3::new(-0.8, floor, 0.0), Vec3::new(0.8, floor, 0.0)],
        };
        m.reset_round();
        m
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

        self.pair = None;
        self.pose_override = [None, None];
        self.pose_fade = None;

        self.phase = Phase::Ready;
        self.phase_frame = 0;
        self.clock = self.round_frames;
        self.winner = None;
        self.ring_out = None;
        self.pair = None;
        self.pose_override = [None, None];
        self.pose_fade = None;
        self.fence_break_window = [0; 2];
        self.fence_rebound = [false; 2];
        self.after_fences = None;
        self.out_drop = [0.0; 2];
        self.out_speed = [0.0; 2];
        self.screen_right = (self.spawn[1] - self.spawn[0]).with_y(0.).normalize_or(Vec3::X);
        if let Some(v) = &mut self.arena_vf {
            v.fight = Fight::new(&v.setup);
        }
        for (i, f) in self.fighters.iter_mut().enumerate() {
            f.reset(self.spawn[i], self.spawn[1 - i], self.wins == [0, 0]);
        }
        self.refresh();
    }

    pub fn rematch(&mut self) {
        self.wins = [0; 2];
        self.reset_round();
    }

    /// The same result call policy used by Tekken 3's round machine.
    pub fn announcement(&self) -> tekken::bout::Announcement {
        use crate::tekken::bout::Announcement as A;
        match self.winner {
            _ if self.clock == 0 => A::TimeUp,
            None => A::DoubleKo,
            Some(w) if self.views[w].health == 10000 => A::Perfect,
            Some(w) if self.views[w].health < 500 => A::Great,
            Some(_) => A::Ko,
        }
    }

    pub fn step(&mut self, pads: (Pad, Buttons)) {
        self.step_pads([pads.0, action_pad(pads.1)]);
    }
    fn impact_sounds(&mut self) {
        for (i, f) in self.fighters.iter_mut().enumerate() {
            if let Fighter::Tekken4(t) = f {
                t.crossover_impacts_for(i, &self.hits);
            }
        }
    }
    pub fn step_pads(&mut self, pads: [Pad; 2]) {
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
                self.begin_result();
                return;
            }
            self.display_frame(index);
            return;
        }
        if self.phase == Phase::Result {
            self.step_result();
            return;
        }
        let active = self.phase == Phase::Fight;
        let pads = if active { pads } else { [Pad::default(); 2] };
        let before = self.views.each_ref().map(|v| v.position);
        let was_paired = self.pair.is_some();
        if was_paired {
            self.step_grapple(pads);
        } else {
            for (i, f) in self.fighters.iter_mut().enumerate() {
                f.advance(pads[i], &self.views[1 - i], self.screen_right, self.phase);
            }
        }
        // A VF4 stage may resample the poses several times while resolving
        // walls. Keep the last completed frame for the relative sweep.
        let previous = self.fighters.each_ref().map(Fighter::tekken_buttons);
        let previous: [Vec<_>; 2] = std::array::from_fn(|i| if active && !was_paired && previous[i] { std::mem::take(&mut self.views[i].hurt) } else { Vec::new() });
        self.constrain(before);
        self.stage_boundaries(before);
        self.step_ringout_drop();
        let axis = (self.fighters[1].position() - self.fighters[0].position()).with_y(0.0).normalize_or(self.screen_right);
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
            self.fence_break_window = self.fence_break_window.map(|v| v.saturating_sub(1));
            for (seen, view) in self.attacks_seen.iter_mut().zip(&self.views) {
                if let Some(a) = &view.attack {
                    seen.insert(a.name.clone());
                }
            }
            if !was_paired {
                for (view, old) in self.views.iter_mut().zip(previous) {
                    view.sweep_from(&old);
                }
                self.hits = contacts([&self.views[0], &self.views[1]]);
                if let Some(i) = self.seat(Title::Ttt)
                    && self.seat(Title::Br3).is_some()
                    && self.pose_fade.is_none()
                    && self.hits.iter().any(|h| h.attacker != i)
                {
                    self.pose_fade = Some(grapple::Fade { seat: i, frame: 0, pose: self.own_world_pose(i) });
                }
                self.resolve();
                for h in &self.hits {
                    if !h.blocked
                        && let Fighter::Virtua(v) = &self.fighters[h.attacker]
                    {
                        let breaks = v.setup.info(0, &h.attack.name).and_then(|m| m.attack).is_some_and(|a| a.flags & 0x2000_0000 != 0);
                        self.fence_break_window[1 - h.attacker] = if h.attack.knockdown && breaks { 20 } else { 0 };
                    }
                    if h.blocked {
                        self.blocked_count[h.attacker] += 1;
                    } else {
                        self.hit_count[h.attacker] += 1;
                    }
                    log::info!("crossover frame {} P{} {} {}", self.frame, h.attacker + 1, h.attack.name, if h.blocked { "blocked" } else { "hit" });
                }
                self.impact_sounds();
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
                self.ko_move_frames = self.winner.map_or(0, |w| match &self.fighters[w] {
                    Fighter::Tekken(_, g) => g.fight.fighters[0].frame,
                    Fighter::Virtua(v) => v.fight.f[0].mot.f as u32,
                    Fighter::BloodyRoar(b) => b.frame(),
                    _ => 0,
                });
                self.phase = Phase::Ko;
                self.phase_frame = 0;
                log::info!("crossover round ends: winner {:?}, score {:?}, health {:?}", self.winner, self.wins, self.views.each_ref().map(|v| v.health));
            }
        }
        for f in &mut self.fighters {
            if let Fighter::Tekken4(t) = f {
                t.crossover_visual_step();
            }
        }
        self.grapple_pose();
        self.step_grapple_camera();
        self.record();
        // Tekken 3: 90 live KO frames, a half-speed replay, then the winner pose.
        if self.phase == Phase::Ko && self.phase_frame >= 90 {
            if self.clock == 0 || self.replay.len() < 2 {
                self.begin_result();
            } else {
                self.after_replay = Some(self.fighters.each_ref().map(Presentation::capture));
                self.after_fences = self.fences();
                let frames = (self.ko_move_frames + 30 + 90).max(150) as usize;
                self.replay_start = self.replay.len().saturating_sub(frames);
                self.phase = Phase::Replay;
                self.phase_frame = 0;
            }
        }
    }
}
