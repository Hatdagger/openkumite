//! Deterministic exhibition inputs. Commands pass through the native drivers;
//! this never selects a motion, applies damage or bypasses recovery directly.
use super::{Match, Phase};
use kumite_sim::input::Pad;
use kumite_vf4::fight::{Buttons, State};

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
    }

    fn observe(&mut self, now: Observation) -> Option<Observation> {
        self.history.push_back(now);
        if self.history.len() <= REACTION_FRAMES {
            return None;
        }
        self.history.pop_front()
    }

    fn choose(&mut self, profile: &[Technique], seen: Observation, vf: bool, style: Style) -> Option<usize> {
        self.uses.resize(profile.len(), 0);
        let weights: Vec<u32> = profile
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let grab = t.grab();
                if seen.gap > t.reach(vf) || (grab && (seen.crouching || seen.airborne || seen.down)) {
                    return 0;
                }
                let fast = i == profile.len() - 1;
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
    fn grab(&self) -> bool {
        matches!(self.command, "1+3" | "2+4" | "P+G" | "4P+G" | "3P+G")
    }
    fn low(&self) -> bool {
        matches!(self.command, "d+4" | "d+3,4" | "2K")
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

pub struct Sparring {
    drivers: [Driver; 2],
}

impl Default for Sparring {
    fn default() -> Self {
        Self { drivers: [Driver::new(0x713ac942), Driver::new(0xc29b0637)] }
    }
}

impl Sparring {
    pub fn decisions(&self) -> [Decisions; 2] {
        self.drivers.each_ref().map(|d| d.stats)
    }

    pub fn step(&mut self, game: &Match) -> (Pad, Buttons) {
        if game.phase != Phase::Fight || game.grappling().is_some() {
            for d in &mut self.drivers {
                d.reset();
            }
            return Default::default();
        }
        let profiles = [
            if let Some(t4) = &game.t4 {
                match t4.lists[0].character {
                    6 => HWOARANG,
                    5 => NINA,
                    _ => TEKKEN_BASIC,
                }
            } else {
                match game.tekken.fight.fighters[0].moveset.moveset_id {
                    Some(0) => PAUL,
                    Some(9) => JIN,
                    _ => TEKKEN_BASIC,
                }
            },
            match game.setup.fighters[0].dir.as_str() {
                _ if game.doa2.is_some() => KASUMI,
                "AKI" => AKIRA,
                "JAK" => JACKY,
                "SAR" => SARAH,
                "JDK" => GOH,
                _ => VF_BASIC,
            },
        ];
        let mut out = (Pad::default(), Buttons::default());
        let styles = [
            if game.t4.as_ref().is_some_and(|t| t.lists[0].character == 6) { Style::Kicker } else { Style::Balanced },
            if game.setup.fighters[0].dir == "JDK" { Style::Grappler } else { Style::Balanced },
        ];
        for (k, d) in self.drivers.iter_mut().enumerate() {
            // a T4 seat with its own CPU (T4Fight::set_cpu) is not this exhibition's
            if k == 0 && game.t4.as_ref().is_some_and(|t| t.fight.cpu.is_some()) {
                continue;
            }
            let (me, other) = (&game.views[k], &game.views[1 - k]);
            let toward = (other.position - me.position).with_y(0.0);
            let right = toward.dot(game.screen_right) > 0.0;
            let seen = d.observe(Observation {
                gap: toward.length(),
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
            d.guard = d.guard.saturating_sub(1);
            d.punish = d.punish.saturating_sub(1);
            let struck = game.hits.iter().any(|h| h.attacker == 1 - k);
            let stunned = if k == 0 {
                game.t4.as_ref().map_or_else(|| game.tekken.fight.fighters[0].stun_timer > 0, |t| t.fight.p[0].struck_now())
            } else if let Some(x) = &game.doa2 {
                // DOA2 hit / thrown / down / rising (states 8..0xD; 7 is its held guard)
                (8..=0xD).contains(&x.f.sides[0].state)
            } else {
                matches!(game.virtua.f[0].state, State::Hitstun | State::Blockstun | State::Rising)
            };
            if me.down || (me.air && !me.attacking) || struck || stunned {
                d.was_ready = false;
                d.pending = None;
                d.approach = None;
                d.wait = d.wait.max(8);
                if me.down {
                    if k == 0 {
                        out.0 = pads(8, 0, right).0;
                    } else {
                        out.1 = pads(5, 4, right).1;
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
            d.previous = seen;
            let ready = if k == 0 {
                game.t4.as_ref().map_or_else(|| game.tekken.fight.fighters[0].current_move(&game.tekken.fight.data).damage == 0, |t| t.fight.p[0].crossover_ready(&t.lists[0]))
            } else if let Some(x) = &game.doa2 {
                // neutral or stepping (states 0 / 1)
                x.f.sides[0].state <= 1
            } else {
                game.virtua.f[0].state.free()
            };
            if d.pending.is_none() && ready && seen.attacking && (threat || !d.was_ready) && seen.gap < 1.8 && d.random(100) < 78 {
                d.approach = None;
                d.guard = 16 + d.random(10);
                d.guard_low = seen.low;
                d.stats.guards += 1;
                d.hold = k == 1 && game.doa2.is_some() && d.random(100) < 45;
            }
            d.was_ready = ready;
            if d.guard > 0 && seen.low {
                d.guard_low = true;
            }
            // VF4's converted forward-tap sequence selects VFX_TA_DTURN when
            // back-facing. Guard alone intentionally preserves a rear stance.
            let turn = ready && me.forward.dot(toward.normalize_or_zero()) < 0.25;
            let retreat_to = me.position - toward.normalize_or_zero() * 0.7;
            let retreat_safe = game.setup.stage.ring.is_none_or(|[x0, x1, z0, z1]| retreat_to.x > x0 && retreat_to.x < x1 && retreat_to.z > z0 && retreat_to.z < z1)
                && game.walls.as_ref().is_none_or(|walls| !walls.blocked(retreat_to * 1000.0));
            let input = if let Some((index, frame)) = d.pending {
                let t = &profiles[k][index];
                d.pending = (frame + 1 < t.frames()).then_some((index, frame + 1));
                t.input(frame, right)
            } else if turn {
                d.stats.turns += 1;
                let direction = if k == 0 {
                    4
                } else if d.turn_input % 8 < 2 {
                    6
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
                        if k == 0 {
                            1
                        } else {
                            2
                        }
                    } else if k == 0 {
                        4
                    } else {
                        5
                    },
                    if k == 1 { 4 } else { 0 },
                    right,
                )
            } else if !ready {
                pads(5, 0, right)
            } else if seen.down {
                // Close for wake-up pressure, but do not throw or jab a lying body.
                pads(if seen.gap > 1.25 { 6 } else { 5 }, 0, right)
            } else if d.wait == 0 {
                // Choose the intended technique before closing distance. Always
                // selecting only currently reachable moves degenerates into the
                // longest-range attack repeating while the other CPU approaches.
                if d.approach.is_some_and(|(i, age)| age >= 75 || (profiles[k][i].grab() && (seen.crouching || seen.airborne))) {
                    d.approach = None;
                }
                if d.approach.is_none() {
                    d.approach = d.choose(profiles[k], Observation { gap: seen.gap.min(0.85), ..seen }, k == 1, styles[k]).map(|i| (i, 0));
                }
                if let Some((index, age)) = d.approach {
                    d.approach = Some((index, age + 1));
                    let t = &profiles[k][index];
                    if seen.gap > t.reach(k == 1) {
                        if k == 0 {
                            out.0 = pads(6, 0, right).0;
                        } else {
                            out.1 = pads(6, 0, right).1;
                        }
                        continue;
                    }
                    d.approach = None;
                    let t = &profiles[k][index];
                    d.pending = Some((index, 1));
                    d.wait = t.frames() + 12 + d.random(15);
                    d.stats.attacks += 1;
                    d.uses[index] += 1;
                    d.stats.throws += u32::from(t.grab());
                    d.stats.lows += u32::from(t.low());
                    d.stats.kick_strings += u32::from(t.kick_string());
                    d.stats.punishes += u32::from(d.punish > 0);
                    d.stats.followups += u32::from(seen.airborne);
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
                pads(4, if k == 1 && game.doa2.is_none() { 4 } else { 0 }, right)
            } else {
                pads(5, 0, right)
            };
            if k == 0 {
                out.0 = input.0;
            } else {
                out.1 = input.1;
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
    fn identical_observations_produce_identical_commands() {
        let (mut a, mut b) = (Driver::new(17), Driver::new(17));
        for frame in 0..200 {
            let seen = Observation { gap: 0.8 + (frame % 7) as f32 * 0.1, guarding: frame % 3 == 0, airborne: frame % 11 == 0, ..Default::default() };
            assert_eq!(a.choose(HWOARANG, seen, false, Style::Kicker), b.choose(HWOARANG, seen, false, Style::Kicker));
        }
    }
}
