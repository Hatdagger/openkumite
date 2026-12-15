//! Native throw eligibility and motion selection. The converter supplies the
//! character ranges and fallback table; animation names are never guessed.
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Rules {
    pub ranges: Vec<[f32; 2]>,
    fallback: Vec<Fallback>,
}

#[derive(Debug, Deserialize)]
struct Fallback {
    eligibility: u32,
    link: u32,
    offset: u32,
    basic: i8,
}

impl Rules {
    pub fn parse(value: serde_json::Value) -> Result<Self> {
        ensure!(value["format"] == "vf4evo_throws", "unsupported throw rules");
        let rules: Self = serde_json::from_value(value)?;
        ensure!(rules.ranges.len() == 17 && rules.ranges.iter().flatten().all(|v| v.is_finite() && *v > 0.0 && *v <= 4.0), "invalid throw reach");
        ensure!(!rules.fallback.is_empty() && rules.fallback.len() < 32, "invalid throw fallbacks");
        ensure!(rules.fallback.iter().all(|f| f.eligibility != 0 && matches!(f.offset, 0 | 0x10000) && (-1..92).contains(&f.basic)), "invalid throw fallback");
        Ok(rules)
    }

    /// Grounded, upright situation flags from rob_info_calc_nage_flag. Angles
    /// are signed PS2 turns from each fighter's facing toward their opponent.
    /// Air and grounded-victim rules are separate and are not inferred here.
    pub fn standing(&self, character: usize, distance: f32, attacker: i16, victim: i16, crouch: bool) -> u32 {
        let Some(reach) = self.ranges.get(character) else { return 0 };
        if !distance.is_finite() || distance > reach[0] {
            return 0;
        }
        let facing = if !(-0x5bff..0x5c00).contains(&attacker) {
            2
        } else if (-0x2400..=0x2400).contains(&attacker) {
            1
        } else {
            0
        };
        let side = if (0x2000..=0x6000).contains(&victim) {
            4
        } else if (-0x6000..=-0x2000).contains(&victim) {
            8
        } else if !(-0x5fff..0x6000).contains(&victim) {
            0x10
        } else {
            0
        };
        match facing | side | if crouch { 0x20 } else { 0 } {
            1 => 1,
            0x21 => 2,
            0x11 => 4,
            0x31 => 8,
            5 => 0x10,
            0x25 => 0x20,
            9 => 0x40,
            0x29 => 0x80,
            2 => 0x100,
            0x22 => 0x200,
            _ => 0,
        }
    }

    /// rob_info_calc_nage_flag 0x20ddc8: head/feet reach is strictly
    /// below 1.4 m; side reach below 1.2 m. Face-down swaps left/right.
    pub fn grounded(distance: f32, victim: i16, face_down: bool) -> u32 {
        if !distance.is_finite() || distance >= 1.4 {
            return 0;
        }
        if (0x2000..=0x6000).contains(&victim) {
            if distance < 1.2 {
                if face_down {
                    0x80_0000
                } else {
                    0x4_0000
                }
            } else {
                0
            }
        } else if (-0x6000..=-0x2000).contains(&victim) {
            if distance < 1.2 {
                if face_down {
                    0x40_0000
                } else {
                    0x8_0000
                }
            } else {
                0
            }
        } else if !(-0x5fff..0x6000).contains(&victim) {
            if face_down {
                0x10_0000
            } else {
                0x2_0000
            }
        } else if face_down {
            0x20_0000
        } else {
            0x1_0000
        }
    }

    /// rob_info_calc_nage_flag 0x20dca0: an authored airborne grab
    /// against a standing opponent. Distance is horizontal hip distance,
    /// and the hip-height difference must be strictly below one metre.
    pub fn leaping(&self, character: usize, distance: f32, height_difference: f32, attacker: i16, victim: i16, crouch: bool) -> u32 {
        let Some(reach) = self.ranges.get(character) else { return 0 };
        if !distance.is_finite() || distance > reach[1] || !height_difference.is_finite() || height_difference.abs() >= 1.0 || crouch {
            return 0;
        }
        if (0x2000..=0x6000).contains(&victim) || (-0x6000..=-0x2000).contains(&victim) {
            return 0;
        }
        if !(-0x5fff..0x6000).contains(&victim) {
            0x8000
        } else if (-0x2400..=0x2400).contains(&attacker) {
            0x4000
        } else if !(-0x5bff..0x5c00).contains(&attacker) {
            0x4000_0000
        } else {
            0
        }
    }

    /// rcc_attack_hit_sub_nage: an authored throw applies only to its slot.
    /// Other orientations first use a setup-10 link, then the basic table.
    pub fn select(&self, eligible: u32, level: i32, slot: i8, authored: u32, links: &[(u32, u32)], basic: impl Fn(usize) -> Option<u32>) -> Option<u32> {
        let eligible = eligible
            & match level {
                8 => 0x0f00_4155,
                9 => 0x2aa,
                10 => 0xff_0000,
                _ => 0,
            };
        if eligible == 0 {
            return None;
        }
        if (0..32).contains(&slot) && authored != 0 && eligible & (1u32 << slot) != 0 {
            return Some(authored);
        }
        let rule = self.fallback.iter().find(|f| f.eligibility & eligible != 0)?;
        let linked = links.iter().find(|&&(flags, _)| if flags & 0x40 != 0 { rule.link == 0x40 } else { flags & rule.link != 0 || flags == rule.link }).map(|&(_, motion)| motion);
        let motion = linked.or_else(|| usize::try_from(rule.basic).ok().and_then(basic))?;
        Some(0x0508_0000 + rule.offset + motion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaping_grabs_require_hip_reach_height_and_front_or_back_orientation() {
        let rules = Rules { ranges: vec![[1.2, 1.6]], fallback: vec![] };
        assert_eq!(rules.leaping(0, 1.6, 0.99, 0, 0, false), 0x4000);
        assert_eq!(rules.leaping(0, 1.6, -0.99, 0, i16::MIN, false), 0x8000);
        assert_eq!(rules.leaping(0, 1.6, 0.0, i16::MIN, 0, false), 0x4000_0000);
        for (distance, height, attacker, victim, crouch) in [
            (1.61, 0.0, 0, 0, false),
            (1.0, 1.0, 0, 0, false),
            (1.0, -1.0, 0, 0, false),
            (1.0, 0.0, 0x4000, 0, false),
            (1.0, 0.0, 0, 0x2000, false),
            (1.0, 0.0, 0, -0x6000, false),
            (1.0, 0.0, 0, 0, true),
            (f32::NAN, 0.0, 0, 0, false),
            (1.0, f32::NAN, 0, 0, false),
        ] {
            assert_eq!(rules.leaping(0, distance, height, attacker, victim, crouch), 0);
        }
    }

    #[test]
    fn ground_grabs_use_face_and_strict_directional_reach() {
        for (yaw, up, down) in [(0, 0x1_0000, 0x20_0000), (i16::MIN, 0x2_0000, 0x10_0000), (0x4000, 0x4_0000, 0x80_0000), (-0x4000, 0x8_0000, 0x40_0000)] {
            assert_eq!(Rules::grounded(1.19, yaw, false), up);
            assert_eq!(Rules::grounded(1.19, yaw, true), down);
            assert_eq!(Rules::grounded(1.4, yaw, false), 0);
            if yaw.abs_diff(0) == 0x4000 {
                assert_eq!(Rules::grounded(1.2, yaw, false), 0);
            }
        }
    }

    #[test]
    fn facing_height_and_range_limit_grab_eligibility() {
        let rules = Rules { ranges: vec![[1.5, 1.7]], fallback: vec![] };
        assert_eq!(rules.standing(0, 1.5, 0, 0, false), 1);
        assert_eq!(rules.standing(0, 1.501, 0, 0, false), 0);
        assert_eq!(rules.standing(0, 1.0, 0x2401, 0, false), 0);
        for (angle, standing, crouching) in [(0, 1, 2), (0x4000, 0x10, 0x20), (-0x4000, 0x40, 0x80), (i16::MIN, 4, 8)] {
            assert_eq!(rules.standing(0, 1.0, 0, angle, false), standing);
            assert_eq!(rules.standing(0, 1.0, 0, angle, true), crouching);
            let authored = 0x0500_1234;
            assert_eq!(rules.select(crouching, 8, crouching.trailing_zeros() as i8, authored, &[], |_| None), None, "high grab must miss crouch");
            assert_eq!(rules.select(standing, 9, standing.trailing_zeros() as i8, authored, &[], |_| None), None, "low grab must miss standing");
        }
    }

    #[test]
    fn setup_link_overrides_basic_throw_but_not_matching_authored_slot() {
        let rules = Rules { ranges: vec![], fallback: vec![Fallback { eligibility: 4, link: 0x100, offset: 0, basic: 71 }] };
        assert_eq!(rules.select(4, 8, 0, 0x0500_1111, &[(0x100, 42)], |_| Some(99)), Some(0x0508_002a));
        assert_eq!(rules.select(4, 8, 0, 0x0500_1111, &[(0x140, 42)], |_| Some(99)), Some(0x0508_0063), "0x40 link requires an exact 0x40 query");
        assert_eq!(rules.select(4, 8, 2, 0x0500_1111, &[(0x100, 42)], |_| Some(99)), Some(0x0500_1111));
    }
}
