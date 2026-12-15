//! Free Training's five opponent input recordings (frtrKeyRecord / frtrCpuPlay).
//! Native input runs and placement data, never an emulator save state.
use super::{
    camera::Camera,
    fight::{Buttons, Fight, Setup, State},
};
use crate::virtua_fighter::vf4;
use glam::Vec3;
use serde::{Deserialize, Serialize};

pub const SLOTS: usize = 5;
// The original decrements 1200 through zero, stopping on the negative tick.
const MAX_FRAMES: u16 = 1201;
const MAX_RUNS: usize = 127;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    places: [[f32; 3]; 2],
    yaws: [f32; 2],
    styles: [usize; 2],
    mirrors: [bool; 2],
    view: Option<[[f32; 3]; 2]>,
}

impl Placement {
    fn capture(s: &Setup, f: &Fight, camera: &Option<Camera>) -> Self {
        Self {
            places: f.f.each_ref().map(|f| [f.pos.x, s.stage.floor_y, f.pos.z]),
            yaws: f.f.each_ref().map(|f| f.yaw),
            styles: f.f.each_ref().map(|f| f.style),
            mirrors: f.f.each_ref().map(|f| f.stance),
            view: camera.as_ref().map(|c| [c.eye.to_array(), c.target.to_array()]),
        }
    }

    fn valid(&self) -> bool {
        self.places.iter().flatten().chain(self.yaws.iter()).chain(self.view.iter().flatten().flatten()).all(|x| x.is_finite() && x.abs() < 1000.0) && self.styles.iter().all(|&s| s < 5)
    }

    fn restore(&self, s: &Setup, f: &mut Fight, camera: &mut Option<Camera>, ring: usize) {
        let limit = match ring {
            0 => 5.0,
            1 | 3 => 6.0,
            _ => 100.0,
        };
        let places = self.places.map(|p| Vec3::new(p[0].clamp(-limit, limit), s.stage.floor_y, p[2].clamp(-limit, limit)));
        f.reset_training_positions(s, places, self.yaws);
        for i in 0..2 {
            let mirror = f.f[i].stance != self.mirrors[i];
            f.set_training_style(s, i, self.styles[i], mirror);
        }
        let mut c = Camera::new(places[0], places[1], [1.0; 2], s.stage.floor_y);
        if let Some([eye, target]) = self.view {
            c.reset_view(eye.into(), target.into());
        }
        *camera = Some(c);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub character: usize,
    placement: Placement,
    /// Screen-right is normalized to toward, screen-left to away.
    pub runs: Vec<(u16, u16)>,
}

impl Clip {
    pub fn frames(&self) -> u32 {
        self.runs.iter().map(|r| u32::from(r.1)).sum()
    }
    pub fn valid(&self) -> bool {
        self.character < 16
            && self.placement.valid()
            && !self.runs.is_empty()
            && self.runs.len() <= MAX_RUNS
            && self.runs.iter().all(|&(p, n)| p & !0xf7 == 0 && n > 0)
            && self.frames() <= u32::from(MAX_FRAMES)
            && self.runs.iter().any(|&(p, _)| p != 0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Idle,
    Recording,
    Playing,
}

#[derive(Clone, Debug)]
pub struct Recorder {
    pub slots: [Option<Clip>; SLOTS],
    pub selected: usize,
    pub mode: Mode,
    pub weights: [u8; SLOTS],
    pub continuous: bool,
    pub elapsed: u16,
    lead: u8,
    run: usize,
    run_frame: u16,
    interrupted: bool,
    seed: u32,
}

impl Default for Recorder {
    fn default() -> Self {
        Self { slots: Default::default(), selected: 0, mode: Mode::Idle, weights: [0; SLOTS], continuous: false, elapsed: 0, lead: 0, run: 0, run_frame: 0, interrupted: false, seed: 1 }
    }
}

impl Recorder {
    pub fn available(&self, i: usize, character: usize) -> bool {
        self.slots.get(i).and_then(Option::as_ref).is_some_and(|c| c.character == character && c.valid())
    }
    pub fn start_record(&mut self, s: &Setup, f: &mut Fight, camera: &mut Option<Camera>, ring: usize) {
        self.stop();
        if self.selected >= SLOTS {
            return;
        }
        let placement = Placement::capture(s, f, camera);
        placement.restore(s, f, camera, ring);
        self.slots[self.selected] = Some(Clip { character: s.fighters[1].char_id, placement, runs: Vec::new() });
        self.mode = Mode::Recording;
        self.elapsed = 0;
        self.lead = 2;
    }
    pub fn start_play(&mut self, s: &Setup, f: &mut Fight, camera: &mut Option<Camera>, ring: usize, continuous: bool) -> bool {
        self.stop();
        self.continuous = continuous;
        if continuous {
            self.normalize_weights(s.fighters[1].char_id);
        }
        if continuous && !self.choose(s.fighters[1].char_id) {
            return false;
        }
        if !self.available(self.selected, s.fighters[1].char_id) {
            return false;
        }
        let Some(clip) = &self.slots[self.selected] else { return false };
        clip.placement.restore(s, f, camera, ring);
        self.rewind();
        true
    }
    fn rewind(&mut self) {
        self.mode = Mode::Playing;
        self.elapsed = 0;
        self.run = 0;
        self.run_frame = 0;
        self.interrupted = false;
    }
    pub fn stop(&mut self) {
        self.mode = Mode::Idle;
        self.continuous = false;
    }

    pub fn initialize_weights(&mut self, character: usize) {
        for i in 0..SLOTS {
            if !self.available(i, character) {
                self.weights[i] = 0;
            }
        }
        if self.weights.iter().all(|&w| w == 0) {
            if let Some(i) = (0..SLOTS).find(|&i| self.available(i, character)) {
                self.weights[i] = 100;
            }
        }
    }

    /// frtrSelectComboRatio changes by one; the editable sum cannot exceed
    /// 100. Begin playback assigns any remainder to the smallest nonzero slot.
    pub fn adjust_weight(&mut self, i: usize, delta: i32) {
        if i >= SLOTS {
            return;
        }
        let delta = delta.signum();
        if delta > 0 && self.weights.iter().map(|&w| u16::from(w)).sum::<u16>() >= 100 {
            return;
        }
        self.weights[i] = (i32::from(self.weights[i]) + delta).clamp(0, 100) as u8;
    }

    fn normalize_weights(&mut self, character: usize) {
        self.initialize_weights(character);
        let total: u16 = self.weights.iter().map(|&w| u16::from(w)).sum();
        if let Some(i) = (0..SLOTS).filter(|&i| self.weights[i] > 0).min_by_key(|&i| self.weights[i]) {
            self.weights[i] += 100u16.saturating_sub(total) as u8;
        }
    }
    fn choose(&mut self, character: usize) -> bool {
        let total: u32 = (0..SLOTS).filter(|&i| self.available(i, character)).map(|i| u32::from(self.weights[i])).sum();
        if total == 0 {
            self.stop();
            return false;
        }
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let mut pick = (self.seed >> 16) % total;
        for i in 0..SLOTS {
            if !self.available(i, character) {
                continue;
            }
            let weight = u32::from(self.weights[i]);
            if pick < weight {
                self.selected = i;
                return true;
            }
            pick -= weight;
        }
        false
    }
    fn record(&mut self, pad: u16) {
        if self.lead > 0 {
            self.lead -= 1;
            return;
        }
        let Some(clip) = self.slots.get_mut(self.selected).and_then(Option::as_mut) else {
            self.stop();
            return;
        };
        if let Some(run) = clip.runs.last_mut().filter(|r| r.0 == pad) {
            run.1 += 1;
        } else if clip.runs.len() < MAX_RUNS {
            clip.runs.push((pad, 1));
        } else {
            self.stop();
            return;
        }
        self.elapsed += 1;
        if self.elapsed >= MAX_FRAMES {
            self.stop();
        }
    }
    fn playback(&mut self, character: usize) -> u16 {
        if self.slots.get(self.selected).and_then(Option::as_ref).is_none_or(|c| self.run >= c.runs.len()) {
            if !self.continuous || !self.choose(character) {
                self.stop();
                return 0;
            }
            self.rewind();
        }
        let Some(&(pad, frames)) = self.slots.get(self.selected).and_then(Option::as_ref).and_then(|c| c.runs.get(self.run)) else {
            self.stop();
            return 0;
        };
        self.run_frame += 1;
        self.elapsed += 1;
        if self.run_frame >= frames {
            self.run += 1;
            self.run_frame = 0;
        }
        pad
    }
    /// Called once per simulation tick. Recording transfers P1 controls to
    /// the opponent; playback leaves P1 human-controlled and overrides P2 AI.
    pub fn pads(&mut self, s: &Setup, f: &Fight, human: Buttons) -> Option<[Buttons; 2]> {
        match self.mode {
            Mode::Idle => None,
            Mode::Recording => {
                let normalized = relative(vf4::training_input::pad(human), f.toward_right(1));
                self.record(normalized);
                Some([Buttons::default(), human])
            }
            Mode::Playing => {
                self.interrupted |= matches!(f.f[1].state, State::Hitstun | State::Falling | State::Thrown);
                if self.interrupted && matches!(f.f[1].state, State::Down | State::Stand | State::Crouch) {
                    if !self.continuous || !self.choose(s.fighters[1].char_id) {
                        self.stop();
                        return Some([human, Buttons::default()]);
                    }
                    self.rewind();
                }
                let pad = relative(self.playback(s.fighters[1].char_id), f.toward_right(1));
                Some([human, buttons(pad)])
            }
        }
    }
}

fn relative(p: u16, right: bool) -> u16 {
    if right {
        p
    } else {
        (p & !0x30) | ((p & 0x10) << 1) | ((p & 0x20) >> 1)
    }
}
fn buttons(p: u16) -> Buttons {
    Buttons { g: p & 1 != 0, p: p & 2 != 0, k: p & 4 != 0, right: p & 16 != 0, left: p & 32 != 0, down: p & 64 != 0, up: p & 128 != 0 }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn clip(runs: Vec<(u16, u16)>) -> Clip {
        Clip { character: 1, placement: Placement { places: [[-1.0, 4.0, 0.0], [1.0, 4.0, 0.0]], yaws: [-1.57, 1.57], styles: [0; 2], mirrors: [false; 2], view: None }, runs }
    }
    #[test]
    fn recording_has_bounded_duration_runs_and_neutral_intervals() {
        let mut r = Recorder::default();
        r.slots[0] = Some(clip(Vec::new()));
        r.mode = Mode::Recording;
        r.lead = 2;
        r.record(2);
        r.record(2);
        assert_eq!(r.elapsed, 0);
        for (pad, n) in [(0, 10), (2, 3), (0, 12), (0x20, 6)] {
            for _ in 0..n {
                r.record(pad);
            }
        }
        assert_eq!(r.slots[0].as_ref().unwrap().runs, [(0, 10), (2, 3), (0, 12), (32, 6)]);
        for _ in 31..MAX_FRAMES {
            r.record(0);
        }
        assert_eq!(r.mode, Mode::Idle);
        assert_eq!(r.slots[0].as_ref().unwrap().frames(), 1201);
        assert!(r.slots[0].as_ref().unwrap().valid());
        r.slots[0] = Some(clip(Vec::new()));
        r.mode = Mode::Recording;
        r.elapsed = 0;
        for n in 0..128 {
            r.record(if n % 2 == 0 { 2 } else { 0 });
        }
        assert_eq!(r.mode, Mode::Idle);
        assert_eq!(r.slots[0].as_ref().unwrap().runs.len(), 127);
    }
    #[test]
    fn playback_matches_original_saved_input_runs_and_changes_facing() {
        // PCSX2 SLUS-20616, Sarah in Free Training: record-pairs.json at
        // 0x8f9158, seven input edges. Strip the original direction marker
        // 0x100 and merge adjacent neutral runs; preserve every recorded tick.
        let original = [(0, 6), (0, 55), (2, 4), (0, 37), (2, 5), (0, 37), (272, 15), (0, 24)];
        let mut r = Recorder::default();
        r.slots[0] = Some(clip(original.iter().map(|&(p, n)| (p & 0xf7, n)).collect()));
        r.rewind();
        for (pad, n) in original {
            for _ in 0..n {
                let actual = r.playback(1);
                assert_eq!(actual, pad & 0xf7);
                assert_eq!(relative(relative(actual, false), false), actual);
            }
        }
        assert_eq!(r.playback(1), 0);
        assert_eq!(r.mode, Mode::Idle);
        assert_eq!(relative(0x12, false), 0x22, "forward punch swaps horizontal direction only");
    }
    #[test]
    fn slot_probabilities_follow_original_one_percent_adjustment_and_remainder() {
        let mut r = Recorder::default();
        r.slots[0] = Some(clip(vec![(2, 3)]));
        r.slots[2] = Some(clip(vec![(4, 3)]));
        r.initialize_weights(1);
        assert_eq!(r.weights, [100, 0, 0, 0, 0]);
        r.adjust_weight(2, 1);
        assert_eq!(r.weights[2], 0, "cannot exceed 100%");
        for _ in 0..40 {
            r.adjust_weight(0, -1);
        }
        for _ in 0..20 {
            r.adjust_weight(2, 1);
        }
        r.normalize_weights(1);
        assert_eq!(r.weights, [60, 0, 40, 0, 0]);
        let mut seen = [false; 5];
        for _ in 0..100 {
            assert!(r.choose(1));
            seen[r.selected] = true;
        }
        assert_eq!(seen, [true, false, true, false, false]);
        assert!(!r.choose(2), "cannot play another character's recording");
    }
    #[test]
    fn saved_recordings_reject_invalid_data_and_do_not_alias_active_slots() {
        let mut r = Recorder::default();
        r.slots[0] = Some(clip(vec![(2, 3)]));
        let mut files = vf4::training_files::Files::default();
        files.load(vec![vf4::training_files::ActionFile { comment: "Sarah".into(), clip: r.slots[0].as_ref().unwrap().clone() }]);
        r.slots[0].as_mut().unwrap().runs[0].0 = 4;
        files.begin_load(1);
        let Some(vf4::training_files::Event::Loaded(loaded_clip, _)) = files.input(vf4::training::Input::Confirm) else { panic!("load recording") };
        r.slots[1] = Some(loaded_clip);
        assert_eq!(r.slots[1].as_ref().unwrap().runs, [(2, 3)]);
        let bytes = serde_json::to_vec(&files.saved).unwrap();
        files.load(serde_json::from_slice(&bytes).unwrap());
        assert_eq!(files.saved.len(), 1);
        let mut bad = clip(vec![(2, 1202)]);
        assert!(!bad.valid());
        bad.runs = vec![(0, 10)];
        assert!(!bad.valid());
        bad.runs = vec![(2, 10)];
        bad.placement.yaws[0] = f32::NAN;
        files.load(vec![vf4::training_files::ActionFile { comment: "bad".into(), clip: bad }]);
        assert!(files.saved.is_empty());
    }
}
