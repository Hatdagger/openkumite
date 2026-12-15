//! The CPU opponent: Evolution's pad sequences (`CM_*`, [pad, frames] steps, `cpu_csw_control` 0x2e40e0 plays them
//! as the CPU's pad) from its per-character tables (`cpu_chara_*_tbl` -> `cpu_<chr>_*_tbl`; the pack's
//! `gameplay/cpu_ai.json`). Walks in past `CPU_FORWARD_DIST` (1.5 m, `cpu_forward_mode`), attacks within 2.1 m at
//! `cpu_attack_check` 0x2e1cc0's rate, and `cpu_attack_mode` 0x2dd180 picks the table by the situation, then one of
//! its sequences at random (the PS2's rand byte modulo the table's length).
//! shortcut: the other modes (`cpu_guard_mode`, `cpu_yoke_mode`, ...: guarding here is a coin toss), the rank's
//! per-situation rates (`enm_param_set` 0x2e4590) and the memory of the player's moves (`ai_memory`) are not ported;
//! base attack rate/delay now follow the selected rank (30 by default); full Arcade CPU behavior remains open.

use super::fight::{Fight, Setup, State};
use anyhow::{Context, Result};
use serde_json::Value;

/// pad bits as the sequences hold them (the CTRL's side-relative ones): G 1, P 2, K 4, forward 0x10, back 0x20,
/// down 0x40, up 0x80
pub const G: u32 = 1;
pub const FWD: u32 = 0x10;
/// CPU_FORWARD_DIST 0x4b63b8
const FORWARD_DIST: f32 = 1.5;
/// cpu_attack_check's distance (0x40066666)
const ATTACK_DIST: f32 = 2.1;
/// cpu_rate_tbl's packed fourteen-byte record, exported without dropping its
/// final two bytes. Delays map to Cpu+0x34..0x38; rates to +0x13d..0x144.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RankParameters {
    pub delays: [u16; 3],
    pub rates: [u8; 8],
}

impl RankParameters {
    pub fn load(ai: &Value, rank: usize) -> Result<Self> {
        let row = ai["rank_parameters"].get(rank).context("CPU rank missing; reconvert the Evolution pack")?;
        Ok(Self { delays: serde_json::from_value(row["delays"].clone()).context("invalid CPU rank delays")?, rates: serde_json::from_value(row["rates"].clone()).context("invalid CPU rank rates")? })
    }
}

// Compatibility with older packs: their CPU entry point used training's
// rank 30. Every byte below is verified against the live original.
const TRAINING_RANK: RankParameters = RankParameters { delays: [1, 4, 2], rates: [232, 120, 224, 160, 112, 48, 255, 240] };

/// One character's sequence tables, as cpu_attack_mode picks them (each a list of [pad, frames] sequences).
#[derive(Clone, Debug, Default)]
struct Tables {
    nrm: Vec<Vec<(u32, u32)>>,
    low_level: Vec<Vec<(u32, u32)>>,
    fast: Vec<Vec<(u32, u32)>>,
    nage: Vec<Vec<(u32, u32)>>,
    mid: Vec<Vec<(u32, u32)>>,
    sya: Vec<Vec<(u32, u32)>>,
    bak: Vec<Vec<(u32, u32)>>,
    combo: Vec<Vec<(u32, u32)>>,
}

/// What the CPU sees of the fight this frame (`enm_flag_set` 0x2e4c80's situation bits, from the fighters).
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// F+0x1e0
    pub dist: f32,
    /// free to act
    pub free: bool,
    /// the opponent attacking: its frame less its hit_end (Cpu+4 0x100_0000 up to 1 past it)
    pub opp_attack: Option<i32>,
    /// the opponent's frames left to its recovery_end less the CPU's own lock (cpu_attack_mode's first sum)
    pub advantage: i32,
    pub crouch: bool,
    pub opp_crouch: bool,
    /// the opponent's F+0x1d0 & 1 (Cpu+4 0x200_0000)
    pub opp_back: bool,
    /// the opponent in the air (Cpu+4 0x20_0000): its hips (F+0x90) over the floor
    pub opp_air: Option<f32>,
    /// power_on_timer & 1
    pub odd: bool,
}

#[derive(Clone, Debug)]
pub struct Cpu {
    t: Tables,
    /// cpu_chapter 0x86bd78 (0 in a first fight and in Training): under 5 the low-level table
    chapter: i32,
    params: RankParameters,
    /// emy_land_time_tbl 0x5809d0's window for the character: an airborne opponent's hips this far over the floor
    /// takes a combo
    juggle: (f32, f32),
    steps: Vec<(u32, u32)>,
    at: usize,
    left: u32,
    cooldown: i32,
    guard: i32,
    seed: u32,
}

impl Cpu {
    /// Character `char_id`'s CPU from `cpu_ai.json`; None when it has no attack table there.
    pub fn new(cpu_ai: &Value, char_id: usize, seed: u32) -> Option<Self> {
        let o = &cpu_ai["objects"];
        let steps = |name: &str| -> Option<Vec<(u32, u32)>> { o[name]["steps"].as_array().map(|s| s.iter().filter_map(|p| Some((p[0].as_u64()? as u32, p[1].as_u64()? as u32))).collect()) };
        let table = |chara: &str| -> Vec<Vec<(u32, u32)>> {
            let Some(tbl) = o[chara]["words"].get(char_id).and_then(Value::as_str) else { return Vec::new() };
            o[tbl]["words"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|n| *n != "CM_no_act").filter_map(steps).filter(|s| !s.is_empty()).collect()
        };
        let t = Tables {
            nrm: table("cpu_chara_nrm_tbl"),
            low_level: table("cpu_chara_low_level_tbl"),
            fast: table("cpu_chara_fast_tbl"),
            nage: table("cpu_chara_nage_tbl"),
            mid: table("cpu_chara_mid_tbl"),
            sya: table("cpu_chara_sya_tbl"),
            bak: table("cpu_chara_bak_tbl"),
            combo: table("cpu_chara_combo_tbl"),
        };
        // (12-byte entries: a word, then the window's low and high as f32 bits)
        let w = |k: usize| o["emy_land_time_tbl"]["words"].get(char_id * 3 + k).and_then(Value::as_u64).map(|b| f32::from_bits(b as u32));
        let juggle = (w(1).unwrap_or(1.2), w(2).unwrap_or(2.2));
        let params = RankParameters::load(cpu_ai, 30).unwrap_or(TRAINING_RANK);
        (!t.nrm.is_empty()).then_some(Self { t, chapter: 0, params, juggle, steps: Vec::new(), at: 0, left: 0, cooldown: 0, guard: 0, seed })
    }

    /// Select the table row and Arcade chapter. This supplies the base attack
    /// rate/delay and low-level/normal sequence choice; the situational rate
    /// modifiers and the remaining defensive modes still need their own port.
    pub fn set_rank(&mut self, ai: &Value, rank: usize, chapter: i32) -> Result<()> {
        self.params = RankParameters::load(ai, rank)?;
        self.chapter = chapter.max(0);
        Ok(())
    }

    /// The rand byte (the PS2's 0x1c86f0 is its own generator; this one is the engine's, deterministic).
    fn rand(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (self.seed >> 16) & 0xff
    }

    /// What fighter `i` (the CPU) sees of `fight` this frame.
    pub fn seen(s: &Setup, fight: &Fight, i: usize) -> Seen {
        let (me, op) = (&fight.f[i], &fight.f[1 - i]);
        let info = s.info(1 - i, &op.mot.name);
        let frame = op.mot.f as i32;
        let attacking = matches!(op.state, State::Attack | State::Throw);
        let left = info.and_then(|m| m.recovery_end).map_or(0, |r| r - frame);
        Seen {
            dist: fight.dist(),
            free: me.state.free(),
            opp_attack: attacking.then(|| frame - info.and_then(|m| m.hit_end).unwrap_or(frame)),
            advantage: left - me.stun,
            crouch: me.crouch,
            opp_crouch: op.crouch,
            opp_back: op.back_turned,
            opp_air: op.air.then(|| s.hips(1 - i, op).y - s.stage.floor_y),
            odd: fight.pt & 1 != 0,
        }
    }

    /// cpu_attack_mode 0x2dd180's table for the situation (Cpu+4's bits as enm_flag_set sets them).
    fn table(&mut self, v: &Seen) -> &[Vec<(u32, u32)>] {
        let bak = !matches!(v.opp_attack, Some(p) if p <= 1) && v.opp_back && self.rand() < 0x20;
        let base = if self.chapter < 5 { &self.t.low_level } else { &self.t.nrm };
        // (the opponent crouching takes mid attacks, the CPU crouching its crouch attacks)
        let stance = if v.opp_crouch {
            &self.t.mid
        } else if v.crouch {
            &self.t.sya
        } else {
            base
        };
        let t = match v.opp_attack {
            Some(p) if p <= 1 && v.advantage < 6 => {
                if v.odd && v.dist <= 1.5 {
                    if v.opp_crouch {
                        base
                    } else {
                        &self.t.nage
                    }
                } else {
                    &self.t.fast
                }
            }
            Some(p) if p <= 1 => stance,
            _ if bak => &self.t.bak,
            _ => stance,
        };
        // (an empty table, a character without one, falls back to its own)
        if t.is_empty() {
            &self.t.nrm
        } else {
            t
        }
    }

    /// This frame's pad (side-relative bits).
    pub fn pad(&mut self, v: &Seen) -> u32 {
        if self.at < self.steps.len() {
            let (pad, frames) = self.steps[self.at];
            if self.left == 0 {
                self.left = frames.max(1);
            }
            self.left -= 1;
            if self.left == 0 {
                self.at += 1;
            }
            return pad;
        }
        if self.guard > 0 {
            self.guard -= 1;
            return G;
        }
        if !v.free {
            return 0;
        }
        if v.opp_attack.is_some() && v.dist < ATTACK_DIST && self.rand() & 1 == 0 {
            self.guard = 20;
            return G;
        }
        if v.dist > FORWARD_DIST {
            return FWD;
        }
        // cpu_attack_check: a cooldown, then a roll under the rate; not while the opponent's attack is still active
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return 0;
        }
        if self.rand() >= u32::from(self.params.rates[0]) || v.opp_attack.is_some_and(|p| p <= 0) {
            self.cooldown = i32::from(self.params.delays[0]) >> 2;
            return 0;
        }
        // a launched opponent in the window: a combo; too high: wait
        let t = match v.opp_air {
            Some(h) if h > self.juggle.1 => return 0,
            Some(h) if h >= self.juggle.0 && !self.t.combo.is_empty() => self.t.combo.clone(),
            _ => self.table(v).to_vec(),
        };
        let k = self.rand() as usize % t.len().max(1);
        self.steps = t.get(k).cloned().unwrap_or_default();
        (self.at, self.left) = (0, 0);
        self.pad(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_rank_changes_attack_delay_and_late_chapter_sequences() {
        let reference: Value = serde_json::from_str(include_str!("../../../tests/vf4/evo_ps2_cpu_ranks.json")).unwrap();
        let mut data = ai();
        data["rank_parameters"] = reference["rows"].clone();
        let mut low = Cpu::new(&data, 0, 1).unwrap();
        let mut high = low.clone();
        low.set_rank(&data, 0, 0).unwrap();
        high.set_rank(&data, 30, 0).unwrap();
        let near = Seen { dist: 1.0, free: true, ..Seen::default() };
        // The first deterministic roll is 198: rank 0 rejects it and waits
        // 54 >> 2 updates; rank 30 accepts it and begins the P,2P sequence.
        assert_eq!(high.pad(&near), 2);
        assert_eq!((0..14).map(|_| low.pad(&near)).collect::<Vec<_>>(), vec![0; 14]);
        assert_eq!(RankParameters::load(&data, 30).unwrap(), TRAINING_RANK);
        assert!(high.set_rank(&data, 31, 0).is_err());
        // Chapter five switches away from the low-level table.
        data["objects"]["cpu_chara_low_level_tbl"]["words"][0] = "cpu_x_mid_tbl".into();
        let mut early = Cpu::new(&data, 0, 1).unwrap();
        let mut late = early.clone();
        early.set_rank(&data, 30, 4).unwrap();
        late.set_rank(&data, 30, 5).unwrap();
        assert_eq!(early.pad(&near), 0x52);
        assert_eq!(late.pad(&near), 2);
    }

    fn ai() -> Value {
        serde_json::json!({"objects": {
            "cpu_chara_nrm_tbl": {"words": ["cpu_x_tbl"]},
            "cpu_chara_low_level_tbl": {"words": ["cpu_x_low_tbl"]},
            "cpu_chara_mid_tbl": {"words": ["cpu_x_mid_tbl"]},
            "cpu_x_tbl": {"words": ["CM_P_K", "CM_no_act"]},
            "cpu_x_low_tbl": {"words": ["CM_P_K", "CM_no_act"]},
            "cpu_x_mid_tbl": {"words": ["CM_DFP", "CM_no_act"]},
            "CM_P_K": {"steps": [[2, 2], [0, 1], [4, 1]]},
            "CM_DFP": {"steps": [[0x52, 1]]},
        }})
    }

    /// Walks in from afar, plays a whole sequence of the low-level table (chapter 0) for its frames once near.
    #[test]
    fn walks_in_then_plays_its_sequences() {
        let mut c = Cpu::new(&ai(), 0, 1).unwrap();
        assert_eq!(c.pad(&Seen { dist: 3.0, free: true, ..Seen::default() }), FWD);
        let near = Seen { dist: 1.0, free: true, ..Seen::default() };
        let pads: Vec<u32> = (0..60).map(|_| c.pad(&near)).collect();
        let at = pads.iter().position(|&p| p == 2).unwrap();
        assert_eq!(&pads[at..at + 4], &[2, 2, 0, 4]);
    }

    /// A crouching opponent takes the mid table's sequence (cpu_attack_mode: EMY F+0x18 & 0x10).
    #[test]
    fn a_crouching_opponent_takes_a_mid() {
        let mut c = Cpu::new(&ai(), 0, 1).unwrap();
        let v = Seen { dist: 1.0, free: true, opp_crouch: true, ..Seen::default() };
        assert!((0..60).map(|_| c.pad(&v)).any(|p| p == 0x52));
    }
}
