//! BR3's fighter scripts choose a motion and issue timed sound and form commands.
//! Keep their timing in 60 Hz ticks. The converted motion labels alone are
//! ambiguous here: e.g. 240 is a fighter entrance, not the common fall + 200.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Scene {
    pub motion: u16,
    pub revert: Option<u32>,
    // Frame and entry in the fighter's own SE bank.
    voice: &'static [(u32, u32)],
}

const fn scene(motion: u16, voice: &'static [(u32, u32)]) -> Scene {
    Scene { motion, voice, revert: None }
}

const fn revert(motion: u16, frame: u32, voice: &'static [(u32, u32)]) -> Scene {
    Scene { motion, voice, revert: Some(frame) }
}

pub(super) struct Presentation {
    pub intro: Scene,
    pub round: [Scene; 2],
    pub finish: [Scene; 2],
}

type Cues = &'static [(u32, u32)];

impl Presentation {
    // One complete set per fighter, traced from moves 0x29 (entrance),
    // 0x2a (round) and 0x2c (match) in the BR3 runtime. Pairs are human,
    // then Beast. A final form change continues on the same motion and tick.
    pub fn new(code: &str) -> Result<Self> {
        let poses = |intro, human: Cues, beast: Cues, win, transformed| Self { intro, round: [scene(252, human), scene(253, beast)], finish: [win, transformed] };
        Ok(match code {
            "ALI" => poses(scene(240, &[(55, 12)]), &[(0, 12)], &[], scene(242, &[(2, 11), (150, 12)]), revert(244, 30, &[(17, 8), (135, 12)])),
            "BAK" => poses(scene(240, &[(48, 36)]), &[(0, 13)], &[(11, 1)], scene(242, &[(30, 11)]), scene(244, &[(116, 6)])),
            "BUS" => poses(scene(241, &[]), &[(0, 15)], &[(30, 1), (65, 1), (80, 1)], scene(243, &[(25, 14)]), scene(245, &[(9, 6), (100, 8)])),
            "GAD" => poses(scene(240, &[(51, 23)]), &[(0, 24)], &[(10, 2)], scene(242, &[(83, 12)]), revert(245, 90, &[(174, 19)])),
            "JEN" => poses(scene(240, &[(15, 32)]), &[(27, 22)], &[], scene(242, &[(63, 11)]), revert(244, 105, &[(62, 8), (201, 24)])),
            "LON" => poses(scene(241, &[]), &[(0, 11)], &[(30, 2)], scene(243, &[(41, 10)]), scene(245, &[(24, 6), (110, 2)])),
            "MAR" => poses(scene(240, &[(34, 20)]), &[(0, 11)], &[(19, 2)], scene(243, &[(63, 9)]), scene(244, &[(2, 2), (40, 1), (124, 6)])),
            "RON" => poses(scene(240, &[(0, 22)]), &[(0, 13)], &[(30, 2)], scene(242, &[(2, 12), (130, 24)]), revert(245, 111, &[(112, 6), (130, 16)])),
            "SHU" => poses(scene(241, &[(47, 15)]), &[(0, 15)], &[], scene(242, &[(91, 13)]), revert(245, 60, &[(114, 27)])),
            "STU" => poses(scene(240, &[]), &[(0, 13)], &[(0, 4)], scene(242, &[(2, 11)]), scene(244, &[(100, 6)])),
            "ULI" => poses(scene(240, &[(22, 20)]), &[(0, 13)], &[(10, 6)], scene(242, &[(10, 31), (74, 16), (155, 11)]), revert(244, 144, &[(69, 6), (164, 36), (222, 32)])),
            "YUG" => poses(scene(240, &[(0, 23)]), &[(0, 12)], &[(5, 2)], scene(242, &[(79, 11)]), revert(245, 46, &[(137, 15)])),
            "MBA" => poses(scene(240, &[(0, 35)]), &[(0, 24)], &[(11, 1)], scene(242, &[(64, 15)]), scene(244, &[(116, 6)])),
            "URA" => poses(scene(240, &[]), &[(45, 20)], &[(19, 2)], scene(242, &[(3, 8), (94, 12)]), scene(244, &[(5, 1), (56, 4), (70, 8)])),
            _ => anyhow::bail!("unknown BR3 presentation for {code}"),
        })
    }

    pub fn clips(&self, beast: bool) -> impl Iterator<Item = u16> {
        let i = usize::from(beast);
        [self.round[i].motion, self.finish[i].motion].into_iter().chain((!beast).then_some(self.intro.motion)).chain((!beast && self.finish[1].revert.is_some()).then_some(self.finish[1].motion))
    }

    fn scenes(&self) -> impl Iterator<Item = Scene> {
        std::iter::once(self.intro).chain(self.round).chain(self.finish)
    }
}

impl Fighter {
    fn present(&mut self, scene: Scene, position: Vec3, forward: Vec3) -> u32 {
        self.state.position = position;
        self.state.forward = forward;
        self.state.change = None;
        self.start(scene.motion, 0);
        self.state.previous = self.joints();
        self.clip().poses.len() as u32
    }

    pub(in crate::crossover) fn entrance(&mut self, position: Vec3, forward: Vec3) -> u32 {
        self.present(self.presentation.intro, position, forward)
    }

    pub(in crate::crossover) fn victory(&mut self, position: Vec3, forward: Vec3, final_win: bool) -> u32 {
        let choices = if final_win { self.presentation.finish } else { self.presentation.round };
        self.present(choices[usize::from(self.beast())], position, forward)
    }

    pub fn voice_entries(&self) -> impl Iterator<Item = u32> + '_ {
        self.presentation.scenes().flat_map(|s| s.voice.iter().map(|&(_, entry)| entry))
    }

    pub fn voice(&self) -> Option<u32> {
        if !self.presenting() {
            return None;
        }
        let scene = self.presentation.scenes().find(|s| s.motion == self.motion())?;
        scene.voice.iter().find(|&&(frame, _)| frame == self.state.frame).map(|&(_, entry)| entry)
    }

    /// Sample the same form and root offsets for the director as for playback.
    /// The returned clips borrow the gameplay palettes, including both parts
    /// of a victory that changes form.
    pub fn scene_samples<'a>(&'a self, mut visit: impl FnMut(u16, bool, bool, Vec3, &'a Pose)) {
        for scene in self.presentation.scenes() {
            let id = scene.motion;
            let beast = id == self.presentation.round[1].motion || id == self.presentation.finish[1].motion;
            for t in 0..self.forms[usize::from(beast)][&id].poses.len() {
                let shown = beast && scene.revert.is_none_or(|end| t < end as usize);
                let frames = &self.forms[usize::from(shown)][&id].poses;
                visit(id, id == self.presentation.intro.motion, shown, frames[0].slots[1].with_y(0.), &frames[t.min(frames.len() - 1)]);
            }
        }
    }

    pub fn motion_frame(&self) -> u32 {
        self.state.frame
    }

    pub(super) fn scene_step(&mut self) {
        self.advance_pose(false);
        // This is a visual change in the final celebration only. Do not
        // consume energy or start a gameplay transformation during results.
        let scene = self.presentation.finish[1];
        if self.motion() == scene.motion && scene.revert == Some(self.state.frame) {
            self.state.beast = false;
            self.state.change = Some(0);
        } else if let Some(t) = self.state.change {
            self.state.change = (t < 15).then_some(t + 1);
        }
    }
}
