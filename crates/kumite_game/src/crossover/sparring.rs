//! Deterministic exhibition inputs. Commands pass through the native drivers;
//! this never selects a motion, applies damage or bypasses recovery directly.
use super::{action_pad, actions, Fighter, Match, Phase, Title};
use crate::virtua_fighter::vf4::fight::{Buttons, State};
use kumite_sim::ai::{Ai, AiData, AiRng, Sight};
use kumite_sim::input::Pad;
use std::sync::Arc;

pub struct Technique {
    pub command: &'static str,
    /// Relative numpad direction, button mask, held frames. Tekken: 1/2/3/4;
    /// VF4: P/K/G. Explicit release frames separate taps and combo presses.
    steps: &'static [(u8, u8, u32)],
}

impl Technique {
    pub fn frames(&self) -> u32 {
        self.steps.iter().map(|s| s.2).sum()
    }

    pub fn input(&self, mut frame: u32, toward_right: bool) -> (Pad, Buttons) {
        let (mut dir, mut buttons) = (5, 0);
        for &(d, b, n) in self.steps {
            if frame < n {
                (dir, buttons) = (d, b);
                break;
            }
            frame -= n;
        }
        pads(dir, buttons, toward_right)
    }
}

fn pads(dir: u8, buttons: u8, right: bool) -> (Pad, Buttons) {
    let forward = matches!(dir, 3 | 6 | 9);
    let back = matches!(dir, 1 | 4 | 7);
    let (left, right) = if right { (back, forward) } else { (forward, back) };
    let (down, up) = (dir <= 3, dir >= 7);
    (Pad { left, right, down, up, buttons, ..Default::default() }, Buttons { left, right, down, up, p: buttons & 1 != 0, k: buttons & 2 != 0, g: buttons & 4 != 0 })
}

// Verified against the converted command tables in the owned-pack test. Keep
// these character-specific: other fighters receive the basic fallback below.
pub const PAUL: &[Technique] = &[
    Technique { command: "qcf+2", steps: &[(5, 0, 4), (2, 0, 2), (3, 0, 2), (6, 2, 1)] },
    Technique { command: "d/f+2", steps: &[(5, 0, 4), (3, 2, 1)] },
    Technique { command: "d+4", steps: &[(5, 0, 4), (2, 8, 1)] },
    Technique { command: "qcb+4", steps: &[(5, 0, 4), (2, 0, 2), (1, 0, 2), (4, 8, 1)] },
    Technique { command: "u/f+4", steps: &[(5, 0, 4), (9, 8, 1)] },
    Technique { command: "1+3", steps: &[(5, 0, 4), (5, 5, 3)] },
    Technique { command: "1,2", steps: &[(5, 0, 4), (5, 1, 1), (5, 0, 9), (5, 2, 1)] },
];

// Tekken Tag moveset 4. Inputs are relative to the current facing. Use
// short releases for counters and the full three-frame throw input.
pub const YOSHIMITSU: &[Technique] = &[
    Technique { command: "u+2", steps: &[(5, 0, 4), (8, 2, 1)] },
    Technique { command: "qcf+1", steps: &[(5, 0, 4), (2, 0, 2), (3, 0, 2), (6, 1, 2)] },
    Technique { command: "d/f+1", steps: &[(5, 0, 1), (3, 1, 1)] },
    Technique { command: "d/f+2", steps: &[(5, 0, 1), (3, 2, 1)] },
    Technique { command: "d/f+4", steps: &[(5, 0, 1), (3, 8, 1)] },
    Technique { command: "u/f+4", steps: &[(5, 0, 1), (9, 8, 1)] },
    Technique { command: "f+3", steps: &[(5, 0, 1), (6, 4, 1)] },
    Technique { command: "f+4", steps: &[(5, 0, 1), (6, 8, 1)] },
    Technique { command: "d/b+3", steps: &[(5, 0, 1), (1, 4, 1)] },
    Technique { command: "d+4", steps: &[(5, 0, 1), (2, 8, 1)] },
    Technique { command: "1+3", steps: &[(5, 0, 1), (5, 5, 3)] },
    Technique { command: "2+4", steps: &[(5, 0, 1), (5, 10, 3)] },
    Technique { command: "d+1", steps: &[(5, 0, 1), (2, 1, 1)] },
    Technique { command: "d/b+2", steps: &[(5, 0, 1), (1, 2, 1)] },
    Technique { command: "4", steps: &[(5, 0, 1), (5, 8, 1)] },
    Technique { command: "2", steps: &[(5, 0, 1), (5, 2, 1)] },
    Technique { command: "1", steps: &[(5, 0, 1), (5, 1, 1)] },
];

const BR3: &[Technique] = &[
    Technique { command: "P", steps: &[(5, 0, 2), (5, 1, 2)] },
    Technique { command: "K", steps: &[(5, 0, 2), (5, 2, 2)] },
    Technique { command: "2K", steps: &[(2, 0, 2), (2, 2, 2)] },
    Technique { command: "6K", steps: &[(6, 0, 2), (6, 2, 2)] },
    Technique { command: "6P", steps: &[(6, 0, 2), (6, 1, 2)] },
    Technique { command: "2P", steps: &[(2, 0, 2), (2, 1, 2)] },
    Technique { command: "P+K", steps: &[(5, 0, 2), (5, 3, 2)] },
];

pub const AKIRA: &[Technique] = &[
    Technique { command: "214P", steps: &[(5, 0, 4), (2, 0, 2), (1, 0, 2), (4, 0, 2), (4, 1, 3)] },
    Technique { command: "46P", steps: &[(5, 0, 4), (4, 0, 2), (6, 0, 2), (6, 1, 3)] },
    Technique { command: "2K", steps: &[(5, 0, 4), (2, 0, 2), (2, 2, 3)] },
    Technique { command: "K+G", steps: &[(5, 0, 6), (5, 6, 3)] },
    Technique { command: "43P", steps: &[(5, 0, 4), (4, 0, 2), (3, 0, 2), (3, 1, 3)] },
    Technique { command: "P+G", steps: &[(5, 0, 4), (5, 5, 3)] },
    Technique { command: "P,P", steps: &[(5, 0, 6), (5, 1, 3), (5, 0, 12), (5, 1, 3)] },
];

pub const JIN: &[Technique] = &[
    Technique { command: "f,n,d,d/f+2", steps: &[(5, 0, 4), (6, 0, 2), (5, 0, 2), (2, 0, 2), (3, 2, 1)] },
    Technique { command: "d/f+1", steps: &[(5, 0, 4), (3, 1, 1)] },
    Technique { command: "d+4", steps: &[(5, 0, 4), (2, 8, 1)] },
    Technique { command: "b+2,1", steps: &[(5, 0, 4), (4, 2, 1), (5, 0, 12), (5, 1, 1)] },
    Technique { command: "u/f+4", steps: &[(5, 0, 4), (9, 8, 1)] },
    Technique { command: "1+3", steps: &[(5, 0, 4), (5, 5, 3)] },
    Technique { command: "1,2,3", steps: &[(5, 0, 4), (5, 1, 1), (5, 0, 9), (5, 2, 1), (5, 0, 9), (5, 4, 1)] },
];

pub const JACKY: &[Technique] = &[
    Technique { command: "6P", steps: &[(5, 0, 4), (6, 0, 2), (6, 1, 3)] },
    Technique { command: "4K", steps: &[(5, 0, 4), (4, 0, 2), (4, 2, 3)] },
    Technique { command: "2K", steps: &[(5, 0, 4), (2, 0, 2), (2, 2, 3)] },
    Technique { command: "K+G", steps: &[(5, 0, 6), (5, 6, 3)] },
    Technique { command: "6P+K", steps: &[(5, 0, 4), (6, 0, 2), (6, 3, 3)] },
    Technique { command: "P+G", steps: &[(5, 0, 4), (5, 5, 3)] },
    Technique { command: "P,P,K", steps: &[(5, 0, 6), (5, 1, 3), (5, 0, 12), (5, 1, 3), (5, 0, 12), (5, 2, 3)] },
];

pub const HWOARANG: &[Technique] = &[
    Technique { command: "2+4", steps: &[(5, 0, 4), (5, 10, 3)] },
    Technique { command: "d/f+2", steps: &[(5, 0, 4), (3, 2, 1)] },
    // T4 command-list demos: Machine Gun Kicks, Blizzard Kicks, Smash Low Right.
    Technique { command: "3,3,3,3", steps: &[(5, 0, 4), (5, 4, 4), (5, 0, 6), (5, 4, 5), (5, 0, 12), (5, 4, 4), (5, 0, 17), (5, 4, 4)] },
    Technique { command: "4,4,4,3", steps: &[(5, 0, 4), (5, 8, 4), (5, 0, 5), (5, 8, 5), (5, 0, 12), (5, 8, 5), (5, 0, 15), (5, 4, 5)] },
    Technique { command: "d+3,4", steps: &[(5, 0, 4), (2, 0, 1), (2, 4, 3), (2, 0, 2), (5, 0, 7), (5, 8, 3)] },
    Technique { command: "f+4", steps: &[(5, 0, 4), (6, 8, 1)] },
    Technique { command: "d+4", steps: &[(5, 0, 4), (2, 8, 1)] },
    Technique { command: "u/f+4", steps: &[(5, 0, 4), (9, 8, 1)] },
    Technique { command: "1,2", steps: &[(5, 0, 4), (5, 1, 1), (5, 0, 8), (5, 2, 1)] },
];
pub const NINA: &[Technique] = &[
    Technique { command: "2+4", steps: &[(5, 0, 4), (5, 10, 3)] },
    Technique { command: "d/f+2", steps: &[(5, 0, 4), (3, 2, 1)] },
    Technique { command: "f+1+2", steps: &[(5, 0, 4), (6, 3, 1)] },
    Technique { command: "d+4", steps: &[(5, 0, 4), (2, 8, 1)] },
    Technique { command: "b+4", steps: &[(5, 0, 4), (4, 8, 1)] },
    Technique { command: "u/f+4", steps: &[(5, 0, 4), (9, 8, 1)] },
    Technique { command: "1,2", steps: &[(5, 0, 4), (5, 1, 1), (5, 0, 8), (5, 2, 1)] },
];
pub const SARAH: &[Technique] = &[
    Technique { command: "6P", steps: &[(5, 0, 4), (6, 0, 2), (6, 1, 3)] },
    Technique { command: "P+K", steps: &[(5, 0, 4), (5, 3, 3)] },
    Technique { command: "4K", steps: &[(5, 0, 4), (4, 0, 2), (4, 2, 3)] },
    Technique { command: "2K", steps: &[(5, 0, 4), (2, 0, 2), (2, 2, 3)] },
    Technique { command: "K+G", steps: &[(5, 0, 4), (5, 6, 3)] },
    Technique { command: "P+G", steps: &[(5, 0, 4), (5, 5, 3)] },
    Technique { command: "P,P,K", steps: &[(5, 0, 4), (5, 1, 3), (5, 0, 12), (5, 1, 3), (5, 0, 12), (5, 2, 3)] },
];

pub const GOH: &[Technique] = &[
    Technique { command: "P+G", steps: &[(5, 0, 4), (5, 5, 3)] },
    Technique { command: "6P", steps: &[(5, 0, 4), (6, 0, 2), (6, 1, 3)] },
    Technique { command: "3P", steps: &[(5, 0, 4), (3, 0, 2), (3, 1, 3)] },
    Technique { command: "4P", steps: &[(5, 0, 4), (4, 0, 2), (4, 1, 3)] },
    Technique { command: "2K", steps: &[(5, 0, 4), (2, 0, 2), (2, 2, 3)] },
    Technique { command: "6K", steps: &[(5, 0, 4), (6, 0, 2), (6, 2, 3)] },
    Technique { command: "4P+G", steps: &[(5, 0, 4), (4, 5, 3)] },
    Technique { command: "3P+G", steps: &[(5, 0, 4), (3, 5, 3)] },
    Technique { command: "P,P", steps: &[(5, 0, 4), (5, 1, 3), (5, 0, 12), (5, 1, 3)] },
];

/// DOA2: P / K / G (FREE); throws are FREE+P, holds back + FREE (7 high, 4 mid, 1 low).
pub const KASUMI: &[Technique] = &[
    Technique { command: "P,P,P,K", steps: &[(5, 0, 4), (5, 1, 2), (5, 0, 8), (5, 1, 2), (5, 0, 8), (5, 1, 2), (5, 0, 8), (5, 2, 2)] },
    Technique { command: "6P", steps: &[(5, 0, 4), (6, 0, 2), (6, 1, 2)] },
    Technique { command: "2K", steps: &[(5, 0, 4), (2, 0, 2), (2, 2, 2)] },
    Technique { command: "6K", steps: &[(5, 0, 4), (6, 0, 2), (6, 2, 2)] },
    Technique { command: "K", steps: &[(5, 0, 4), (5, 2, 2)] },
    Technique { command: "P+G", steps: &[(5, 0, 4), (5, 5, 2)] },
    Technique { command: "P,P", steps: &[(5, 0, 4), (5, 1, 2), (5, 0, 8), (5, 1, 2)] },
];

const TEKKEN_BASIC: &[Technique] =
    &[Technique { command: "1", steps: &[(5, 0, 4), (5, 1, 1)] }, Technique { command: "4", steps: &[(5, 0, 4), (5, 8, 1)] }, Technique { command: "d+4", steps: &[(5, 0, 4), (2, 8, 1)] }];
const VF_BASIC: &[Technique] =
    &[Technique { command: "P", steps: &[(5, 0, 4), (5, 1, 3)] }, Technique { command: "K", steps: &[(5, 0, 4), (5, 2, 3)] }, Technique { command: "2K", steps: &[(5, 0, 4), (2, 0, 2), (2, 2, 3)] }];

/// Opponent observations are delayed by ten 60 Hz frames. The policy never
/// reads the opponent's pad, future animation frames or pending commands.
const REACTION_FRAMES: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Balanced,
    Grappler,
    Kicker,
    Yoshimitsu,
}

#[derive(Clone, Copy, Debug, Default)]
struct Observation {
    gap: f32,
    attacking: bool,
    low: bool,
    guarding: bool,
    crouching: bool,
    airborne: bool,
    down: bool,
    back: bool,
    blocked: bool,
    hit: bool,
    beast: bool,
    guarded: bool,
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Decisions {
    pub attacks: u32,
    pub guards: u32,
    pub punishes: u32,
    pub followups: u32,
    pub throws: u32,
    pub lows: u32,
    pub turns: u32,
    pub retreats: u32,
    pub kick_strings: u32,
    pub holds: u32,
    pub tag_inputs: u32,
}

struct Driver {
    pending: Option<(usize, u32)>,
    approach: Option<(usize, u32)>,
    wait: u32,
    history: std::collections::VecDeque<Observation>,
    previous: Observation,
    guard: u32,
    guard_low: bool,
    hold: bool,
    turn_input: u32,
    was_ready: bool,
    uses: Vec<u32>,
    punish: u32,
    guarding_seen: u32,
    pressure: u32,
    confirm: u32,
    recent: [Option<usize>; 3],
    rng: u32,
    stats: Decisions,
}

impl Driver {
    fn new(seed: u32) -> Self {
        Self {
            pending: None,
            approach: None,
            wait: 0,
            history: Default::default(),
            previous: Default::default(),
            guard: 0,
            guard_low: false,
            hold: false,
            turn_input: 0,
            was_ready: false,
            uses: Vec::new(),
            punish: 0,
            guarding_seen: 0,
            pressure: 0,
            confirm: 0,
            recent: [None; 3],
            rng: seed,
            stats: Default::default(),
        }
    }

    fn random(&mut self, limit: u32) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng % limit
    }

    fn reset(&mut self) {
        self.pending = None;
        self.approach = None;
        self.wait = 0;
        self.history.clear();
        self.previous = Default::default();
        self.guard = 0;
        self.turn_input = 0;
        self.was_ready = false;
        self.punish = 0;
        self.guarding_seen = 0;
        self.pressure = 0;
        self.confirm = 0;
    }

    fn observe(&mut self, now: Observation) -> Option<Observation> {
        self.history.push_back(now);
        if self.history.len() <= REACTION_FRAMES {
            return None;
        }
        self.history.pop_front()
    }

    // Tag moveset 4, moves.json indices and cancels.json input windows.
    // Check the actual move and its own frame, so a whiff or interruption
    // cannot start a queued finisher in neutral. Some(neutral) releases
    // the previous button between taps. None defers to the native Tag AI.
    fn yoshimitsu_chain(&mut self, motion: usize, frame: u32, seen: Observation, right: bool) -> Option<Pad> {
        let (at, range) = match motion {
            806 | 841 => (4, 1.48),
            911 | 1020 | 1375 | 2346 => (7, 1.75),
            2436 | 2437 | 2347 | 2367 | 2378 => (6, 1.75),
            _ => return None,
        };
        if frame != at || seen.down || seen.gap > range || (matches!(motion, 2437 | 2378 | 2367) && (seen.attacking || self.pressure > 0)) {
            return Some(Pad::default());
        }
        let pressure = seen.guarding || self.pressure > 0;
        let roll = self.random(100);
        let (dir, buttons) = match motion {
            806 => (5, 2),                          // 1,2
            841 if pressure || roll < 50 => (2, 4), // 2,d+3 against standing guard
            841 => (5, 4),
            911 | 1020 => (5, 8),
            1375 | 2367 => (1, 2),
            2346 if roll < 60 || seen.crouching => (5, 1), // d/f+1,1,1 or d/f+1,2,d/b+2
            2346 => (5, 2),
            2347 | 2436 => (5, 1),
            2437 => (5, 8),              // 1,2,1,4
            2378 if roll < 55 => (5, 8), // 4,4,4 or 4,4,2
            2378 => (5, 2),
            _ => return None,
        };
        self.stats.followups += 1;
        self.stats.kick_strings += u32::from(matches!(motion, 911 | 1020));
        self.stats.lows += u32::from(dir == 2);
        Some(pads(dir, buttons, right).0)
    }

    fn yoshimitsu_weight(&self, t: &Technique, seen: Observation) -> u32 {
        let cmd = t.command;
        // The downward arc reaches a deep crouch where a level mid
        // can pass over the head. Avoid the long startup in neutral.
        if cmd == "u+2" {
            return if seen.crouching && !seen.attacking && !seen.airborne { 80 } else { 0 };
        }
        if cmd == "qcf+1" {
            // Motion 2350 travels past a close target before it is active.
            return if seen.gap >= 2.85 && !seen.airborne && !seen.down { 20 } else { 0 };
        }
        let mid = matches!(cmd, "d/f+1" | "d/f+2" | "d/f+4" | "u/f+4");
        let quick = matches!(cmd, "1" | "2" | "d/f+1");
        if seen.airborne {
            return if quick { 24 } else { 0 };
        }
        if seen.attacking && !seen.crouching {
            return match cmd {
                "d+1" | "1" => 54,
                "d/f+4" | "d/f+2" | "2" => 24,
                _ => 0,
            };
        }
        if seen.crouching {
            return if mid { 28 } else { 0 };
        }
        if seen.guarding || self.guarding_seen > 20 || self.pressure > 0 {
            return if t.grab() {
                36
            } else if t.low() {
                29
            } else if cmd == "2" {
                46
            } else {
                3
            };
        }
        if seen.back && t.grab() {
            return 38;
        }
        if self.confirm > 0 {
            return match cmd {
                "1" | "2" | "d/f+1" | "d/f+4" | "f+4" => 28,
                "f+3" | "u/f+4" => 18,
                _ => 0,
            };
        }
        if self.punish > 0 {
            return match cmd {
                "d/f+1" | "d/f+4" | "d/b+2" => 20,
                "2" => 76,
                "1" | "d+1" | "d+4" => 27,
                "d/f+2" | "u/f+4" | "f+4" => 14,
                _ => 3,
            };
        }
        // Alternate fast starters, lows and mids as the gap closes.
        match cmd {
            "2" | "d+4" => 56,
            "d/f+4" | "d/b+2" => 24,
            "1" | "d/f+1" | "f+4" => 22,
            "f+3" | "u/f+4" if seen.gap > 1.35 => 24,
            _ if t.grab() => 5,
            _ => 12,
        }
    }

    fn standard_weight(&self, t: &Technique, seen: Observation, style: Style, fast: bool) -> u32 {
        let grab = t.grab();
        let mut weight = match style {
            Style::Grappler if grab => 32,
            Style::Kicker if t.kick_string() => 36,
            Style::Kicker if grab => 4,
            _ => 12,
        };
        if seen.airborne {
            weight = if fast { 100 } else { 0 };
        } else if self.punish > 0 {
            weight = if fast {
                45
            } else if grab {
                if style == Style::Grappler && (seen.blocked || seen.back) {
                    24
                } else {
                    0
                }
            } else if style == Style::Kicker && t.kick_string() {
                30
            } else {
                12
            };
        } else if seen.back {
            weight += if grab {
                35
            } else if fast {
                25
            } else {
                0
            };
        } else if seen.guarding || self.guarding_seen > 20 {
            weight += if grab {
                48
            } else if t.low() {
                30
            } else {
                0
            };
        } else if seen.crouching {
            weight = if grab || t.low() || fast { 0 } else { 30 };
        }
        weight
    }

    fn choose(&mut self, profile: &[Technique], seen: Observation, vf: bool, style: Style) -> Option<usize> {
        self.uses.resize(profile.len(), 0);
        let weights: Vec<u32> = profile
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let grab = t.grab();
                if seen.gap > t.distance(vf, style) || (grab && (seen.crouching || seen.airborne || seen.down)) {
                    return 0;
                }
                let mut weight = if style == Style::Yoshimitsu { self.yoshimitsu_weight(t, seen) } else { self.standard_weight(t, seen, style, i == profile.len() - 1) };
                weight = weight * 4 / (1 + self.uses[i].min(3));
                if self.recent[0] == Some(i) {
                    weight /= 5;
                } else if self.recent.contains(&Some(i)) {
                    weight /= 2;
                }
                weight
            })
            .collect();
        let total: u32 = weights.iter().sum();
        if total == 0 {
            return None;
        }
        let mut roll = self.random(total);
        for (i, weight) in weights.into_iter().enumerate() {
            if roll < weight {
                return Some(i);
            }
            roll -= weight;
        }
        None
    }
}

impl Technique {
    fn distance(&self, vf: bool, style: Style) -> f32 {
        if style == Style::Yoshimitsu {
            return match self.command {
                "u+2" => 1.5,
                "qcf+1" => 3.65,
                "f+3" | "f+4" | "u/f+4" => 1.75,
                "d/f+1" | "d/f+2" | "d/f+4" => 1.55,
                "1+3" | "2+4" => 1.10,
                _ => 1.24,
            };
        }
        self.reach(vf)
    }
    fn grab(&self) -> bool {
        matches!(self.command, "1+3" | "2+4" | "P+G" | "4P+G" | "3P+G")
    }
    fn low(&self) -> bool {
        matches!(self.command, "d/b+3" | "d+4" | "d+3,4" | "2K")
    }
    fn kick_string(&self) -> bool {
        matches!(self.command, "3,3,3,3" | "4,4,4,3" | "d+3,4")
    }
    fn reach(&self, vf: bool) -> f32 {
        // Conservative approach distances, not altered hitboxes. Actual reach
        // and whether the command connects remain entirely native.
        if self.grab() {
            if vf {
                1.08
            } else {
                1.1
            }
        } else if self.low() {
            1.15
        } else if matches!(self.command, "f+4" | "6K" | "4K" | "qcf+2" | "u/f+4") {
            1.5
        } else {
            1.25
        }
    }
}

/// Tekken Tag can select follow-ups from the current move's own command
/// list. The BR3 opponent has no Tekken move record, so spacing, guard
/// pressure and the opening command still use the crossover observations.
struct TagCpu {
    data: Arc<AiData>,
    ai: Ai,
    rng: AiRng,
}

impl TagCpu {
    fn step(&mut self, game: &Match, i: usize) -> Pad {
        let Fighter::Tekken(_, g) = &game.fighters[i] else { return Pad::default() };
        let f = &g.fight;
        let other = &game.views[1 - i];
        // Slot one is crossover_step's inert look target. It supplies the
        // guest's root and facing without advancing a second Tekken fight.
        let sight = Sight {
            gd: &f.data,
            me: f.fighters[0].seen(),
            op: &f.fighters[1],
            facing_right: (other.position - game.views[i].position).dot(game.screen_right) > 0.,
            opp_chest: if let Fighter::BloodyRoar(b) = &game.fighters[1 - i] { (b.effect_joints()[3].y - other.position.y) * 1000. } else { 1425. },
            ball: None,
            force: None,
            melee: false,
            partner: None,
        };
        let mut pad = self.ai.think(&self.data, &mut self.rng, &sight);
        pad.buttons &= 0xf;
        pad
    }
}

pub struct Sparring {
    drivers: [Driver; 2],
    tag: Option<TagCpu>,
}

impl Default for Sparring {
    fn default() -> Self {
        Self { drivers: [Driver::new(0x713ac942), Driver::new(0xc29b0637)], tag: None }
    }
}

impl Sparring {
    /// `hardest`: a match of CPUs alone, the Tag CPU at its table's last difficulty and level (else 2 and 7).
    pub fn enable_tag_followups(&mut self, data: Arc<AiData>, seed: u32, hardest: bool) {
        let rng = data.rng(0x2545_F491, seed);
        if rng.low {
            let (difficulty, level) = if hardest { data.hardest() } else { (2, 7) };
            self.tag = Some(TagCpu { data, ai: Ai::new(difficulty, level, 0), rng });
        }
    }

    pub fn decisions(&self) -> [Decisions; 2] {
        self.drivers.each_ref().map(|d| d.stats)
    }

    pub fn step(&mut self, game: &Match) -> (Pad, Buttons) {
        self.step_enabled(game, [true; 2])
    }

    /// A human or scripted seat should not accumulate CPU actions
    /// or leave a half-entered command for a later hand-off.
    pub fn step_enabled(&mut self, game: &Match, enabled: [bool; 2]) -> (Pad, Buttons) {
        let [first, second] = self.pads(game, enabled);
        (first, actions(second))
    }
    pub fn pads(&mut self, game: &Match, enabled: [bool; 2]) -> [Pad; 2] {
        let tag_seat = game.seat(Title::Ttt);
        if (game.phase != Phase::Fight || !tag_seat.is_some_and(|i| enabled[i]))
            && let Some(tag) = &mut self.tag
        {
            tag.ai.new_round();
        }
        if game.phase != Phase::Fight || game.grappling().is_some() {
            for d in &mut self.drivers {
                d.reset();
            }
            return Default::default();
        }
        let tag = tag_seat.filter(|&i| enabled[i]).and_then(|i| self.tag.as_mut().map(|cpu| cpu.step(game, i)));
        let profiles = game.fighters.each_ref().map(|f| match f {
            Fighter::Tekken(_, t) => match t.fight.fighters[0].moveset.moveset_id {
                Some(0) => PAUL,
                Some(4) => YOSHIMITSU,
                Some(9) => JIN,
                _ => TEKKEN_BASIC,
            },
            Fighter::Tekken4(t) => match t.lists[0].character {
                6 => HWOARANG,
                5 => NINA,
                _ => TEKKEN_BASIC,
            },
            Fighter::Virtua(v) => match v.setup.fighters[0].dir.as_str() {
                "AKI" => AKIRA,
                "JAK" => JACKY,
                "SAR" => SARAH,
                "JDK" => GOH,
                _ => VF_BASIC,
            },
            Fighter::Doa(..) => KASUMI,
            Fighter::Soul(_) | Fighter::Tobal(_) | Fighter::Soul1(_) | Fighter::Psx(_) | Fighter::BloodyRoar(_) => BR3,
        });
        let styles = game.fighters.each_ref().map(|f| match f {
            Fighter::Tekken4(t) if t.lists[0].character == 6 => Style::Kicker,
            Fighter::Tekken(_, t) if t.fight.fighters[0].moveset.moveset_id == Some(4) => Style::Yoshimitsu,
            Fighter::Virtua(v) if v.setup.fighters[0].dir == "JDK" => Style::Grappler,
            _ => Style::Balanced,
        });
        let mut out = [Pad::default(); 2];
        for (k, d) in self.drivers.iter_mut().enumerate() {
            if !enabled[k] {
                d.reset();
                continue;
            }
            // a T4 seat with its own CPU (T4Fight::set_cpu) is not this exhibition's
            let controller = &game.fighters[k];
            let tekken = controller.tekken_buttons();
            if matches!(controller,Fighter::Tekken4(t) if t.fight.cpu.is_some()) {
                continue;
            }
            let yoshi = styles[k] == Style::Yoshimitsu;
            let (me, other) = (&game.views[k], &game.views[1 - k]);
            let toward = (other.position - me.position).with_y(0.0);
            let right = toward.dot(game.screen_right) > 0.0;
            let seen = d.observe(Observation {
                gap: toward.length(),
                guarded: game.hits.iter().any(|h| h.attacker == k && h.blocked),
                beast: matches!(&game.fighters[1-k],Fighter::BloodyRoar(b) if b.beast()),
                attacking: other.attacking,
                low: other.attack.as_ref().is_some_and(|a| matches!(a.level, kumite_sim::crossover::Level::Low | kumite_sim::crossover::Level::SpecialLow)),
                guarding: other.guard,
                crouching: other.crouch,
                airborne: other.air,
                down: other.down,
                back: other.forward.dot(-toward) < 0.0,
                blocked: game.hits.iter().any(|h| h.attacker == 1 - k && h.blocked),
                hit: game.hits.iter().any(|h| h.attacker == k && !h.blocked),
            });
            d.wait = d.wait.saturating_sub(1);
            if yoshi {
                // Read the outcome of our last exchange even during recovery.
                d.pressure = if seen.is_some_and(|s| s.guarded) { 52 } else { d.pressure.saturating_sub(1) };
                d.confirm = if seen.is_some_and(|s| s.hit && !s.down) { 44 } else { d.confirm.saturating_sub(1) };
            }
            d.guard = d.guard.saturating_sub(1);
            d.punish = d.punish.saturating_sub(1);
            let struck = game.hits.iter().any(|h| h.attacker == 1 - k);
            let stunned = match controller {
                Fighter::Tekken(_, t) => t.fight.fighters[0].stun_timer > 0,
                Fighter::Tekken4(t) => t.fight.p[0].struck_now(),
                Fighter::Soul(b) => !b.free(),
                Fighter::Tobal(b) => !b.free(),
                Fighter::Soul1(b) => !b.free(),
                Fighter::Psx(b) => b.sim.fighters[0].o_c2 > 0,
                Fighter::BloodyRoar(b) => b.stunned(),
                Fighter::Doa(x, _) => (8..=0xD).contains(&x.f.sides[0].state),
                Fighter::Virtua(v) => matches!(v.fight.f[0].state, State::Hitstun | State::Blockstun | State::Rising),
            };
            if me.down || (me.air && !me.attacking) || struck || stunned {
                d.was_ready = false;
                d.pending = None;
                d.approach = None;
                d.wait = if yoshi { 0 } else { d.wait.max(8) };
                if yoshi && struck {
                    d.confirm = 0;
                    d.pressure = 0;
                }
                if me.down {
                    if tekken {
                        out[k] = pads(8, 0, right).0;
                    } else {
                        out[k] = action_pad(pads(5, 4, right).1);
                    }
                }
                continue;
            }
            let Some(seen) = seen else { continue };
            if (d.previous.attacking && !seen.attacking && !seen.down) || seen.blocked {
                // A visible whiff or blocked strike is an opportunity, not a
                // guarantee: the native recovery/cancel windows still decide.
                d.punish = 18;
            }
            if yoshi && (seen.blocked || (d.previous.attacking && !seen.attacking) || seen.hit || seen.guarded) {
                d.guard = 0;
                d.wait = 0;
                d.approach = None;
            }
            if seen.hit && seen.airborne {
                d.wait = 0;
            }
            if styles[k] == Style::Grappler && seen.blocked && !seen.crouching {
                // Step in after a visible standing block, instead of spending
                // the entire punish opportunity holding guard at kick range.
                d.guard = d.guard.min(4);
                d.wait = d.wait.min(4);
            }
            d.guarding_seen = if seen.guarding { (d.guarding_seen + 1).min(120) } else { d.guarding_seen.saturating_sub(2) };
            let threat = seen.attacking && !d.previous.attacking;
            let closing = d.previous.gap - seen.gap;
            d.previous = seen;
            let ready = match controller {
                Fighter::Tekken(_, t) => t.fight.fighters[0].current_move(&t.fight.data).damage == 0,
                Fighter::Tekken4(t) => t.fight.p[0].crossover_ready(&t.lists[0]),
                Fighter::Soul(b) => b.free(),
                Fighter::Tobal(b) => b.free(),
                Fighter::Soul1(b) => b.free(),
                Fighter::Psx(b) => b.sim.fighters[0].o_c2 <= 0,
                Fighter::BloodyRoar(b) => b.free(),
                Fighter::Doa(x, _) => x.f.sides[0].state <= 1,
                Fighter::Virtua(v) => v.fight.f[0].state.free(),
            };
            let guard_chance = match (yoshi, seen.beast) {
                (true, true) => 96,
                (true, false) => 90,
                _ => 78,
            };
            if d.pending.is_none() && ready && seen.attacking && (threat || !d.was_ready) && seen.gap < 1.8 && d.random(100) < guard_chance {
                d.approach = None;
                d.guard = if yoshi { 11 + d.random(5) } else { 16 + d.random(10) };
                d.guard_low = seen.low;
                d.stats.guards += 1;
                d.hold = controller.title() == Title::Doa2 && d.random(100) < 45;
            }
            d.was_ready = ready;
            if d.guard > 0 && seen.low {
                d.guard_low = true;
            }
            // VF4's converted forward-tap sequence selects VFX_TA_DTURN when
            // back-facing. Guard alone intentionally preserves a rear stance.
            let turn = ready && me.forward.dot(toward.normalize_or_zero()) < 0.25;
            let retreat_to = me.position - toward.normalize_or_zero() * 0.7;
            let retreat_safe = game.vf().and_then(|v| v.setup.stage.ring).is_none_or(|[x0, x1, z0, z1]| retreat_to.x > x0 && retreat_to.x < x1 && retreat_to.z > z0 && retreat_to.z < z1)
                && game.walls.as_ref().is_none_or(|walls| !walls.blocked(retreat_to * 1000.0))
                && game.cage_position(retreat_to).distance_squared(retreat_to) < 1e-8;
            let chain = if let Fighter::Tekken(Title::Ttt, t) = controller
                && yoshi
                && !ready
                && d.pending.is_none()
            {
                let f = &t.fight.fighters[0];
                d.yoshimitsu_chain(f.current_move(&t.fight.data).index, f.frame, seen, right)
            } else {
                None
            };
            let input = if let Some((index, frame)) = d.pending {
                let t = &profiles[k][index];
                d.pending = (frame + 1 < t.frames()).then_some((index, frame + 1));
                t.input(frame, right)
            } else if turn {
                d.stats.turns += 1;
                let direction = if tekken {
                    4
                } else if d.turn_input % 8 < 2 {
                    // VF4 reads forward in the body's current facing. A
                    // rear-facing fighter taps away from the opponent to
                    // enter the native turn, otherwise it back-dashes.
                    if matches!(controller,Fighter::Virtua(v) if v.fight.f[0].back_turned) {
                        4
                    } else {
                        6
                    }
                } else {
                    5
                };
                d.turn_input += 1;
                pads(direction, 0, right)
            } else if d.guard > 0 && ready && std::mem::take(&mut d.hold) {
                d.stats.holds += 1;
                // the hold's first frame: back (low: down-back, else up-back) with FREE
                pads(if d.guard_low { 1 } else { 7 }, 4, right)
            } else if d.guard > 0 && ready {
                pads(
                    if d.guard_low {
                        if tekken {
                            1
                        } else {
                            2
                        }
                    } else if tekken {
                        4
                    } else {
                        5
                    },
                    if !tekken { 4 } else { 0 },
                    right,
                )
            } else if let Some(pad) = chain {
                (pad, Buttons::default())
            } else if let Some(pad) = tag.filter(|p| tag_seat == Some(k) && !ready && *p != Pad::default()) {
                d.stats.tag_inputs += 1;
                (pad, Buttons::default())
            } else if !ready {
                pads(5, 0, right)
            } else if seen.down {
                // Close for wake-up pressure, but do not throw or jab a lying body.
                let wake_range = if yoshi { 0.92 } else { 1.25 };
                pads(if seen.gap > wake_range { 6 } else { 5 }, 0, right)
            } else if d.wait == 0 {
                // Choose the intended technique before closing distance. Always
                // selecting only currently reachable moves degenerates into the
                // longest-range attack repeating while the other CPU approaches.
                if d.approach.is_some_and(|(i, age)| {
                    let t = &profiles[k][i];
                    age >= 75 || (yoshi && seen.crouching && t.low()) || (t.grab() && (seen.crouching || seen.airborne)) || (yoshi && t.command == "qcf+1" && seen.gap < 2.85)
                }) {
                    d.approach = None;
                }
                if d.approach.is_none() {
                    let gap = if yoshi && seen.gap >= 2.85 && closing < 0.018 && !seen.airborne {
                        seen.gap.min(3.65)
                    } else if yoshi && !seen.guarding && d.pressure == 0 {
                        seen.gap.min(1.24)
                    } else {
                        seen.gap.min(0.85)
                    };
                    // A BR3 driver cannot request another change with an empty gauge.
                    let profile = if matches!(controller,Fighter::BloodyRoar(b) if !b.can_transform()) { &BR3[..BR3.len() - 1] } else { profiles[k] };
                    d.approach = d.choose(profile, Observation { gap, ..seen }, !tekken, styles[k]).map(|i| (i, 0));
                }
                if let Some((index, age)) = d.approach {
                    d.approach = Some((index, age + 1));
                    let t = &profiles[k][index];
                    if seen.gap > t.distance(!tekken, styles[k]) {
                        if tekken {
                            // A single release between forward taps starts the native dash.
                            let dash = yoshi && age == 2 && seen.gap > 1.85 && !seen.attacking;
                            out[k] = pads(if dash { 5 } else { 6 }, 0, right).0;
                        } else {
                            out[k] = action_pad(pads(6, 0, right).1);
                        }
                        continue;
                    }
                    d.approach = None;
                    let t = &profiles[k][index];
                    d.pending = Some((index, 1));
                    d.wait = t.frames() + if yoshi { 2 } else { 12 + d.random(15) };
                    d.stats.attacks += 1;
                    d.uses[index] += 1;
                    d.stats.throws += u32::from(t.grab());
                    d.stats.lows += u32::from(t.low());
                    d.stats.kick_strings += u32::from(t.kick_string());
                    d.stats.punishes += u32::from(d.punish > 0);
                    d.stats.followups += u32::from(seen.airborne || d.confirm > 0);
                    d.confirm = 0;
                    d.pressure = 0;
                    d.recent.rotate_right(1);
                    d.recent[0] = Some(index);
                    log::debug!("crossover P{} command {}", k + 1, t.command);
                    t.input(0, right)
                } else {
                    pads(6, 0, right)
                }
            } else if seen.gap > 1.25 && !seen.attacking {
                pads(6, 0, right)
            } else if styles[k] != Style::Grappler && seen.gap < 1.05 && d.wait > 12 && !seen.airborne && retreat_safe {
                d.stats.retreats += 1;
                // (DOA2's back + FREE is a hold, not a guarded retreat)
                pads(4, if !tekken && controller.title() != Title::Doa2 { 4 } else { 0 }, right)
            } else {
                pads(5, 0, right)
            };
            if tekken {
                out[k] = input.0;
            } else {
                out[k] = action_pad(input.1);
            }
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn observations_wait_ten_frames_and_clear_between_rounds() {
        let mut d = Driver::new(1);
        for _ in 0..REACTION_FRAMES {
            assert!(d.observe(Observation::default()).is_none());
        }
        assert!(!d.observe(Observation { attacking: true, ..Default::default() }).unwrap().attacking);
        for _ in 1..REACTION_FRAMES {
            assert!(!d.observe(Observation::default()).unwrap().attacking);
        }
        assert!(d.observe(Observation::default()).unwrap().attacking);
        d.reset();
        assert!(d.observe(Observation::default()).is_none());
    }

    #[test]
    fn selection_respects_range_posture_and_varies_guard_pressure() {
        let mut d = Driver::new(17);
        assert!(d.choose(GOH, Observation { gap: 3.0, ..Default::default() }, true, Style::Grappler).is_none());
        let mut choices = vec![0; GOH.len()];
        for _ in 0..500 {
            let i = d.choose(GOH, Observation { gap: 0.8, guarding: true, ..Default::default() }, true, Style::Grappler).unwrap();
            choices[i] += 1;
        }
        assert!(choices[0] > choices[1] * 2, "use throws against sustained standing guard: {choices:?}");
        assert!(choices.iter().all(|n| *n > 0));
        for _ in 0..100 {
            let i = d.choose(GOH, Observation { gap: 0.8, crouching: true, ..Default::default() }, true, Style::Grappler).unwrap();
            assert!(!GOH[i].grab() && !GOH[i].low());
            let i = d.choose(GOH, Observation { gap: 0.8, airborne: true, ..Default::default() }, true, Style::Grappler).unwrap();
            assert_eq!(GOH[i].command, "P,P");
        }
    }

    #[test]
    fn yoshimitsu_uses_range_and_opponent_habits() {
        let mut driver = Driver::new(23);
        let choose = |d: &mut Driver, seen| {
            let index = d.choose(YOSHIMITSU, seen, false, Style::Yoshimitsu).unwrap();
            &YOSHIMITSU[index]
        };
        let close = Observation { gap: 0.97, ..Default::default() };
        assert_eq!(choose(&mut driver, Observation { gap: 3.2, ..close }).command, "qcf+1");
        assert!(driver.choose(YOSHIMITSU, Observation { gap: 4.5, ..close }, false, Style::Yoshimitsu).is_none());
        let mut pressure = 0;
        for _ in 0..200 {
            let crouch = choose(&mut driver, Observation { crouching: true, ..close });
            assert!(matches!(crouch.command, "u+2" | "d/f+1" | "d/f+2" | "d/f+4" | "u/f+4"));
            let guard = choose(&mut driver, Observation { guarding: true, ..close });
            // The right punch can now branch into d+3 against guard.
            let low_branch = guard.command == "2" && driver.yoshimitsu_chain(841, 4, Observation { guarding: true, ..close }, true) == Some(pads(2, 4, true).0);
            pressure += usize::from(guard.grab() || guard.low() || low_branch);
            assert_ne!(choose(&mut driver, close).command, "qcf+1");
        }
        assert!(pressure > 145);
        driver.confirm = 20;
        for _ in 0..40 {
            let follow = choose(&mut driver, close);
            assert!(!follow.grab() && !follow.low());
        }
        driver.reset();
        assert_eq!((driver.pressure, driver.confirm), (0, 0));
    }

    #[test]
    fn yoshimitsu_branches_only_inside_the_current_moves_window() {
        let mut d = Driver::new(23);
        let close = Observation { gap: 1., ..Default::default() };
        for right in [false, true] {
            let tap = |d: &mut Driver, motion, frame, seen| d.yoshimitsu_chain(motion, frame, seen, right);
            assert_eq!(tap(&mut d, 806, 3, close), Some(Pad::default()));
            assert_eq!(tap(&mut d, 806, 4, close), Some(pads(5, 2, right).0));
            assert_eq!(tap(&mut d, 2436, 6, close), Some(pads(5, 1, right).0));
            assert_eq!(tap(&mut d, 2437, 6, close), Some(pads(5, 8, right).0));
            assert_eq!(tap(&mut d, 2367, 6, close), Some(pads(1, 2, right).0));
            assert_eq!(tap(&mut d, 841, 4, Observation { guarding: true, ..close }), Some(pads(2, 4, right).0));
            let before = d.stats.followups;
            assert_eq!(tap(&mut d, 2378, 6, Observation { attacking: true, ..close }), Some(Pad::default()));
            assert_eq!(tap(&mut d, 2346, 7, Observation { down: true, ..close }), Some(Pad::default()));
            assert_eq!(tap(&mut d, 841, 4, Observation { gap: 2., ..close }), Some(Pad::default()));
            assert_eq!(tap(&mut d, 6, 4, close), None);
            assert_eq!(d.stats.followups, before);
        }
    }

    #[test]
    fn identical_observations_produce_identical_commands() {
        let (mut a, mut b) = (Driver::new(17), Driver::new(17));
        for frame in 0..200 {
            let seen = Observation { gap: 0.8 + (frame % 7) as f32 * 0.1, guarding: frame % 3 == 0, airborne: frame % 11 == 0, ..Default::default() };
            assert_eq!(a.choose(HWOARANG, seen, false, Style::Kicker), b.choose(HWOARANG, seen, false, Style::Kicker));
        }
    }
}
