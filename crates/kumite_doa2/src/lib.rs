//! Dead or Alive 2 Hardcore's own rules, separate from the Tekken and Virtua Fighter games', from the pack
//! ok_doa2_converter writes (kind [`KIND`], its `src/pack.rs`). Pure: no drawing, no sound, no clock.
//! So far the pack and a fight's setup; the rules come with the fight data (the work's PLAN.md phases 3-5).

// the game's float compares are false on NaN; they are kept as written
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub mod action;
pub mod camera;
pub mod chains;
pub mod chooser;
pub mod cloth;
pub mod commands;
pub mod cpu;
pub mod face;
pub mod ground;
pub mod hud;
pub mod input;
pub mod light;
pub mod mot;
pub mod motion;
pub mod replay;
pub mod round;
pub mod script;
pub mod shadow;
pub mod skeleton;
pub mod stage;
pub mod vmath;

use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The pack's kind (its folder under packs/, its manifest's "pack"): ok_doa2_converter's `pack::KIND`.
pub const KIND: &str = "doa2";
/// The pack format this engine reads: ok_doa2_converter's `pack::FORMAT`.
pub const FORMAT: i64 = 5;

/// The pack's manifest (its game root's parent holds it; a folder given as the assets may hold it itself).
pub fn manifest(root: &Path) -> Result<Value> {
    let at = [root.join("manifest.json"), root.join("../manifest.json")];
    let bytes = at.iter().find_map(|p| kumite_fs::read(p).ok()).context("the Dead or Alive 2 pack has no manifest.json")?;
    let m: Value = serde_json::from_slice(&bytes).context("manifest.json: not JSON")?;
    if m["pack"] != KIND {
        bail!("manifest.json is not a Dead or Alive 2 pack's");
    }
    Ok(m)
}

/// Stage 12 can fall through any of four windows into stage 13. When
/// present, its four landing maps follow stage 12's four ground variants.
pub fn ground_index(f: &commands::Fight, tiers: &[ground::Ground]) -> usize {
    let offset = if f.e2e0 == 13 && f.e34e == 1 && tiers.len() >= 8 { 4 } else { 0 };
    let i = offset + usize::from(f.e313);
    if i < tiers.len() {
        i
    } else {
        0
    }
}

/// The ground [64E313] picks of the stage's `tiers` (0x3053B8 loads it, again on a fall to the lower floor); stage 19's
/// upper floor with its walls as its task's end left them the frame before (0x304C98; shortcut: taken as run with
/// [64E2F0]). None without tiers.
pub(crate) fn ground<'a>(f: &commands::Fight, tiers: &'a [ground::Ground]) -> Option<std::borrow::Cow<'a, ground::Ground>> {
    let g = tiers.get(ground_index(f, tiers))?;
    Some(if f.e2e0 == 19 && f.e2e2 != 1 && f.e32d == 0 { std::borrow::Cow::Owned(g.fenced(f.s19.obj.map(|o| !matches!(o, 2 | 3)))) } else { std::borrow::Cow::Borrowed(g) })
}

/// One fight frame as the game runs it for both players, from the pads' game buttons: the input task's frame 0x2016F0,
/// the fight logic 0x2C7B18 (the state machines, the move start), the motion task 0x29A5C8 (the motions, the skeletons
/// on the stage's ground: of its `tiers` the one [64E313] picks), the HUD `hud` when it is drawn.
pub fn frame(f: &mut commands::Fight, d: [&chooser::Fighter; 2], c: &chooser::Common, tiers: &[ground::Ground], pads: [input::Pad; 2], hud: Option<&mut hud::Hud>) {
    // the HUD task (0x66BC50, 0x2500F8) keeps the phase of its last frame (+0x2A) as the physics task does [64F4A8]
    let hud_reset = f.e4e1 == 0 && f.f4a8 != 0;
    let Some(before) = ground(f, tiers) else {
        return;
    };
    input::facing(f, d, c);
    input::frame(f, d, c, &before, pads);
    action::fight(f, d, c, tiers);
    // (a fall to the lower floor in the fight logic switches the ground for the rest of the frame)
    let Some(after) = ground(f, tiers) else {
        return;
    };
    let g: &ground::Ground = &after;
    // the physics task 0x29D428 ([64E4E1] 0 / 1 / 2 / 4): shortcut: its 0x2A2000 is not ported (it changed nothing the
    // traces hold so far)
    if matches!(f.e4e1, 0 | 1 | 2 | 4) {
        action::ground_heights(f, g);
    }
    if matches!(f.e4e1, 1 | 2 | 4) {
        action::walks(f, d, c);
        action::slides(f, d, c);
        action::airborne(f, d, c, g);
    } else if f.e4e1 == 0 && f.f4a8 != 0 {
        // phase 0 (0x29D4A4): its first frame resets the physics (0x29D6D8), then without the slides
        action::reset_physics(f);
    } else if f.e4e1 == 0 {
        action::walks(f, d, c);
        action::airborne(f, d, c, g);
    }
    f.f4a8 = f.e4e1;
    // the motion task's prep 0x29A7F0: the round start's reset, the replay (0x29B4C0), the look targets (0x295BB8)
    motion::prep(f, c);
    replay::prep(f);
    skeleton::targets(f);
    if f.e4e1 == 3 {
        for p in 0..2 {
            replay::play(f, p);
        }
    } else if f.e452 == 0 {
        for p in 0..2 {
            motion::frame(f, d, c, p);
        }
        motion::hurt_parts(f, d, c);
    }
    for p in 0..2 {
        skeleton::place(f, p);
    }
    // 0x29A654: not with [64EF60] and not [64EF62], nor for Mama / Wakabs / Loran (0xA, 0xE, 0x10)
    let odd = f.sides.iter().any(|s| matches!(s.chr, 0xA | 0xE | 0x10));
    if f.e4e1 != 3 && f.e452 == 0 {
        if (f.ef60 == 0 || f.ef62 != 0) && !odd {
            action::push(f, d, c);
            action::apart(f);
        }
        action::grounded(f, d, c, g);
    }
    for p in 0..2 {
        skeleton::frame(f, d, c, g, p);
    }
    // 0x29A744: not with [64E4E1] 3 nor [64E452]
    if f.e4e1 != 3 {
        action::walls(f, d, c, g);
    }
    for (p, d) in d.into_iter().enumerate() {
        skeleton::shapes(f, d, p);
        // the physics task 0x22B538's records, after the nudge, for a side drawn (0x234EE0: +0x53) (shortcut: only
        // kind 5, the wings; the chains are drawing's, the others drive no bone the fight reads)
        if f.sides[p].b53 != 0 {
            skeleton::wings(f, d, p);
        }
    }
    motion::task_end(f, c);
    skeleton::contacts(f);
    // the camera task's 0x217EA4, the stage's task (0x308E84), then the next frame's main loop 0x2B4524 (one random
    // number a frame)
    // The hand task reads the stage's busy flag before the lamp timers advance.
    let lamp = face::lamp_busy(f);
    camera::frame(f, c, g);
    if f.e2f0 != 0 {
        camera::stage_task(f, g);
        camera::sway(f);
    }
    face::frame_with_lamp(f, d, c, lamp);
    face::effects(f);
    // the HUD task 0x2500F8: [64E4E1] newly 0 resets the HUD (0x248E1C → 0x249168), whose 0x24D728 drops the round
    // message [64E4F3] when [64E4F1] is the one shown (shortcut: the HUD's drawing is not ported, the message shown
    // [66A008] taken as none, 0xFF)
    if hud_reset && f.e4f1 == 0xFF {
        f.e4f3 = 0xFF;
    }
    if let Some(h) = hud {
        h.frame(f);
    }
    f.rand();
    round::scene(f, c, g, pads);
    round::frame(f);
}

/// A fight's setup: the two costumes' and the stage's models.
#[derive(Debug)]
pub struct Setup {
    pub fighters: [PathBuf; 2],
    pub stage: PathBuf,
}

/// A fight of costumes `ids` (`kas00`, `aya01`, ...: the manifest's "fighters") on stage `stage` (`stage05`, ...), from
/// the pack's game root `root`.
pub fn setup(root: &Path, ids: [&str; 2], stage: &str) -> Result<Setup> {
    let m = manifest(root)?;
    let has = |list: &str, id: &str| m[list].as_array().is_some_and(|v| v.iter().any(|x| x == id));
    for id in ids {
        if !has("fighters", id) {
            bail!("no costume {id} in the Dead or Alive 2 pack");
        }
    }
    if !has("stages", stage) {
        bail!("no stage {stage} in the Dead or Alive 2 pack");
    }
    Ok(Setup { fighters: ids.map(|id| root.join(format!("models/char/{id}.glb"))), stage: root.join(format!("models/stage/{stage}.glb")) })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // tests: a failure stops them
mod tests {
    use super::*;

    #[test]
    fn a_fight_needs_its_costumes_and_stage_in_the_pack() {
        let dir = std::env::temp_dir().join(format!("kumite_doa2_setup_{}", std::process::id()));
        let root = dir.join("assets");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"pack":"doa2","format":3,"fighters":["kas00","aya00"],"stages":["stage05"]}"#).unwrap();
        let s = setup(&root, ["kas00", "aya00"], "stage05").unwrap();
        assert_eq!(s.stage, root.join("models/stage/stage05.glb"));
        assert!(setup(&root, ["kas00", "zac00"], "stage05").is_err());
        assert!(setup(&root, ["kas00", "aya00"], "stage99").is_err());
        std::fs::write(dir.join("manifest.json"), r#"{"pack":"vf4","format":1}"#).unwrap();
        assert!(manifest(&root).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
