//! Evolution Command Training: move identity is recorded by the simulation,
//! independently of hit damage and of the optional input-advice checker.
use crate::virtua_fighter::vf4;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub fn bank(character: usize) -> Option<&'static str> {
    ["aki", "sar", "lau", "shn", "jef", "pai", "jac", "kag", "lio", "wlf", "aoi", "lei", "van", "dur", "goh", "brd"].get(character).copied()
}

/// The per-character training record: prior clears are retained, while each
/// new timed run must complete the whole list again (cmtr_sub_init2 / cmtrCtrlTerm).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub cleared: BTreeSet<u16>,
    pub best_frames: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Step {
    pub pad: u32,
    pub frames: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Exercise {
    pub id: u16,
    pub name_key: String,
    pub u12: u32,
    pub u16: u32,
    /// Opponent setup was missing from converter formats through 11.
    #[serde(default)]
    pub u20: u32,
    pub steps: Vec<Step>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Placement {
    pub yaw: u16,
    pub position: [f32; 3],
}

#[derive(Clone, Debug, Deserialize)]
struct CounterGuard {
    character: usize,
    exercise: u16,
    move_number: u16,
    pad: u32,
}

#[derive(Clone, Debug, Deserialize)]
struct Approach {
    start_distance: f32,
    stop_distance: f32,
    steps: Vec<Step>,
}

#[derive(Clone, Debug, Deserialize)]
struct ReactiveApproach {
    character: usize,
    exercises: Vec<u16>,
    motions: Vec<u32>,
    before_frame: u16,
    max_distance: f32,
}

#[derive(Clone, Debug, Deserialize)]
struct CounterReversal {
    distance: f32,
    lead_frames: i32,
    short_window: i32,
    mask: u32,
    mid_levels: Vec<i32>,
    mid: Step,
    other: Step,
}

#[derive(Clone, Debug, Deserialize)]
struct DemoDelay {
    character: usize,
    exercises: Vec<u16>,
    delay: u32,
}

#[derive(Clone, Debug, Deserialize)]
struct DemoTiming {
    default: u32,
    overrides: Vec<DemoDelay>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Layout {
    special: [[Placement; 2]; 5],
    response: [[Placement; 2]; 2],
    down: [[Placement; 2]; 8],
    side: [[Placement; 2]; 2],
    #[serde(default)]
    drinks: BTreeMap<u16, u8>,
    #[serde(default)]
    cameras: Vec<[f32; 12]>,
    #[serde(default)]
    dummy_attacks: BTreeMap<u16, Vec<Step>>,
    #[serde(default)]
    counter_guards: Vec<CounterGuard>,
    #[serde(default)]
    neutral_guards: Vec<CounterGuard>,
    #[serde(default)]
    ground_approach: Option<Approach>,
    #[serde(default)]
    reactive_approaches: Vec<ReactiveApproach>,
    #[serde(default)]
    counter_reversal: Option<CounterReversal>,
    #[serde(default)]
    demo_timing: Option<DemoTiming>,
}

impl Layout {
    fn load(root: &Path) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("gameplay/command_training.json"))?)?;
        ensure!(value["format"] == "vf4evo_command_training", "unsupported command training setup");
        let mut data: Self = serde_json::from_value(value["placements"].clone())?;
        if let Some(timing) = value.get("demo_timing") {
            let timing: DemoTiming = serde_json::from_value(timing.clone())?;
            ensure!(
                (1..=600).contains(&timing.default)
                    && timing.overrides.len() <= 32
                    && timing.overrides.iter().all(|d| d.character < 16
                        && !d.exercises.is_empty()
                        && d.exercises.len() <= 32
                        && d.exercises.iter().all(|id| *id >= 32)
                        && (1..=600).contains(&d.delay)),
                "invalid training demo timing"
            );
            data.demo_timing = Some(timing);
        }
        if let Some(reversal) = value.get("counter_reversal") {
            let reversal: CounterReversal = serde_json::from_value(reversal.clone())?;
            ensure!(
                reversal.distance > 0.0
                    && reversal.distance < 10.0
                    && (1..=60).contains(&reversal.lead_frames)
                    && (1..=60).contains(&reversal.short_window)
                    && reversal.mask != 0
                    && !reversal.mid_levels.is_empty()
                    && reversal.mid_levels.len() <= 16
                    && reversal.mid_levels.iter().all(|level| (0..=15).contains(level))
                    && [&reversal.mid, &reversal.other].iter().all(|s| s.pad <= 255 && (1..=60).contains(&s.frames)),
                "invalid training counter reversal"
            );
            data.counter_reversal = Some(reversal);
        }
        if let Some(approaches) = value.get("reactive_approaches") {
            data.reactive_approaches = serde_json::from_value(approaches.clone())?;
            ensure!(
                data.reactive_approaches.len() <= 32
                    && data.reactive_approaches.iter().all(|a| a.character < 16
                        && !a.exercises.is_empty()
                        && a.exercises.len() <= 32
                        && a.exercises.iter().all(|id| *id >= 32)
                        && !a.motions.is_empty()
                        && a.motions.len() <= 32
                        && a.motions.iter().all(|id| *id >= 32)
                        && (1..=60).contains(&a.before_frame)
                        && a.max_distance > 0.0
                        && a.max_distance < 10.0),
                "invalid reactive training approach"
            );
        }
        if let Some(approach) = value.get("ground_approach") {
            let approach: Approach = serde_json::from_value(approach.clone())?;
            ensure!(
                approach.start_distance > approach.stop_distance
                    && approach.start_distance < 10.0
                    && approach.stop_distance > 0.0
                    && !approach.steps.is_empty()
                    && approach.steps.len() <= 32
                    && approach.steps.iter().all(|s| s.pad <= 255 && (1..=600).contains(&s.frames)),
                "invalid training ground approach"
            );
            data.ground_approach = Some(approach);
        }
        for (name, target) in [("counter_guards", &mut data.counter_guards), ("neutral_guards", &mut data.neutral_guards)] {
            if let Some(guards) = value.get(name) {
                *target = serde_json::from_value(guards.clone())?;
                ensure!(target.len() <= 32 && target.iter().all(|g| g.character < 16 && g.exercise >= 32 && g.move_number >= 32 && g.pad <= 255), "invalid training guard inputs");
            }
        }
        if let Some(cameras) = value.get("cameras") {
            data.cameras = serde_json::from_value(cameras.clone())?;
            ensure!(data.cameras.len() == 7 && data.cameras.iter().flatten().all(|v| v.is_finite() && v.abs() <= 100.0), "invalid training camera presets");
        }
        if let Some(attacks) = value.get("dummy_attacks") {
            #[derive(Deserialize)]
            struct Attack {
                state: u16,
                steps: Vec<Step>,
            }
            let attacks: Vec<Attack> = serde_json::from_value(attacks.clone())?;
            ensure!(
                matches!(attacks.len(), 21 | 23)
                    && attacks.iter().all(|a| (matches!(a.state, 5 | 6) || (30..=50).contains(&a.state))
                        && !a.steps.is_empty()
                        && a.steps.len() <= 64
                        && a.steps.iter().all(|s| s.pad <= 255 && (1..=600).contains(&s.frames))),
                "invalid training dummy attacks"
            );
            let count = attacks.len();
            data.dummy_attacks = attacks.into_iter().map(|a| (a.state, a.steps)).collect();
            ensure!(data.dummy_attacks.len() == count, "duplicate training dummy state");
        }
        if let Some(requirements) = value.get("drink_requirements") {
            let requirements: Vec<[u16; 2]> = serde_json::from_value(requirements.clone())?;
            ensure!(requirements.len() < 64 && requirements.iter().all(|r| r[0] >= 32 && r[1] <= 40), "invalid training drink requirements");
            data.drinks = requirements.into_iter().map(|[id, count]| (id, count as u8)).collect();
        }
        ensure!(
            data.special.iter().chain(&data.response).chain(&data.down).chain(&data.side).flatten().all(|p| p.position.iter().all(|v| v.is_finite() && v.abs() <= 100.0)),
            "invalid command training position"
        );
        Ok(data)
    }

    /// entCmdTrnNoActCheck (0x2d34c4..0x2d35f8) can leave the forward
    /// task running while the response attack counts down. Only the held
    /// tail of CM_F_F (0x4a9670) survives the position reset. Replaying
    /// both forward edges would start a dash instead of a walk.
    fn response_walk(&self, opponent: u16, gap: f32) -> Option<(u32, Step)> {
        if !(30..53).contains(&(opponent & 0x1fff)) || gap <= 1.5 {
            return None;
        }
        let (hold, lead) = self.ground_approach.as_ref()?.steps.split_last()?;
        // The reset tick itself consumes one frame of the lead-in.
        let wait = lead.iter().map(|s| s.frames).sum::<u32>().saturating_sub(1);
        Some((wait, hold.clone()))
    }

    /// cmtrResetRobPosition (0x327370), in the original priority order.
    fn pair(&self, player: u16, opponent: u16, character: usize) -> Option<[Placement; 2]> {
        let (p, o) = (player & 0x1fff, opponent & 0x1fff);
        let mut pair = if (30..53).contains(&o) {
            self.response[usize::from(p == 23)]
        } else if (23..28).contains(&p) {
            self.special[usize::from(p - 23)]
        } else if (12..20).contains(&p) || (12..20).contains(&o) {
            let (state, seat) = if (12..20).contains(&p) { (p, 0) } else { (o, 4) };
            let index = match state {
                12..=15 => state - 12,
                16 => 1,
                17 => 0,
                _ => state - 16,
            };
            self.down[seat + usize::from(index)]
        } else if (8..10).contains(&p) {
            self.side[usize::from(p - 8)]
        } else {
            return None;
        };
        if character == 11 && matches!(player & 0xe000, 0x6000 | 0x8000) {
            pair[0].yaw ^= 0x8000;
        }
        Some(pair)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Commands {
    pub entries: Vec<Exercise>,
    /// This is the text lookup order, not the exercise order. It can include
    /// named moves with no exercise. cmtr_GetWazaName / GetCommandName.
    pub menu_order: Vec<u16>,
    pub motion_pairs: Vec<[u16; 2]>,
    #[serde(skip)]
    pub layout: Option<Layout>,
}

impl Commands {
    pub fn parse(value: serde_json::Value) -> Result<Self> {
        ensure!(value["format"] == "vf4evo_cmtr", "unsupported command training data");
        let data: Self = serde_json::from_value(value)?;
        ensure!(!data.entries.is_empty() && data.entries.len() <= 512, "invalid command exercise count");
        let mut seen = std::collections::BTreeSet::new();
        for e in &data.entries {
            ensure!(e.id >= 32 && seen.insert(e.id), "invalid or duplicate command exercise {}", e.id);
            ensure!(data.menu_order.contains(&e.id), "exercise {} has no move text", e.id);
            // Jacky's automatic high-punch parry has an empty pad demo.
            ensure!(e.steps.len() <= 256 && e.steps.iter().all(|s| s.frames > 0 && s.frames <= 3600), "invalid command demo {}", e.id);
        }
        Ok(data)
    }

    pub fn load(root: &Path, character: usize) -> Result<Self> {
        let bank = bank(character).context("invalid Command Training character")?;
        let path = root.join(format!("gameplay/cmtr_{bank}.bin.json"));
        let mut commands = Self::parse(serde_json::from_slice(&kumite_fs::read(&path).with_context(|| format!("reading {}", path.display()))?)?)?;
        // Older packs still support ordinary fights. Entering this new mode
        // requires the new setup export, checked by the frontend.
        if kumite_fs::exists(&root.join("gameplay/command_training.json")) {
            commands.layout = Some(Layout::load(root)?);
        }
        Ok(commands)
    }

    pub fn text_index(&self, id: u16) -> Option<usize> {
        self.menu_order.iter().position(|&n| n == id).map(|i| i * 2)
    }

    pub fn motion_numbers(&self) -> BTreeMap<u16, u16> {
        // The original's linear search uses the first match.
        let mut map = BTreeMap::new();
        for &[motion, number] in &self.motion_pairs {
            map.entry(motion).or_insert(number);
        }
        map
    }
}

/// ctrWazaNumMemory (SLUS_206.16 0x325560): ten move numbers and ten
/// corresponding motions. A new unlabelled motion records zero, so an old
/// successful move cannot satisfy a new exercise. No animation-name guessing.
#[derive(Clone, Debug, Default)]
pub struct MoveMemory {
    pub numbers: [u16; 10],
    pub motions: [u16; 10],
    pub revision: u64,
}

impl MoveMemory {
    pub fn reset(&mut self) {
        self.numbers = [0; 10];
        self.motions = [0; 10];
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn record(&mut self, motion: u16, number: u16) {
        self.numbers.rotate_right(1);
        self.motions.rotate_right(1);
        self.numbers[0] = number;
        self.motions[0] = motion;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Explicit CTRL tags override the CMTR motion map. Shared follow-up
    /// animations need the preceding move/motion to identify their command.
    pub fn started(&mut self, motion: u16, tag: Option<u16>, map: &BTreeMap<u16, u16>) {
        let number = tag.filter(|&n| n != 0).or_else(|| map.get(&motion).copied().filter(|&n| n != 0)).unwrap_or_else(|| self.followup(motion));
        self.record(motion, number);
    }

    fn followup(&self, motion: u16) -> u16 {
        let [last, previous, older, ..] = self.numbers;
        let [last_motion, previous_motion, ..] = self.motions;
        match motion {
            0x7c6 => match last {
                0x2e => 0x2f,
                0x6e => 0x6f,
                _ => 0,
            },
            0x7c8 => match last {
                0x27 => 0x28,
                0x36 => 0x37,
                0x5a => 0x5b,
                _ => 0,
            },
            0x9e7 => match last_motion {
                0x9e6 => 0x7b,
                0xa85 => 0x85,
                _ => 0,
            },
            0xa75 => match last {
                0x36 => 0xb6,
                0x5d => 0xb7,
                _ => 0,
            },
            0x11bd => {
                if last_motion == 0xb0 && previous_motion == 0x1282 {
                    0x25
                } else {
                    0x75
                }
            }
            0x5cd => match last {
                0x25 => 0x26,
                0x58 => 0x59,
                _ => 0,
            },
            0x68f => match last {
                0x29 => 0x2b,
                0x32 => 0x33,
                0x4d => 0x4e,
                _ => 0,
            },
            0x690 => {
                if last == 0x30 {
                    0x31
                } else {
                    0
                }
            }
            0x636 | 0x6b3 => {
                if last_motion == 0xb0 {
                    0x7a
                } else {
                    0x76
                }
            }
            0x584 => {
                if last_motion == 0xb0 {
                    0x7b
                } else {
                    0x77
                }
            }
            0x6d0 => {
                if last == 0xb0 {
                    0x85
                } else {
                    0x84
                }
            }
            0x1673 => match previous {
                0x73 => 0x74,
                0x88 => 0x89,
                0x7f => 0x80,
                0x86 => 0x87,
                _ => 0,
            },
            0x16a4 | 0x16a8 => {
                if last_motion == 0xb0 {
                    0x55
                } else {
                    0x48
                }
            }
            0x16a2 => {
                if last_motion == 0xb0 {
                    0x56
                } else {
                    0x49
                }
            }
            0x17bb => match previous {
                0x31 => 0x32,
                0x3b => 0x3c,
                _ => 0,
            },
            0x1838 | 0x1839 | 0x1800 => {
                let base = match last {
                    0x32 => 0x37,
                    0x22 => 0x24,
                    0x47 => 0x48,
                    0x6c => 0x6d,
                    0x2c => 0x2e,
                    0x31 => 0x34,
                    _ => return 0,
                };
                base + match motion {
                    0x1838 => 2,
                    0x1800 => 1,
                    _ => 0,
                }
            }
            0x1819 => match older {
                0x28 => 0x29,
                0x3f => 0x40,
                0x4e => 0x4f,
                0x65 => 0x66,
                0x76 => 0x77,
                0x32 => 0x33,
                _ => 0,
            },
            0xdd6 | 0xdd8 => match last_motion {
                0xab => 0x77,
                0xb0 => 0x84,
                _ => 0,
            },
            0xdaf => match last_motion {
                0xab => 0x78,
                0xb0 => 0x85,
                _ => 0,
            },
            0xdfd | 0xdfe => match last {
                0x36 => 0xaf,
                0x3f => 0xb0,
                _ => 0,
            },
            _ => 0,
        }
    }

    /// Some held/extended moves become a different exercise while their
    /// animation continues. Called only when that animation advances.
    pub fn advanced(&mut self, motion: u16, frame: i32) {
        let (expected, threshold, result) = match self.numbers[0] {
            0x68 => (0x104e, 50, 0x69),
            0x25 => (0xa8c, 20, 0x27),
            0x2b => (0xa94, 30, 0x2c),
            0x2d => (0xa89, 20, 0x2f),
            0x56 => (0xa2c, 28, 0x57),
            0xad => (0xa70, 18, 0x66),
            0xae => (0xad0, 27, 0x74),
            0xaf => (0xa61, 42, 0x6d),
            0xb0 => (0xa8b, 24, 0x72),
            0xb1 => (0xaa7, 73, 0x71),
            0xb2 => (0xacd, 27, 0xa1),
            0xb4 => (0xacb, 31, 0xa5),
            0xb3 => (0xaca, 28, 0xa3),
            0xb5 => (0xacc, 33, 0xa7),
            0x31 => (0x141b, 27, 0x32),
            // The original tests only the previous move number for this row.
            0x84 => (motion, 31, 0x39),
            _ => return,
        };
        if motion == expected && frame >= threshold {
            self.record(motion, result);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Practice,
    Menu,
    List,
    Demo,
    CharacterSelect,
    MainMenu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    CharacterSelect,
    MainMenu,
}

/// A session owns exercise completion, never the demo player. Advancing an
/// exercise clears move history but lets the actual attack finish playing.
#[derive(Clone, Debug)]
pub struct Training {
    pub commands: std::sync::Arc<Commands>,
    pub character: usize,
    pub page: Page,
    pub exercise: usize,
    pub selected: usize,
    pub completed: Vec<bool>,
    pub locked: bool,
    pub input_display: vf4::training_input::Display,
    pub input_history: vf4::training_input::History,
    pub elapsed: u64,
    record: Record,
    record_dirty: bool,
    pub success_frames: u32,
    reset: bool,
    clear_memory: bool,
    demo_step: usize,
    demo_left: u32,
    demo_side_down: bool,
    demo_wait: u32,
    seen_revision: u64,
    saved_drinks: Option<[u8; 2]>,
    dummy_exercise: usize,
    dummy_wait: u32,
    response_walk: Option<(u32, Step)>,
    dummy_step: usize,
    dummy_left: u32,
    dummy_started: bool,
    dummy_approach: Option<(usize, u32)>,
    dummy_approached: bool,
}

impl Training {
    /// cmtrResetRobPosition requests a fresh view for every exercise/demo.
    /// Grounded setups take priority over the five special placements.
    pub fn camera(&self) -> Option<(glam::Vec3, glam::Vec3)> {
        let exercise = self.current();
        let (player, opponent) = ((exercise.u16 >> 16) as u16 & 0x1fff, exercise.u20 as u16 & 0x1fff);
        let index = if (12..20).contains(&player) || (12..20).contains(&opponent) {
            6
        } else if (23..28).contains(&player) {
            usize::from(player - 22)
        } else {
            0
        };
        let preset = self.commands.layout.as_ref()?.cameras.get(index)?;
        Some((glam::Vec3::new(preset[0], preset[1], preset[2]), glam::Vec3::new(preset[6], preset[7], preset[8])))
    }

    pub fn new(commands: Commands, character: usize) -> Self {
        let completed = vec![false; commands.entries.len()];
        Self {
            commands: std::sync::Arc::new(commands),
            character,
            page: Page::Practice,
            exercise: 0,
            selected: 0,
            completed,
            locked: false,
            input_display: Default::default(),
            input_history: Default::default(),
            elapsed: 0,
            record: Record::default(),
            record_dirty: false,
            success_frames: 0,
            reset: true,
            clear_memory: true,
            demo_step: 0,
            demo_left: 0,
            demo_side_down: false,
            demo_wait: 15,
            seen_revision: 0,
            saved_drinks: None,
            dummy_exercise: usize::MAX,
            dummy_wait: 61,
            response_walk: None,
            dummy_step: 0,
            dummy_left: 0,
            dummy_started: false,
            dummy_approach: None,
            dummy_approached: false,
        }
    }

    pub fn restore_record(&mut self, mut record: Record) {
        record.cleared.retain(|id| self.commands.entries.iter().any(|exercise| exercise.id == *id));
        record.best_frames = record.best_frames.filter(|frames| (1..=216_000).contains(frames));
        self.record = record;
        self.record_dirty = false;
    }

    pub fn cleared(&self, exercise: usize) -> bool {
        self.commands.entries.get(exercise).is_some_and(|entry| self.record.cleared.contains(&entry.id))
    }

    /// Save only new progress/a better full-list time, not every repeated OK.
    pub fn take_record_change(&mut self) -> Option<Record> {
        std::mem::take(&mut self.record_dirty).then(|| self.record.clone())
    }

    /// cmtrCtrlMain 0x329250..0x3293a8 counts every menu/demo tick,
    /// even while the fighters are paused, until the entire list is cleared.
    /// The retail counter saturates at 0x34bc0 (60 minutes at 60 Hz).
    pub fn clock_tick(&mut self) {
        if !self.completed.iter().all(|done| *done) {
            self.elapsed = self.elapsed.saturating_add(1).min(216_000);
        }
    }

    pub fn current(&self) -> &Exercise {
        &self.commands.entries[self.exercise]
    }
    /// cmtrCpudemoDisp 0x328a10 tests byte 17 bit 0 of this entry.
    pub fn show_countdown_help(&self) -> bool {
        self.page == Page::Demo && self.current().u16 & 0x100 != 0
    }

    /// entCmdTrnAttackMode (0x2d22b8) and the down-attack task display
    /// 3, 2, 1 over the opponent for twenty ticks each. The first wait
    /// tick enters the task. The attack starts after the last count.
    pub fn opponent_countdown(&self) -> Option<u8> {
        if !matches!(self.page, Page::Demo | Page::Practice) || self.reset || self.dummy_exercise != self.exercise || self.dummy_step != 0 || self.dummy_left != 0 || self.dummy_wait >= 60 {
            return None;
        }
        Some((self.dummy_wait / 20) as u8 + 1)
    }

    pub fn paused(&self) -> bool {
        !matches!(self.page, Page::Practice | Page::Demo)
    }
    pub fn open(&mut self) {
        self.page = Page::Menu;
        self.selected = 0;
    }

    fn restart_demo(&mut self) {
        self.demo_step = 0;
        self.demo_left = 0;
        self.demo_wait = self
            .commands
            .layout
            .as_ref()
            .and_then(|l| l.demo_timing.as_ref())
            .map_or(15, |timing| timing.overrides.iter().find(|d| d.character == self.character && d.exercises.contains(&self.current().id)).map_or(timing.default, |d| d.delay));
        self.reset = true;
    }

    pub fn input(&mut self, input: vf4::training::Input) -> Option<Action> {
        use crate::virtua_fighter::vf4::training::Input;
        match (self.page, input) {
            (Page::Practice, Input::Start | Input::Back) => self.open(),
            (Page::Demo, Input::Horizontal(d)) => {
                self.exercise = (self.exercise as i32 + d).rem_euclid(self.commands.entries.len() as i32) as usize;
                self.restart_demo();
                // cmtrCpudemoDisp returns after changing exercises (0x328a04).
                // The dummy starts its new cycle, but the player's countdown
                // first runs on the next tick. Automatic repeats use the normal delay.
                self.demo_wait = self.demo_wait.saturating_add(1);
            }
            (Page::Demo, Input::Start | Input::Back | Input::Confirm) => {
                self.page = Page::List;
                self.reset = true;
            }
            (Page::Menu, Input::Vertical(d)) => self.selected = (self.selected as i32 + d).rem_euclid(5) as usize,
            (Page::Menu, Input::Horizontal(d)) if self.selected == 1 => self.input_display = self.input_display.cycle(d),
            (Page::Menu, Input::Horizontal(_)) if self.selected == 2 => self.locked = !self.locked,
            (Page::Menu, Input::Confirm) => match self.selected {
                0 => self.page = Page::List,
                1 => self.input_display = self.input_display.cycle(1),
                2 => self.locked = !self.locked,
                3 => {
                    self.page = Page::CharacterSelect;
                    self.selected = 1;
                }
                _ => {
                    self.page = Page::MainMenu;
                    self.selected = 1;
                }
            },
            (Page::Menu | Page::List, Input::Start) | (Page::Menu, Input::Back) => {
                self.page = Page::Practice;
                self.clear_memory = true;
            }
            (Page::List, Input::Back) => self.open(),
            (Page::List, Input::Vertical(d)) => {
                // Retail's list stops at its first/last entry; it does not
                // wrap like the shoulder-button demonstration navigation.
                self.exercise = (self.exercise as i32 + d).clamp(0, self.commands.entries.len() as i32 - 1) as usize;
                self.reset = true;
            }
            (Page::List, Input::Confirm) => {
                self.page = Page::Demo;
                self.restart_demo();
            }
            (Page::CharacterSelect | Page::MainMenu, Input::Vertical(_)) => self.selected ^= 1,
            (Page::CharacterSelect | Page::MainMenu, Input::Back | Input::Start) => self.open(),
            (Page::CharacterSelect | Page::MainMenu, Input::Confirm) => {
                if self.selected == 0 {
                    return Some(if self.page == Page::CharacterSelect { Action::CharacterSelect } else { Action::MainMenu });
                }
                self.open();
            }
            _ => {}
        }
        None
    }

    /// Called before the normal fight update. Demonstrations feed the disc's
    /// pad sequence into the same simulation as a human; they never force an
    /// animation or fabricate hits. Position resets are session commands.
    pub fn before(&mut self, setup: &vf4::fight::Setup, fight: &mut vf4::fight::Fight, human: vf4::fight::Buttons) -> [vf4::fight::Buttons; 2] {
        use crate::virtua_fighter::vf4::fight::Buttons;
        let resetting = self.reset;
        if self.reset {
            self.dummy_exercise = usize::MAX;
            let mut drinks = fight.f.each_ref().map(|f| f.drinks);
            if self.page == Page::Demo {
                self.saved_drinks.get_or_insert(drinks);
                if self.character == 3 {
                    drinks[0] = self.commands.layout.as_ref().and_then(|l| l.drinks.get(&self.current().id).copied()).unwrap_or(0);
                }
            } else if let Some(saved) = self.saved_drinks.take() {
                drinks = saved;
            }
            let (player, opponent) = ((self.current().u16 >> 16) as u16, self.current().u20 as u16);
            // Sample the old gap before the preset moves the fighters.
            self.response_walk = if self.page == Page::Demo { self.commands.layout.as_ref().and_then(|layout| layout.response_walk(opponent, fight.dist())) } else { None };
            *fight = vf4::fight::Fight::training(setup);
            if let Some(pair) = self.commands.layout.as_ref().and_then(|l| l.pair(player, opponent, self.character)) {
                let positions = pair.map(|p| glam::Vec3::from(p.position));
                let yaws = pair.map(|p| -f32::from(p.yaw) / 65536.0 * std::f32::consts::TAU);
                fight.reset_training_positions(setup, positions, yaws);
            }
            if opponent & 0x1fff == 1 {
                fight.set_training_crouch(setup, 1);
            } else if (12..20).contains(&(player & 0x1fff)) {
                fight.set_training_down(setup, 0, player & 0x1fff >= 16);
            } else if (12..20).contains(&(opponent & 0x1fff)) {
                fight.set_training_down(setup, 1, opponent & 0x1fff >= 16);
            }
            for (i, word) in [player, opponent].into_iter().enumerate() {
                let character = setup.fighters[i].char_id;
                let state = word & 0x1fff;
                let bits = word & 0xe000;
                let style = match character {
                    1 | 2 | 3 | 7 | 11 if state == 23 && matches!(bits, 0x2000 | 0x4000 | 0x6000 | 0x8000) => usize::from(bits >> 13),
                    12 if bits == 0x2000 => 1,
                    _ => 0,
                };
                let mirror = matches!(character, 6 | 13) && bits == 0x2000;
                if style != 0 || mirror {
                    fight.set_training_style(setup, i, style, mirror);
                }
            }
            for (fighter, count) in fight.f.iter_mut().zip(drinks) {
                fighter.drinks = count;
            }
            fight.initialize_training_pose();
            self.reset = false;
            self.clear_memory = true;
        }
        if self.clear_memory {
            for fighter in &mut fight.f {
                fighter.move_memory.reset();
            }
            self.seen_revision = fight.f[0].move_memory.revision;
            self.clear_memory = false;
        }
        if self.current().u20 as u16 & 0x1fff == 0 {
            fight.hold_training_down(1);
        }
        // Reset precedes both robots' training controllers.
        if resetting && self.page == Page::Demo {
            // Fixed posture modes already hold their input during reset;
            // otherwise a crouching preset starts rising for one frame.
            let state = self.current().u20 as u16 & 0x1fff;
            return [Buttons::default(), Buttons { down: state == 1, g: state == 2, ..Default::default() }];
        }
        let dummy = self.dummy(setup, fight);
        if self.page != Page::Demo {
            return [human, dummy];
        }
        // Empty authored input (Jacky's automatic parry) leaves the player
        // neutral while the dummy keeps attacking. Retail ltcControlCtrl
        // keeps that zero-duration first entry active; restarting after
        // sixty idle frames would erase the catch on its contact frame.
        if self.current().steps.is_empty() {
            return [Buttons::default(), dummy];
        }
        if self.demo_wait > 0 {
            self.demo_wait -= 1;
            // cmtrCpudemoDisp (0x328a70) starts the recorded input on
            // the frame the counter reaches zero, not one frame later.
            if self.demo_wait > 0 {
                return [Buttons::default(), dummy];
            }
        }
        let Some(step) = self.current().steps.get(self.demo_step) else {
            // cmtrCpudemoDisp waits for the player's motion lock. The
            // passive opponent may still be lying after a ground attack.
            if !fight.motion_locked(setup, 0) {
                self.demo_left += 1;
                if self.demo_left >= 60 {
                    self.restart_demo();
                    // cmtrCpudemoDisp requests the next reset in this frame;
                    // postponing it adds a frame to every repeat.
                    return self.before(setup, fight, human);
                }
            } else {
                self.demo_left = 0;
            }
            return [Buttons::default(), dummy];
        };
        let (pad, frames) = (step.pad, step.frames);
        // ltcControlCtrl resolves stance-relative side directions once at
        // each recorded step, then holds that physical direction throughout.
        if self.demo_left == 0 {
            self.demo_side_down = fight.relative_side_down(setup, 0);
        }
        self.demo_left += 1;
        if self.demo_left >= frames {
            self.demo_step += 1;
            self.demo_left = 0;
        }
        let right = fight.body_toward_right(setup, 0);
        let buttons = Buttons {
            g: pad & 1 != 0,
            p: pad & 2 != 0,
            k: pad & 4 != 0,
            down: pad & 0x40 != 0 || pad & if self.demo_side_down { 0x400 } else { 0x800 } != 0,
            up: pad & 0x80 != 0 || pad & if self.demo_side_down { 0x800 } else { 0x400 } != 0,
            right: pad & if right { 0x110 } else { 0x220 } != 0,
            left: pad & if right { 0x220 } else { 0x110 } != 0,
        };
        [buttons, dummy]
    }

    /// entCmdTrnAttackMode: the opponent counts down, then enters an authored
    /// pad sequence through the same command recognizer as the player.
    fn dummy(&mut self, setup: &vf4::fight::Setup, fight: &vf4::fight::Fight) -> vf4::fight::Buttons {
        use crate::virtua_fighter::vf4::fight::{Buttons, State};
        if self.dummy_exercise != self.exercise {
            self.dummy_exercise = self.exercise;
            self.dummy_wait = 61; // sixty countdown frames plus task entry
            self.dummy_step = 0;
            self.dummy_left = 0;
            self.dummy_started = false;
            self.dummy_approach = None;
            self.dummy_approached = false;
        }
        let state = self.current().u20 as u16 & 0x1fff;
        let player = &fight.f[0];
        if state == 4 {
            if let Some(rule) = self.commands.layout.as_ref().and_then(|l| l.counter_reversal.as_ref()) {
                let input = setup.info(0, &player.mot.name).and_then(|m| {
                    let first = m.hit_start?;
                    let before = player.mot.f < first as f32;
                    let window = first < rule.short_window || player.mot.f >= (first - rule.lead_frames) as f32;
                    (before && window && fight.dist() < rule.distance && m.kaesare.is_some_and(|(mask, _)| mask & rule.mask != 0)).then(|| {
                        if m.attack.is_some_and(|a| rule.mid_levels.contains(&a.hit_level)) {
                            &rule.mid
                        } else {
                            &rule.other
                        }
                    })
                });
                if let Some(input) = input {
                    if self.dummy_left < input.frames {
                        self.dummy_left += 1;
                        return Self::dummy_buttons(setup, fight, input.pad);
                    }
                } else {
                    self.dummy_left = 0;
                }
            }
            return Buttons::default();
        }
        if state == 0 {
            if let Some(layout) = self.commands.layout.as_ref() {
                let trigger = layout.reactive_approaches.iter().any(|a| {
                    a.character == self.character
                        && a.exercises.contains(&self.current().id)
                        && player.mot.f < f32::from(a.before_frame)
                        && fight.dist() < a.max_distance
                        && setup.info(0, &player.mot.name).is_some_and(|m| a.motions.contains(&m.id))
                });
                if let Some(approach) = layout.ground_approach.as_ref() {
                    if self.dummy_approach.is_none() && trigger {
                        self.dummy_approach = Some((0, 0));
                    }
                    if let Some((step, left)) = self.dummy_approach.as_mut() {
                        if fight.dist() > approach.stop_distance {
                            if let Some(input) = approach.steps.get(*step) {
                                let pad = input.pad;
                                *left += 1;
                                if *left >= input.frames {
                                    *step += 1;
                                    *left = 0;
                                }
                                return Self::dummy_buttons(setup, fight, pad);
                            }
                        }
                        self.dummy_approach = None;
                    }
                }
            }
        }
        // Both neutral and counter-hit exercises have authored opening
        // guards. Feed those pads through the ordinary posture simulation.
        if matches!(state, 0 | 3) && fight.dist() <= 1.8 && setup.info(0, &player.mot.name).is_some_and(|m| player.mot.f < m.hit_end.unwrap_or(0) as f32) {
            if let Some(guard) = self.commands.layout.as_ref().and_then(|l| {
                let guards = if state == 0 { &l.neutral_guards } else { &l.counter_guards };
                guards.iter().find(|g| g.character == self.character && g.exercise == self.current().id && g.move_number == player.move_memory.numbers[0])
            }) {
                return Self::dummy_buttons(setup, fight, guard.pad);
            }
        }
        if state == 1 || state == 2 {
            return Buttons { down: state == 1, g: state == 2, ..Default::default() };
        }
        if state == 3 {
            // entCmdTrnCounterYarareMode (0x2d1b20): start a real kick
            // shortly before the player's first active frame, within 1.8 m.
            let attacking = player.state == State::Attack
                && setup.info(0, &player.mot.name).is_some_and(|m| {
                    let first = m.hit_start.unwrap_or(0) as f32;
                    player.mot.f > first - 4.0 && player.mot.f < first
                });
            return Buttons { k: attacking && fight.dist() <= 1.8, ..Default::default() };
        }
        if setup.fighters[1].char_id != 13 {
            return Buttons::default();
        }
        let Some(steps) = self.commands.layout.as_ref().and_then(|l| l.dummy_attacks.get(&state)) else { return Buttons::default() };
        let ground = matches!(state, 5 | 6);
        let player_down = setup.info(0, &player.mot.name).is_some_and(|m| m.flags_at(player.mot.f as i32) & 0xc00 != 0);
        if (ground && !player_down)
            || (!ground && matches!(player.state, State::Down | State::Falling | State::Landed | State::Rising))
            || matches!(fight.f[1].state, State::Hitstun | State::Thrown | State::Falling | State::Down)
        {
            self.dummy_wait = 61;
            self.response_walk = None;
            self.dummy_step = 0;
            self.dummy_left = 0;
            self.dummy_started = false;
            self.dummy_approach = None;
            self.dummy_approached = false;
            return Buttons::default();
        }
        if ground && !self.dummy_approached {
            if let Some(approach) = self.commands.layout.as_ref().and_then(|l| l.ground_approach.as_ref()) {
                if self.dummy_approach.is_none() && fight.dist() > approach.start_distance {
                    self.dummy_approach = Some((0, 0));
                    return Buttons::default();
                }
                if let Some((step, left)) = self.dummy_approach.as_mut() {
                    if fight.dist() > approach.stop_distance {
                        if let Some(input) = approach.steps.get(*step) {
                            let pad = input.pad;
                            *left += 1;
                            if *left >= input.frames {
                                *step += 1;
                                *left = 0;
                            }
                            return Self::dummy_buttons(setup, fight, pad);
                        }
                    }
                    self.dummy_approach = None;
                    self.dummy_approached = fight.dist() <= approach.start_distance;
                    return Buttons::default();
                }
            }
            self.dummy_approached = true;
        }
        if self.dummy_step >= steps.len() {
            // A one-frame pad sequence finishes before the buffered command
            // enters its animation. Wait for that attack to start and finish
            // before counting down the next one; otherwise a resisted jab
            // starts another countdown while its first jab is still pending.
            self.dummy_started |= !fight.f[1].state.free();
            if self.dummy_started && fight.f[1].state.free() {
                self.dummy_step = 0;
                self.dummy_wait = 61;
                self.dummy_started = false;
            }
            return Buttons::default();
        }
        if self.dummy_wait > 0 {
            self.dummy_wait -= 1;
            if let Some((wait, hold)) = &mut self.response_walk {
                if *wait > 0 {
                    *wait -= 1;
                } else if hold.frames > 0 {
                    hold.frames -= 1;
                    return Self::dummy_buttons(setup, fight, hold.pad);
                }
            }
            return Buttons::default();
        }
        self.response_walk = None;
        let step = &steps[self.dummy_step];
        let pad = step.pad;
        self.dummy_left += 1;
        if self.dummy_left >= step.frames {
            self.dummy_step += 1;
            self.dummy_left = 0;
        }
        Self::dummy_buttons(setup, fight, pad)
    }

    fn dummy_buttons(setup: &vf4::fight::Setup, fight: &vf4::fight::Fight, pad: u32) -> vf4::fight::Buttons {
        use crate::virtua_fighter::vf4::fight::Buttons;
        let right = fight.body_toward_right(setup, 1);
        Buttons {
            g: pad & 1 != 0,
            p: pad & 2 != 0,
            k: pad & 4 != 0,
            down: pad & 0x840 != 0,
            up: pad & 0x480 != 0,
            right: pad & if right { 0x110 } else { 0x220 } != 0,
            left: pad & if right { 0x220 } else { 0x110 } != 0,
        }
    }

    /// cmtrWazaCheckDisp 0x328e40: latest recorded move must equal the
    /// selected exercise. Hit/guard/whiff is deliberately not a requirement.
    pub fn after(&mut self, memory: &MoveMemory) -> bool {
        self.success_frames = self.success_frames.saturating_sub(1);
        if self.page != Page::Practice {
            return false;
        }
        if self.seen_revision == memory.revision {
            return false;
        }
        self.seen_revision = memory.revision;
        if memory.numbers[0] != self.current().id & 0x3fff {
            return false;
        }
        self.record_dirty |= self.record.cleared.insert(self.current().id);
        self.completed[self.exercise] = true;
        if self.completed.iter().all(|done| *done) {
            let frames = self.elapsed.clamp(1, 216_000) as u32;
            if self.record.best_frames.is_none_or(|best| frames < best) {
                self.record.best_frames = Some(frames);
                self.record_dirty = true;
            }
        }
        self.success_frames = 35;
        if !self.locked {
            self.exercise = (self.exercise + 1) % self.commands.entries.len();
        }
        self.clear_memory = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::virtua_fighter::vf4::training::Input;
    use serde_json::json;

    #[test]
    fn input_display_menu_cycles_without_changing_lock_or_exercise() {
        use crate::virtua_fighter::vf4::training_input::Display;
        let mut t = Training::new(commands(), 0);
        t.open();
        t.input(Input::Vertical(1));
        t.input(Input::Horizontal(-1));
        assert_eq!(t.input_display, Display::Controller);
        t.input(Input::Confirm);
        assert_eq!(t.input_display, Display::Off);
        t.input(Input::Horizontal(1));
        assert_eq!(t.input_display, Display::Events);
        assert!(!t.locked);
        t.input(Input::Vertical(1));
        t.input(Input::Confirm);
        assert!(t.locked);
        t.input(Input::Start);
        assert_eq!((t.page, t.exercise), (Page::Practice, 0));
    }

    #[test]
    fn saved_clears_do_not_complete_a_new_timed_run() {
        let mut t = Training::new(commands(), 0);
        t.restore_record(Record { cleared: [32, 34].into(), best_frames: Some(200) });
        assert!(t.cleared(0) && t.cleared(1));
        assert_eq!(t.completed, [false, false]);
        let mut memory = MoveMemory::default();
        t.elapsed = 100;
        memory.record(100, 32);
        assert!(t.after(&memory));
        assert!(t.take_record_change().is_none());
        t.elapsed = 150;
        memory.record(101, 34);
        assert!(t.after(&memory));
        let record = t.take_record_change().unwrap();
        assert_eq!(record.best_frames, Some(150));
        assert_eq!(serde_json::from_str::<Record>(&serde_json::to_string(&record).unwrap()).unwrap(), record);
        t.clock_tick();
        assert_eq!(t.elapsed, 150);
        // A repeated, slower run retains its best and avoids redundant writes.
        let mut t = Training::new(commands(), 0);
        t.restore_record(record);
        t.elapsed = 300;
        memory.record(100, 32);
        assert!(t.after(&memory));
        memory.record(101, 34);
        assert!(t.after(&memory));
        assert!(t.take_record_change().is_none());
    }

    #[test]
    fn partial_training_progress_survives_a_restart() {
        let mut t = Training::new(commands(), 0);
        let mut memory = MoveMemory::default();
        memory.record(100, 32);
        assert!(t.after(&memory));
        let record = t.take_record_change().unwrap();
        assert_eq!(record.best_frames, None);
        assert!(t.take_record_change().is_none());
        let mut restored = Training::new(commands(), 0);
        restored.restore_record(record);
        assert!(restored.cleared(0));
        assert!(!restored.cleared(1));
        assert_eq!(restored.elapsed, 0);
        assert_eq!(restored.completed, [false, false]);
    }

    #[test]
    fn command_clock_includes_menus_and_demo_but_stops_at_full_clear() {
        let mut training = Training::new(commands(), 0);
        // PCSX2: command-clock-original.json, thirty display ticks advance
        // elapsed by thirty in List/Menu while the fight frame is unchanged.
        for page in [Page::Practice, Page::List, Page::Demo, Page::Menu, Page::CharacterSelect, Page::MainMenu] {
            training.page = page;
            let before = training.elapsed;
            for _ in 0..30 {
                training.clock_tick();
            }
            assert_eq!(training.elapsed, before + 30);
        }
        training.completed[0] = true;
        training.clock_tick();
        assert_eq!(training.elapsed, 181);
        training.completed[1] = true;
        training.clock_tick();
        assert_eq!(training.elapsed, 181);
    }

    #[test]
    fn command_clock_caps_at_the_original_sixty_minute_limit() {
        let mut training = Training::new(commands(), 0);
        training.elapsed = 215_999;
        for _ in 0..3 {
            training.clock_tick();
        }
        assert_eq!(training.elapsed, 216_000);
    }

    fn commands() -> Commands {
        Commands::parse(json!({"format":"vf4evo_cmtr", "entries":[
            {"id":32,"name_key":"P","u12":0,"u16":0,"steps":[{"pad":2,"frames":3}]},
            {"id":34,"name_key":"K","u12":0,"u16":0,"steps":[{"pad":4,"frames":3}]}],
            "menu_order":[32,33,34],"motion_pairs":[[100,32],[101,34]]}))
        .unwrap()
    }

    #[test]
    fn countdown_uses_the_attack_clock_and_the_authored_help_flag() {
        let mut data = commands();
        data.entries[0].u16 |= 0x100;
        let mut t = Training::new(data, 0);
        t.page = Page::Demo;
        t.reset = false;
        t.exercise = 1;
        assert!(!t.show_countdown_help());
        t.exercise = 0;
        t.dummy_exercise = t.exercise;
        assert!(t.show_countdown_help());
        for (ticks, expected) in [(61, None), (60, None), (59, Some(3)), (40, Some(3)), (39, Some(2)), (20, Some(2)), (19, Some(1)), (0, Some(1))] {
            t.dummy_wait = ticks;
            assert_eq!(t.opponent_countdown(), expected);
        }
        t.dummy_left = 1;
        assert_eq!(t.opponent_countdown(), None);
        t.dummy_left = 0;
        t.dummy_step = 1;
        assert_eq!(t.opponent_countdown(), None);
        t.dummy_step = 0;
        t.open();
        assert_eq!(t.opponent_countdown(), None);
        assert!(!t.show_countdown_help());
    }

    #[test]
    fn text_order_is_not_exercise_order() {
        let c = commands();
        assert_eq!(c.entries.len(), 2);
        assert_eq!(c.text_index(c.entries[1].id), Some(4));
    }

    #[test]
    fn wrong_move_demo_and_stale_history_never_award_credit() {
        let mut t = Training::new(commands(), 0);
        let mut m = MoveMemory::default();
        m.record(101, 34);
        assert!(!t.after(&m));
        m.record(100, 32);
        assert!(t.after(&m));
        assert_eq!(t.exercise, 1);
        assert_eq!(t.completed, [true, false]);
        assert!(!t.after(&m));
        t.open();
        t.input(Input::Confirm);
        t.input(Input::Confirm);
        assert_eq!(t.page, Page::Demo);
        m.record(101, 34);
        assert!(!t.after(&m));
        assert_eq!(t.completed, [true, false]);
    }

    #[test]
    fn locked_practice_counts_once_and_preserves_selection() {
        let mut t = Training::new(commands(), 0);
        t.locked = true;
        let mut m = MoveMemory::default();
        m.record(100, 32);
        assert!(t.after(&m));
        assert_eq!(t.exercise, 0);
        assert!(!t.after(&m));
        m.record(100, 32);
        assert!(t.after(&m));
        assert_eq!(t.completed.iter().filter(|&&v| v).count(), 1);
    }

    #[test]
    fn memory_keeps_shared_followups_and_clears_unlabelled_motions() {
        let mut m = MoveMemory::default();
        let map = BTreeMap::from([(100, 0x2e)]);
        m.started(100, None, &map);
        m.started(0x7c6, None, &map);
        assert_eq!(&m.numbers[..2], &[0x2f, 0x2e]);
        m.started(100, Some(0x6e), &map);
        m.started(0x7c6, None, &map);
        assert_eq!(m.numbers[0], 0x6f);
        m.started(1, None, &map);
        assert_eq!(m.numbers[0], 0);
        m.record(0xa8c, 0x25);
        m.advanced(0xa8c, 19);
        assert_eq!(m.numbers[0], 0x25);
        m.advanced(0xa8c, 20);
        assert_eq!(&m.numbers[..2], &[0x27, 0x25]);
        let revision = m.revision;
        m.advanced(0xa8c, 21);
        assert_eq!(m.revision, revision);
    }
}
