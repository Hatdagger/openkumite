//! A recorded run of the game (engine addition): what the pads hold frame by frame, played back on the ported game
//! from its start, and what the run went through (its screens, movies and fights) for a check or a video
//! (`tests/br3_arcade.rs`, `br3vm --demo`, `br3video`).
//!
//! The file is text, one setting a line (`#` starts a comment):
//! - `start title|boot`: the title screen at once, or the game's start with its movies; `start multi team|ffa
//!   C1,C2,C3[,C4] STAGE`: a 4-fighter fight at once (`multi`; the fighters by the game's numbers, every one the
//!   computer's unless a `human K` line says otherwise);
//! - `start fight C1,C2 STAGE`: a 2-fighter fight at once (the fighters by the game's numbers);
//! - `human K`: in a `start multi` fight, slot K played by pad K;
//! - `frames N`: how long the run is;
//! - `pad1 SCRIPT` / `pad2 SCRIPT`: a pad's entries ("frame:BUTTON+BUTTON,..." as `menu::pad_script`; several lines
//!   add up);
//! - `pad1-repeat FROM TO EVERY HOLD BUTTON+...`: the buttons pressed every `EVERY` frames from `FROM` to `TO`, held
//!   `HOLD` frames each time;
//! - `god K`: fighter K's damage kept at 0 (a test helper, so the run reaches the mode's end);
//! - `gauge K`: fighter K's beast gauge kept full (0x3bff, as practice mode's; a test helper for the supers);
//! - `weaken K DAMAGE`: fighter K's damage kept at least DAMAGE (a test helper: the computer one hit from a KO);
//! - `cpu K [SKILL]`: fighter K played by the game's own AI (its control word +0xa's 0x10, as the computer's), with a
//!   skill of its own (0..255; the fight's otherwise, `Machine::cpu_skill`);
//! - `seed N`: the CPU players' randomness drawn from N (`Machine::cpu_entropy`; none: the game's own);
//! - `variety V`: the CPU players' variety 0..4 (`Machine::cpu_variety`);
//! - `continue`: player 1 presses START while its CONTINUE? countdown runs (its record's state 3).
//!
//! Debug switches: OKB_BR3MOVELOG (the fighters' form and move changes logged), OKB_BR3BLENDLOG=FROM,TO (the 3D
//! models drawn in those frames with their blends).
//!
//! State: logic (the run's own: the pads' scripts, its frame, its log; the game's state stays the machine's)

use super::Machine;
use super::menu::{pad_script, pad_script_at};
use super::title::Screen;

/// The fighters' objects (two words: side 1, side 2) and their damage taken (+0x240.., pending +0x258; +0x254 the
/// maximum, set once a fighter is made).
const FIGHTERS: u32 = 0x001f_54f8;
/// Player 1's record (+6 its state: 3 the continue's countdown).
const PLAYER1: u32 = 0x001f_5394;

/// A demo as its file has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Demo {
    pub boot: bool,
    /// a 4-fighter fight to start with (`start multi`)
    pub multi: Option<super::multi::MultiFight>,
    /// a 2-fighter fight to start with (`start fight`)
    pub fight: Option<super::title::FightChoice>,
    pub frames: u32,
    pub pads: [Vec<(u64, u16)>; 2],
    pub god: Option<u32>,
    pub weaken: Option<(u32, u32)>,
    /// the fighters whose beast gauge is kept full
    pub gauge: Vec<u32>,
    /// the fighters the game's AI plays (slot, its own skill)
    pub cpu: Vec<(u32, Option<i32>)>,
    pub seed: u64,
    pub variety: u8,
    pub auto_continue: bool,
}

impl Demo {
    /// The demo's text read; an error names the line.
    pub fn parse(text: &str) -> Result<Demo, String> {
        let mut d = Demo::default();
        let mut scripts = [String::new(), String::new()];
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let bad = || format!("demo line {}: {line}", n + 1);
            let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let rest = rest.trim();
            let num = |s: Option<&str>| s.and_then(|v| v.parse::<u64>().ok()).ok_or_else(bad);
            match key {
                "start" => {
                    let w: Vec<&str> = rest.split_whitespace().collect();
                    match w.first().copied() {
                        Some("boot") => d.boot = true,
                        Some("title") => d.boot = false,
                        Some("fight") => {
                            let chars: Vec<u32> =
                                w.get(1).ok_or_else(bad)?.split(',').map(|c| c.parse::<u32>().map_err(|_| bad())).collect::<Result<_, _>>()?;
                            let [c1, c2] = chars[..] else { return Err(bad()) };
                            let stage = num(w.get(2).copied())? as u32;
                            d.fight = Some(super::title::FightChoice { fighters: [(c1, 0), (c2, 0)], stage });
                        }
                        Some("multi") => {
                            use super::multi::{MultiFight, MultiMode};
                            let mode = match w.get(1).copied() {
                                Some("team") => MultiMode::Team2v2,
                                Some("ffa") => MultiMode::FreeForAll,
                                _ => return Err(bad()),
                            };
                            let chars: Vec<u32> =
                                w.get(2).ok_or_else(bad)?.split(',').map(|c| c.parse::<u32>().map_err(|_| bad())).collect::<Result<_, _>>()?;
                            if chars.len() < 3 || chars.len() > 4 || (mode == MultiMode::Team2v2 && chars.len() != 4) {
                                return Err(bad());
                            }
                            let mut fighters = [None; 4];
                            for (k, c) in chars.iter().enumerate() {
                                fighters[k] = Some((*c, 0u8));
                            }
                            let stage = num(w.get(3).copied())? as u32;
                            d.multi = Some(MultiFight { mode, fighters, human: [false; 4], stage });
                        }
                        _ => return Err(bad()),
                    }
                }
                "human" => {
                    let k = num(Some(rest))? as usize;
                    let m = d.multi.as_mut().ok_or_else(bad)?;
                    *m.human.get_mut(k).ok_or_else(bad)? = true;
                }
                "frames" => d.frames = num(Some(rest))? as u32,
                "pad1" | "pad2" => {
                    let s = &mut scripts[(key == "pad2") as usize];
                    s.push(',');
                    s.push_str(rest);
                }
                "pad1-repeat" | "pad2-repeat" => {
                    let w: Vec<&str> = rest.split_whitespace().collect();
                    let (from, to, every, hold) = (num(w.first().copied())?, num(w.get(1).copied())?, num(w.get(2).copied())?, num(w.get(3).copied())?);
                    let buttons = w.get(4).ok_or_else(bad)?;
                    if every == 0 || hold >= every {
                        return Err(bad());
                    }
                    let s = &mut scripts[(key == "pad2-repeat") as usize];
                    let mut f = from;
                    while f < to {
                        s.push_str(&format!(",{f}:{buttons},{}:", f + hold));
                        f += every;
                    }
                }
                "gauge" => d.gauge.push(num(Some(rest))? as u32),
                "god" => d.god = Some(num(Some(rest))? as u32),
                "cpu" => {
                    let w: Vec<&str> = rest.split_whitespace().collect();
                    let skill = match w.get(1) {
                        Some(v) => Some(v.parse::<i32>().map_err(|_| bad())?.clamp(0, 0xff)),
                        None => None,
                    };
                    d.cpu.push((num(w.first().copied())? as u32, skill));
                }
                "seed" => d.seed = num(Some(rest))?,
                "variety" => d.variety = num(Some(rest))?.min(4) as u8,
                "continue" => d.auto_continue = true,
                "weaken" => {
                    let w: Vec<&str> = rest.split_whitespace().collect();
                    d.weaken = Some((num(w.first().copied())? as u32, num(w.get(1).copied())? as u32));
                }
                _ => return Err(bad()),
            }
        }
        if d.frames == 0 {
            return Err("demo: no frames".into());
        }
        for (k, s) in scripts.iter().enumerate() {
            let mut p = pad_script(s);
            p.sort_by_key(|e| e.0);
            d.pads[k] = p;
        }
        Ok(d)
    }
}

/// What a run went through, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// the front end's screen changed (`title::Screen`)
    Screen(u32, Screen),
    /// a movie started (its name on the disc)
    Movie(u32, String),
}

/// A demo playing on a machine.
pub struct DemoRun {
    pub demo: Demo,
    pub frame: u32,
    pub events: Vec<Event>,
    screen: Option<Screen>,
    movie: Option<String>,
    /// each fighter's form, move and form slot last frame (`OKB_BR3MOVELOG`)
    moves: [Option<(u16, u32, u32)>; 4],
}

thread_local! {
    /// OKB_BR3MOVELOG set: the fighters' form and move changes logged (a debug switch)
    static MOVE_LOG: bool = std::env::var_os("OKB_BR3MOVELOG").is_some();
    /// OKB_BR3BLENDLOG=FROM,TO: the 3D models drawn in those frames logged with their blend (ABE, ALPHA's form, FIX)
    static BLEND_LOG: Option<(u32, u32)> = std::env::var("OKB_BR3BLENDLOG").ok().and_then(|v| {
        let (a, b) = v.split_once(',')?;
        Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
    });
}

impl DemoRun {
    /// The demo started on `m` (its start: the title or the game's start).
    pub fn start(demo: Demo, m: &mut Machine) -> DemoRun {
        m.cpu_entropy = demo.seed;
        m.cpu_variety = demo.variety;
        for &(k, skill) in &demo.cpu {
            if let Some(s) = m.cpu_skill.get_mut(k as usize) {
                *s = skill;
            }
        }
        if let Some(mf) = demo.multi {
            m.multi_fight_start(mf);
        } else if let Some(fc) = demo.fight {
            m.fight_start(fc);
        } else if demo.boot {
            m.boot_start();
        } else {
            m.title_start();
        }
        DemoRun { demo, frame: 0, events: Vec::new(), screen: None, movie: None, moves: [None; 4] }
    }

    /// True while frames are left.
    pub fn running(&self) -> bool {
        self.frame < self.demo.frames
    }

    /// One frame: the helpers, the game's frame, what it went through logged, the pads for the next.
    pub fn step(&mut self, m: &mut Machine) {
        let f = self.frame;
        if let Some(o) = self.demo.god.and_then(|k| fighter(m, k)) {
            for at in [0x240, 0x244, 0x248, 0x258] {
                m.ram.w32(o + at, 0);
            }
        }
        if let Some((o, d)) = self.demo.weaken.and_then(|(k, d)| Some((fighter(m, k)?, d)))
            && m.ram.r32(o + 0x240) < d
        {
            m.ram.w32(o + 0x240, d);
        }
        for &k in &self.demo.gauge {
            if let Some(o) = fighter(m, k)
                && m.ram.ri32(o + 0x264) >= 0
            {
                m.ram.w32(o + 0x264, 0x3bff);
            }
        }
        for &(k, _) in &self.demo.cpu {
            if let Some(o) = fighter(m, k) {
                let c = m.ram.r16(o + 0xa);
                m.ram.w16(o + 0xa, c | 0x10);
            }
        }
        m.front_frame();
        if MOVE_LOG.with(|v| *v) {
            for k in 0..4 {
                if let Some(o) = fighter(m, k) {
                    let now = (m.ram.r16(o + 0x12), m.ram.r32(o + 0x220), m.ram.r32(o + 0x818));
                    let was = self.moves.get(k as usize).copied().flatten();
                    if was != Some(now) {
                        eprintln!("{f:>7} fighter {k} @{o:#x}: form {:#x} move {:#x} slot {:#x} gauge {:#x}", now.0, now.1, now.2, m.ram.r32(o + 0x264));
                        self.moves[k as usize] = Some(now);
                    }
                }
            }
        }
        if let Some((lo, hi)) = BLEND_LOG.with(|v| *v)
            && f >= lo
            && f < hi
        {
            let mut seen = std::collections::BTreeSet::new();
            for d in &m.draws3d {
                seen.insert((d.model, (d.prim >> 24) & 1, d.alpha & 0xff, (d.alpha >> 32) & 0xff));
            }
            eprintln!("{f} blends {seen:x?}");
        }
        if self.screen != Some(m.screen) {
            self.screen = Some(m.screen);
            self.events.push(Event::Screen(f, m.screen));
        }
        let movie = m.movie_picture().map(|(name, _, _)| name.to_string());
        if movie != self.movie {
            if let Some(name) = &movie {
                self.events.push(Event::Movie(f, name.clone()));
            }
            self.movie = movie;
        }
        let mut pads = [0, 1].map(|k| pad_script_at(&self.demo.pads[k], f as u64));
        // the continue taken: START pressed (4 frames of every 16) while player 1's countdown runs
        if self.demo.auto_continue && m.ram.ri16(PLAYER1 + 6) == 3 && f % 16 < 4 {
            pads[0] |= super::menu::button::START;
        }
        m.pads_update([Some(pads[0]), Some(pads[1]), None, None]);
        self.frame += 1;
    }

    /// The fights the run went into (each time the front end's screen became the fight).
    pub fn fights(&self) -> usize {
        self.events.iter().filter(|e| matches!(e, Event::Screen(_, Screen::Fight))).count()
    }

    /// The movies the run played, in order.
    pub fn movies(&self) -> Vec<&str> {
        self.events
            .iter()
            .filter_map(|e| match e {
                Event::Movie(_, n) => Some(n.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// Fighter `k`'s object while a fight runs (its maximum damage set).
fn fighter(m: &Machine, k: u32) -> Option<u32> {
    let o = m.ram.r32(FIGHTERS + 4 * k);
    (o != 0 && o < 0x0200_0000 && m.ram.r32(o + 0x254) != 0).then_some(o)
}
