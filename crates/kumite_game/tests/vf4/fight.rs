//! A fight from the pack (`OK_VF4_ASSETS`: the Virtua Fighter 4 pack's game root, `packs/vf4/assets`): unset, skipped.
#![allow(clippy::unwrap_used, clippy::panic)]

use kumite_game::virtua_fighter::vf4;
use kumite_game::virtua_fighter::vf4::fight::{Buttons, Fight, Phase, State};

fn setup(dirs: [&str; 2], stage: &str) -> Option<vf4::fight::Setup> {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else {
        eprintln!("OK_VF4_ASSETS is not set: skipped");
        return None;
    };
    Some(vf4::setup(std::path::Path::new(&root), dirs, stage).unwrap())
}

#[test]
fn vanessa_dash_and_grab_keep_original_motion_centres() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["BLK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_dash_contact.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 12).unwrap(), 12);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 164).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut checked = 0;
    let mut dash_start = None;
    for _ in 0..65 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        let actor = &fight.f[0];
        if s.info(0, &actor.mot.name).unwrap().id == 416 && actor.mot.f == 1.0 {
            dash_start.get_or_insert(fight.frame);
        }
        let Some(start) = dash_start else { continue };
        let Some(row) = reference["rows"].as_array().unwrap().iter().find(|row| row["frame"].as_u64() == Some(fight.frame - start)) else { continue };
        for seat in 0..2 {
            let visible = fight.displayed(seat);
            assert_eq!(visible.mot.f as u64, row["motions"][seat][1].as_u64().unwrap(), "frame {} seat {seat}", fight.frame - start);
            assert_eq!(s.info(seat, &visible.mot.name).unwrap().id as u64, row["motions"][seat][0].as_u64().unwrap());
            let expected = glam::Vec3::from_array(std::array::from_fn(|axis| row["hips"][seat][axis].as_f64().unwrap() as f32));
            let tolerance = if row["motions"][0][0] == 416 { 0.0015 } else { 0.004 };
            assert!(s.hips(seat, visible).distance(expected) < tolerance, "relative frame {} seat {seat}", fight.frame - start);
        }
        checked += 1;
    }
    assert_eq!(checked, 34);
}

#[test]
fn goh_blocked_kick_followup_keeps_original_contact_window() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_guard_follow.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 14).unwrap(), 14);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 66).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    for _ in 0..260 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 6059 {
            start.get_or_insert(fight.frame);
        }
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = reference["rows"].as_array().unwrap().iter().find(|r| r[0].as_u64() == Some(frame)) else { continue };
        for (seat, f) in fight.f.iter().enumerate().take(if frame >= 29 { 2 } else { 1 }) {
            let offset = if seat == 0 { 1 } else { 4 };
            assert_eq!(s.info(seat, &f.mot.name).unwrap().id, row[offset].as_u64().unwrap() as u32, "seat {seat} motion at {frame}");
            assert_eq!(f.mot.f as u64, row[offset + 1].as_u64().unwrap(), "seat {seat} animation at {frame}");
        }
        assert_eq!(fight.f[0].move_memory.numbers[0], row[3].as_u64().unwrap() as u16, "identity at {frame}");
        checked += 1;
    }
    assert!(checked >= 200, "only checked {checked} original frames");
}

#[test]
fn command_ground_attacks_target_knockdowns_and_play_hit_continuations() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_ground_attacks.json")).unwrap();
    for exercise in reference["exercises"].as_array().unwrap() {
        let id = exercise["id"].as_u64().unwrap() as u16;
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 14).unwrap(), 14);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut checked = 0;
        let mut reacted = false;
        let rows = exercise["rows"].as_array().unwrap();
        let entry = rows.iter().find(|r| r[1] != rows[0][1]).unwrap();
        let mut entry_frame = None;
        for _ in 0..220 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            if s.info(0, &fight.f[0].mot.name).unwrap().id == entry[1].as_u64().unwrap() as u32 {
                entry_frame.get_or_insert(fight.frame);
            }
            let Some(entry_frame) = entry_frame else { continue };
            // Align the first authored input, independently of the UI task's
            // entry frame. Every subsequent motion still has exact timing.
            let reference_frame = fight.frame - entry_frame + entry[0].as_u64().unwrap();
            let Some(row) = rows.iter().find(|r| r[0].as_u64() == Some(reference_frame)) else { continue };
            let start = if id == 112 { 134 } else { 83 };
            if reference_frame < start {
                continue;
            }
            let f = &fight.f[0];
            assert_eq!(s.info(0, &f.mot.name).unwrap().id, row[1].as_u64().unwrap() as u32, "command {id} motion at {}", fight.frame);
            assert_eq!(f.mot.f as u64, row[2].as_u64().unwrap(), "command {id} animation at {}", fight.frame);
            assert_eq!(f.move_memory.numbers[0], row[3].as_u64().unwrap() as u16, "command {id} identity at {}", fight.frame);
            let opponent = &fight.f[1];
            reacted |= s.info(1, &opponent.mot.name).unwrap().id == if id == 112 { 536 } else { 764 };
            assert_ne!(opponent.state, State::Rising, "passive dummy recovered during command {id}");
            checked += 1;
        }
        assert!(checked >= 75 && reacted, "command {id}: {checked} frames, correct prone reaction {reacted}");
    }
    // The temporary crouching portion of the stagger excludes a ground
    // attack, even though its motion still carries the knockdown bit.
    let stagger = s.info(1, "VFX_MID_YORODOWN60").unwrap();
    assert!(stagger.ground_target_at(29));
    assert!(!stagger.ground_target_at(30));
    assert!(!stagger.ground_target_at(39));
    assert!(stagger.ground_target_at(40));
}

#[test]
fn pai_reverses_the_dummy_catch_with_her_damaging_counter_throw() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["PAI", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_pai_counter_throw.json")).unwrap();
    let rows = reference["rows"].as_array().unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 5).unwrap(), 5);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 171).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut recognized = false;
    for _ in 0..300 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 3514 {
            start.get_or_insert(fight.frame);
        }
        recognized |= fight.f[0].move_memory.numbers[0] == 171;
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = rows.get(frame as usize) else { break };
        for (seat, f) in fight.f.iter().enumerate() {
            if seat == 1 && frame < reference["opponent_start"].as_u64().unwrap() {
                continue;
            }
            assert_eq!([s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64], [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()], "Pai 171 seat {seat} frame {frame}");
        }
        assert_eq!(fight.f[1].damage_taken, row[5].as_u64().unwrap(), "damage at {frame}");
        checked += 1;
    }
    assert_eq!(checked, rows.len());
    assert!(recognized);
    assert_eq!(fight.f[1].damage_taken, 20);
    assert_eq!(fight.f[0].damage_taken, 0, "the counter cancels the old throw's pending impact");
}

#[test]
fn vanessa_guard_chords_and_kick_catches_keep_original_animation_timing() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["BLK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_vanessa_guard_catches.json")).unwrap();
    for exercise in reference["exercises"].as_array().unwrap() {
        let id = exercise["id"].as_u64().unwrap() as u16;
        let rows = exercise["rows"].as_array().unwrap();
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 12).unwrap(), 12);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut checked = 0;
        let mut recognized = false;
        let mut heading = None;
        let mut previous_dummy = None;
        for _ in 0..500 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            if s.info(0, &fight.f[0].mot.name).unwrap().id as u64 == rows[0][1].as_u64().unwrap() && fight.f[0].mot.f as u64 == rows[0][2].as_u64().unwrap() {
                start.get_or_insert(fight.frame);
            }
            recognized |= fight.f[0].move_memory.numbers[0] == id;
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = rows.get(frame as usize) else { break };
            if matches!(id, 94 | 96) && frame < if id == 94 { 27 } else { 30 } {
                let locked = *heading.get_or_insert(fight.f[0].yaw);
                assert!((fight.f[0].yaw - locked).abs() < 0.0001, "Vanessa {id} turned during its authored facing lock at {frame}");
                let hips = s.hips(1, &fight.f[1]);
                if let Some((previous_motion, previous_hips)) = previous_dummy {
                    if previous_motion == 416 && s.info(1, &fight.f[1].mot.name).unwrap().id == 6412 {
                        assert!(hips.distance(previous_hips) < 0.15, "dash-to-walk reapplied the accumulated root displacement");
                    }
                }
                previous_dummy = Some((s.info(1, &fight.f[1].mot.name).unwrap().id, hips));
            }
            for (seat, f) in fight.f.iter().enumerate() {
                if seat == 1 && frame < exercise["opponent_start"].as_u64().unwrap() {
                    continue;
                }
                assert_eq!(
                    [s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64],
                    [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()],
                    "Vanessa {id} seat {seat} frame {frame}"
                );
            }
            checked += 1;
        }
        assert_eq!(checked, rows.len(), "Vanessa {id}");
        assert!(recognized, "Vanessa {id}");
    }
}

#[test]
fn wolf_ground_kick_selects_the_falling_target_and_plays_its_hit_followup() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["WOL", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_wolf_ground_kick.json")).unwrap();
    let rows = reference["rows"].as_array().unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 9).unwrap(), 9);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 135).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut recognized = false;
    for _ in 0..300 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 4750 {
            start.get_or_insert(fight.frame);
        }
        recognized |= fight.f[0].move_memory.numbers[0] == 135;
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = rows.get(frame as usize) else { break };
        for (seat, f) in fight.f.iter().enumerate() {
            if seat == 1 && frame < reference["opponent_start"].as_u64().unwrap() {
                continue;
            }
            assert_eq!(
                [s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64],
                [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()],
                "Wolf 135 seat {seat} frame {frame}"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, rows.len());
    assert!(recognized);
    assert_eq!(fight.f[1].damage_taken, 43, "opening kick 25, ground kick 18");
}

#[test]
fn lau_buffers_his_ground_jump_past_an_inapplicable_timed_window() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["LAU", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_lau_ground_followup.json")).unwrap();
    let rows = reference["rows"].as_array().unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 2).unwrap(), 2);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 122).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut recognized = false;
    for _ in 0..350 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 2915 {
            start.get_or_insert(fight.frame);
        }
        recognized |= fight.f[0].move_memory.numbers[0] == 122;
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = rows.get(frame as usize) else { break };
        for (seat, f) in fight.f.iter().take(1).enumerate() {
            assert_eq!([s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64], [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()], "Lau 122 seat {seat} frame {frame}");
        }
        checked += 1;
    }
    assert_eq!(checked, rows.len());
    assert!(recognized);
}

#[test]
fn kage_roll_preserves_the_buffered_half_circle_followup() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["KAG", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_kage_roll_followup.json")).unwrap();
    let rows = reference["rows"].as_array().unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 7).unwrap(), 7);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 94).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut recognized = false;
    for _ in 0..350 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 2487 {
            start.get_or_insert(fight.frame);
        }
        recognized |= fight.f[0].move_memory.numbers[0] == 94;
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = rows.get(frame as usize) else { break };
        for (seat, f) in fight.f.iter().take(1).enumerate() {
            assert_eq!([s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64], [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()], "Kage 94 seat {seat} frame {frame}");
        }
        checked += 1;
    }
    assert_eq!(checked, rows.len());
    assert!(recognized);
}

#[test]
fn kage_stance_reversal_starts_early_and_returns_to_jumonji() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["KAG", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_kage_stance_reversal.json")).unwrap();
    let rows = reference["rows"].as_array().unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 7).unwrap(), 7);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 137).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut recognized = false;
    for _ in 0..350 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 2704 {
            start.get_or_insert(fight.frame);
        }
        recognized |= fight.f[0].move_memory.numbers[0] == 137;
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = rows.get(frame as usize) else { break };
        for (seat, f) in fight.f.iter().enumerate() {
            assert_eq!(
                [s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64],
                [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()],
                "Kage 137 seat {seat} frame {frame}"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, rows.len());
    assert!(recognized);
}

#[test]
fn shun_back_punch_automatically_enters_his_drink_gated_throw() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["SHN", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_shun_hit_throw.json")).unwrap();
    let rows = reference["rows"].as_array().unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 3).unwrap(), 3);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 195).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut recognized = false;
    let mut damage_at_entry = 0;
    for _ in 0..350 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 4436 && start.is_none() {
            damage_at_entry = fight.f[1].damage_taken;
            start = Some(fight.frame);
        }
        recognized |= fight.f[0].move_memory.numbers[0] == 195;
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = rows.get(frame as usize) else { break };
        for (seat, f) in fight.f.iter().enumerate() {
            assert_eq!(
                [s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64],
                [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()],
                "Shun 195 seat {seat} frame {frame}"
            );
        }
        assert_eq!(fight.f[1].damage_taken - damage_at_entry, row[5].as_u64().unwrap(), "damage at {frame}");
        checked += 1;
    }
    assert_eq!(checked, rows.len());
    assert!(recognized);
    assert_eq!(fight.f[1].damage_taken - damage_at_entry, 38, "27 scripted damage and 11 base damage at ten drinks");
}

#[test]
fn wolf_shining_wizard_continues_the_knee_catch_as_a_paired_throw() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["WOL", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_wolf_shining_wizard.json")).unwrap();
    let rows = reference["rows"].as_array().unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 9).unwrap(), 9);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 125).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut recognized = false;
    for _ in 0..350 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 4753 {
            start.get_or_insert(fight.frame);
        }
        recognized |= fight.f[0].move_memory.numbers[0] == 125;
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = rows.get(frame as usize) else { break };
        for (seat, f) in fight.f.iter().enumerate() {
            assert_eq!(
                [s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64],
                [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()],
                "Wolf 125 seat {seat} frame {frame}"
            );
        }
        assert_eq!(fight.f[1].damage_taken, row[5].as_u64().unwrap(), "damage at {frame}");
        checked += 1;
    }
    assert_eq!(checked, rows.len());
    assert!(recognized);
    assert_eq!(fight.f[1].damage_taken, 64, "15 + half the caught 8-damage punch, then 45");
}

#[test]
fn leaping_throw_entries_and_paired_playback_match_original_motion_counters() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_leaping_throws.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let character = case["character"].as_u64().unwrap() as usize;
        let dir = case["dir"].as_str().unwrap();
        let id = case["exercise"].as_u64().unwrap() as u16;
        let rows = case["rows"].as_array().unwrap();
        let s = setup([dir, "DUR"], "TRA1").unwrap();
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), character).unwrap(), character);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut checked = 0;
        let mut recognized = false;
        for _ in 0..350 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            if u64::from(s.info(0, &fight.f[0].mot.name).unwrap().id) == rows[0][1].as_u64().unwrap() {
                start.get_or_insert(fight.frame);
            }
            recognized |= fight.f[0].move_memory.numbers[0] == id;
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = rows.get(frame as usize) else { break };
            for (seat, fighter) in fight.f.iter().enumerate() {
                if seat == 1 && frame < case["paired_start"].as_u64().unwrap() {
                    continue; // neutral idle phase depends on UI entry
                }
                assert_eq!(
                    [s.info(seat, &fighter.mot.name).unwrap().id as u64, fighter.mot.f as u64],
                    [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()],
                    "{dir} leaping throw {id}, seat {seat}, frame {frame}"
                );
            }
            checked += 1;
        }
        assert_eq!(checked, rows.len());
        assert!(recognized, "{dir} {id}");
    }
}

#[test]
fn wolf_response_walk_uses_the_distance_before_switching_exercises() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["WOL", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 9).unwrap(), 9);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 77).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    // US Evolution saves for Wolf 77..80. Each has response preset 30.
    // Dural walks in from the standard start only on the first exercise.
    for (id, ticks, motion, counter) in [(77, 21, 6412, 18), (78, 22, 6393, 23), (79, 22, 6393, 23), (80, 22, 6393, 23)] {
        if id != 77 {
            training.input(vf4::training::Input::Horizontal(1));
        }
        assert_eq!(training.current().id, id);
        for _ in 0..ticks {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
        }
        let f = &fight.f[1];
        assert_eq!((s.info(1, &f.mot.name).unwrap().id, f.mot.f as u32), (motion, counter), "Wolf {id}");
    }
}

#[test]
fn akira_deflection_followups_accept_pre_contact_input_at_original_attack_timing() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["AKI", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_akira_deflections.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let id = case["exercise"].as_u64().unwrap() as u16;
        let rows = case["rows"].as_array().unwrap();
        for cycle in [false, true] {
            if cycle && id != 106 {
                continue;
            }
            let mut training = Training::new(Commands::load(std::path::Path::new(&root), 0).unwrap(), 0);
            let selected = training.commands.entries.iter().position(|e| e.id == id).unwrap();
            // Exercise the shoulder-change path separately from starting a list item.
            training.exercise = if cycle { selected - 1 } else { selected };
            training.page = Page::List;
            training.input(vf4::training::Input::Confirm);
            if cycle {
                training.input(vf4::training::Input::Horizontal(1));
            }
            assert_eq!(training.current().id, id);
            let mut fight = Fight::training(&s);
            let mut start = None;
            let mut checked = 0;
            let mut recognized = false;
            for _ in 0..200 {
                let pads = training.before(&s, &mut fight, Buttons::default());
                fight.step(&s, pads);
                // SLUS-20616 saves during the countdown, before the fixture
                // starts. F+0x8c/94 are the horizontal motion centres.
                if let Some((counter, x, z)) = match (id, cycle, fight.frame) {
                    (71, false, 13) => Some((10, 0.49717, -0.04225)),
                    (106, true, 14) => Some((11, 0.45874, -0.04426)),
                    _ => None,
                } {
                    assert!(training.show_countdown_help());
                    assert_eq!(training.opponent_countdown(), Some(3));
                    let victim = &fight.f[1];
                    assert_eq!((s.info(1, &victim.mot.name).unwrap().id, victim.mot.f as u32), (6412, counter));
                    let hip = s.hips(1, victim);
                    assert!((hip.x - x).hypot(hip.z - z) < 0.004, "Akira {id} approach at {hip:?}");
                }
                let f = &fight.f[0];
                let motion = s.info(0, &f.mot.name).unwrap().id;
                if u64::from(motion) == rows[0][1].as_u64().unwrap() {
                    start.get_or_insert(fight.frame);
                }
                recognized |= f.move_memory.numbers[0] == id;
                let Some(start) = start else { continue };
                let frame = fight.frame - start;
                let Some(row) = rows.get(frame as usize) else { break };
                assert_eq!([motion as u64, f.mot.f as u64], [row[1].as_u64().unwrap(), row[2].as_u64().unwrap()], "Akira {id} at {frame}");
                // The PS2 sample for 106 enters via R2. Also cover direct
                // list entry from the first paired frame of the follow-up.
                if id == 71 || cycle || frame >= 42 {
                    let victim = fight.displayed(1);
                    assert_eq!([s.info(1, &victim.mot.name).unwrap().id as u64, victim.mot.f.round() as u64], [row[3].as_u64().unwrap(), row[4].as_u64().unwrap()], "Akira {id} opponent at {frame}");
                }
                checked += 1;
            }
            assert_eq!(checked, rows.len());
            assert!(recognized, "Akira {id}");
        }
    }
}

#[test]
fn chained_throws_keep_inputs_buffered_before_grab_contact() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    for (character, dir, exercises) in [(4, "JEF", &[104, 105, 106, 107][..]), (9, "WOL", &[88, 94][..]), (12, "BLK", &[167, 168][..])] {
        let s = setup([dir, "DUR"], "TRA1").unwrap();
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), character).unwrap(), character);
        for &id in exercises {
            training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
            training.page = Page::List;
            training.input(vf4::training::Input::Confirm);
            let mut fight = Fight::training(&s);
            let mut recognized = false;
            for _ in 0..300 {
                let pads = training.before(&s, &mut fight, Buttons::default());
                fight.step(&s, pads);
                training.after(&fight.f[0].move_memory);
                if fight.f[0].move_memory.numbers[0] == id {
                    recognized = true;
                    break;
                }
            }
            assert!(recognized, "{dir} throw continuation {id} lost its startup input");
        }
    }
}

#[test]
fn akira_one_frame_knee_matches_original_guard_attack_and_recovery() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["AKI", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_akira_one_frame_knee.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 0).unwrap(), 0);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 60).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut recognized = false;
    for _ in 0..100 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        let f = &fight.f[0];
        let motion = s.info(0, &f.mot.name).unwrap().id;
        if motion == 1221 {
            start.get_or_insert(fight.frame);
        }
        recognized |= f.move_memory.numbers[0] == 60;
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = reference["rows"].as_array().unwrap().get(frame as usize) else { break };
        assert_eq!([motion as u64, f.mot.f as u64], [row[1].as_u64().unwrap(), row[2].as_u64().unwrap()], "one-frame knee at {frame}");
        checked += 1;
    }
    assert_eq!(checked, reference["rows"].as_array().unwrap().len());
    assert!(recognized);
}

#[test]
fn aoi_changes_throw_direction_during_the_grab_startup() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["AOI", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_aoi_throw_change.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 10).unwrap(), 10);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 99).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    for _ in 0..150 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 1777 {
            start.get_or_insert(fight.frame);
        }
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = reference["rows"].as_array().unwrap().iter().find(|r| r[0].as_u64() == Some(frame)) else { continue };
        for (seat, f) in fight.f.iter().enumerate() {
            if seat == 1 && frame < 8 {
                continue; // neutral idle phase depends on entering the demo
            }
            assert_eq!(
                [s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64],
                [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()],
                "directional throw, seat {seat}, frame {frame}"
            );
        }
        if (8..72).contains(&frame) {
            assert_eq!(fight.f[0].move_memory.numbers[0], 99);
        }
        checked += 1;
    }
    assert_eq!(checked, reference["rows"].as_array().unwrap().len());
}

#[test]
fn aoi_ground_reversals_match_original_paired_motion_counters() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["AOI", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_ground_reversals.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let id = case["exercise"].as_u64().unwrap() as u16;
        let rows = case["rows"].as_array().unwrap();
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 10).unwrap(), 10);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut checked = 0;
        for _ in 0..300 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            if s.info(0, &fight.f[0].mot.name).unwrap().id as u64 == rows[0][1].as_u64().unwrap() {
                start.get_or_insert(fight.frame);
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = rows.get(frame as usize) else { break };
            for (seat, f) in fight.f.iter().enumerate() {
                assert_eq!(
                    [s.info(seat, &f.mot.name).unwrap().id as u64, f.mot.f as u64],
                    [row[1 + seat * 2].as_u64().unwrap(), row[2 + seat * 2].as_u64().unwrap()],
                    "ground reversal {id}, seat {seat}, frame {frame}"
                );
            }
            assert_eq!(fight.f[0].move_memory.numbers[0], id);
            checked += 1;
        }
        assert_eq!(checked, rows.len(), "ground reversal {id} did not complete");
    }
}

#[test]
fn aoi_ground_input_waits_for_stun_and_requires_the_supine_pose() {
    use kumite_game::virtua_fighter::vf4::ctrl::{View, Vm};
    let Some(s) = setup(["AOI", "DUR"], "TRA1") else { return };
    for (allowed, face_down, back) in [(true, false, false), (true, false, true), (false, false, false), (true, true, false), (true, true, true)] {
        let mut vm = Vm::default();
        let mut me = View { down: true, ground_commands: allowed, face_down, back_turned: back, stun: 3, len: 70, ..Default::default() };
        let opponent = View::default();
        assert_eq!(vm.frame(&s.scripts[0], 6, &me, &opponent, true, true), None);
        assert_eq!(vm.frame(&s.scripts[0], 6, &me, &opponent, true, true), None);
        me.stun = 1;
        assert_eq!(vm.frame(&s.scripts[0], 0, &me, &opponent, true, true), None);
        me.stun = 0;
        let expected = (allowed && !face_down).then_some(0x1400_0000 | if back { 1694 } else { 1693 });
        assert_eq!(vm.frame(&s.scripts[0], 0, &me, &opponent, true, true), expected, "allowed={allowed}, face_down={face_down}, back={back}");
    }
    for name in ["AOI_ATM_HD_MISS_01", "AOI_ATM_FT_MISS_01"] {
        let motion = s.info(0, name).unwrap();
        assert!(!motion.ground_target_at(0));
        assert!(motion.ground_target_at(1));
        assert!(motion.ground_target_at(29));
        assert!(!motion.ground_target_at(30));
        assert!(!motion.ground_target_at(65));
    }
}

#[test]
fn jeffry_hit_throws_and_dummy_duck_match_original_motion_counters() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JEF", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_jeffry_hit_throws.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let id = case["exercise"].as_u64().unwrap() as u16;
        let rows = case["rows"].as_array().unwrap();
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 4).unwrap(), 4);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut checked = 0;
        let mut recognized = false;
        for _ in 0..380 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            let actor = &fight.f[0];
            let motion = s.info(0, &actor.mot.name).unwrap().id as u64;
            recognized |= actor.move_memory.numbers[0] == id;
            if motion == case["initial_motion"].as_u64().unwrap() {
                start.get_or_insert(fight.frame);
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = rows.get(frame as usize) else { break };
            assert_eq!([motion, actor.mot.f as u64], [row[1].as_u64().unwrap(), row[2].as_u64().unwrap()], "exercise {id} actor at {frame}");
            if let Some(victim) = row[3].as_array() {
                let f = &fight.f[1];
                assert_eq!([s.info(1, &f.mot.name).unwrap().id as u64, f.mot.f as u64], [victim[0].as_u64().unwrap(), victim[1].as_u64().unwrap()], "exercise {id} victim at {frame}");
            }
            checked += 1;
        }
        assert_eq!(checked, rows.len());
        assert!(recognized, "hit throw {id} was not recognized");
    }
}

#[test]
fn running_combination_buttons_preserve_run_and_authored_down_recovery() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_running_combinations.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let s = setup([case["bank"].as_str().unwrap(), "DUR"], "TRA1").unwrap();
        let character = case["character"].as_u64().unwrap() as usize;
        let id = case["exercise"].as_u64().unwrap() as u16;
        let rows = case["rows"].as_array().unwrap();
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), character).unwrap(), character);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut checked = 0;
        let mut recognized = false;
        let mut run = None;
        for _ in 0..170 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            let f = &fight.f[0];
            let motion = s.info(0, &f.mot.name).unwrap().id;
            recognized |= f.move_memory.numbers[0] == id;
            if motion == 416 {
                start.get_or_insert(fight.frame);
            }
            if motion == 468 && f.mot.f == 4.0 {
                run = Some(fight.clone());
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = rows.get(frame as usize) else { break };
            assert_eq!(motion as u64, row[1].as_u64().unwrap(), "exercise {id} motion at {frame}");
            assert_eq!(f.mot.f as u64, row[2].as_u64().unwrap(), "exercise {id} counter at {frame}");
            assert_eq!(f.stun as u64, row[3].as_u64().unwrap(), "exercise {id} down-stun at {frame}");
            checked += 1;
        }
        assert_eq!(checked, rows.len());
        assert!(recognized, "running attack {id} was not recognized");
        // Guard by itself must still brake the run; it is only combined
        // attack buttons that keep it alive for CTRL's combining frame.
        let mut run = run.unwrap();
        let right = run.toward_right(0);
        run.step(&s, [Buttons { right, left: !right, g: true, ..Default::default() }, Buttons::default()]);
        assert_ne!(s.info(0, &run.f[0].mot.name).unwrap().id, 468);
    }
}

#[test]
fn jacky_feint_and_reverse_combinations_match_original_counters() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JAK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_jacky_feint.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let id = case["exercise"].as_u64().unwrap() as u16;
        let rows = case["rows"].as_array().unwrap();
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 6).unwrap(), 6);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut checked = 0;
        let mut recognized = false;
        for _ in 0..150 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            let f = &fight.f[0];
            let motion = s.info(0, &f.mot.name).unwrap().id;
            recognized |= f.move_memory.numbers[0] == id;
            if u64::from(motion) == case["initial_motion"].as_u64().unwrap() {
                start.get_or_insert(fight.frame);
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = rows.get(frame as usize) else { break };
            assert_eq!(motion as u64, row[1].as_u64().unwrap(), "exercise {id} motion at {frame}");
            assert_eq!(f.mot.f as u64, row[2].as_u64().unwrap(), "exercise {id} counter at {frame}");
            checked += 1;
        }
        assert_eq!(checked, rows.len());
        assert!(recognized, "exercise {id} was not recognized");
    }
}

#[test]
fn brad_counter_grabs_follow_original_guard_transitions_and_clinch_timing() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["MUE", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_brad_counter_grabs.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let id = case["command"].as_u64().unwrap() as u16;
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 15).unwrap(), 15);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut checked = 0;
        let mut started = false;
        let mut recognized = false;
        let rows = case["rows"].as_array().unwrap();
        for _ in 0..220 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            let motion = s.info(0, &fight.f[0].mot.name).unwrap().id;
            started |= u64::from(motion) == case["initial_motion"].as_u64().unwrap() && fight.f[0].mot.f == 1.0;
            recognized |= fight.f[0].move_memory.numbers[0] == id;
            if !started {
                continue;
            }
            let row = &rows[checked];
            assert_eq!(u64::from(motion), row[1].as_u64().unwrap(), "command {id}, actor frame {checked}");
            assert_eq!(fight.f[0].mot.f, row[2].as_f64().unwrap() as f32, "command {id}, actor counter {checked}");
            if let Some(victim) = row[3].as_array() {
                assert_eq!(u64::from(s.info(1, &fight.f[1].mot.name).unwrap().id), victim[0].as_u64().unwrap(), "command {id}, victim frame {checked}");
                assert_eq!(fight.f[1].mot.f, victim[1].as_f64().unwrap() as f32, "command {id}, victim counter {checked}");
            }
            checked += 1;
            if checked == rows.len() {
                break;
            }
        }
        assert_eq!(checked, rows.len(), "unreached frames for command {id}");
        assert!(recognized, "clinch continuation {id} was not recognized");
    }
}

#[test]
fn command_jump_attacks_follow_original_release_and_landing_timing() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_jump.json")).unwrap();
    for exercise in reference["exercises"].as_array().unwrap() {
        let id = exercise["id"].as_u64().unwrap() as u16;
        let character = exercise["character"].as_u64().unwrap_or(14) as usize;
        let s = setup([exercise["player"].as_str().unwrap_or("JDK"), "DUR"], "TRA1").unwrap();
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), character).unwrap(), character);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut rows = exercise["rows"].as_array().unwrap().iter().peekable();
        let mut errors = Vec::new();
        for _ in 0..180 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            let motion = s.info(0, &fight.f[0].mot.name).unwrap().id;
            if motion == exercise["initial_motion"].as_u64().unwrap_or(482) as u32 {
                start.get_or_insert(fight.frame);
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = rows.peek() else { break };
            if row[0].as_u64().unwrap() != frame {
                continue;
            }
            let f = &fight.f[0];
            if let Some(head) = exercise["opponent_head"].as_array().and_then(|rows| rows.iter().find(|row| row[0].as_u64() == Some(frame))) {
                let sphere = &s.fighters[1].spheres[3];
                let joint = s.fighters[1].joints.iter().position(|j| j.name == sphere.joint).unwrap();
                let actual = s.pose(1, &fight.f[1])[joint].transform_point3(glam::Vec3::from(sphere.offset));
                let expected = glam::Vec3::new(head[1].as_f64().unwrap() as f32, head[2].as_f64().unwrap() as f32, head[3].as_f64().unwrap() as f32);
                if actual.distance(expected) > 0.008 {
                    errors.push(format!("{id} tracked head at {frame}: {actual} / {expected}"));
                }
            }
            if motion != row[1].as_u64().unwrap() as u32
                || f.mot.f.floor() != row[2].as_u64().unwrap() as f32
                || f.air != row[3].as_bool().unwrap()
                || f.move_memory.numbers[0] != row[4].as_u64().unwrap() as u16
            {
                errors.push(format!("{id} frame {frame}: {motion}/{} air {} command {}, expected {row}", f.mot.f, f.air, f.move_memory.numbers[0]));
            }
            if let Some(sample) = exercise["tracking"].as_array().and_then(|rows| rows.iter().find(|row| row["frame"].as_u64() == Some(frame))) {
                for seat in 0..2 {
                    let expected: [f32; 3] = serde_json::from_value(sample["hips"][seat].clone()).unwrap();
                    let actual = s.hips(seat, &fight.f[seat]);
                    if actual.distance(expected.into()) > 0.02 {
                        errors.push(format!("{id} tracking hips at {frame}, seat {seat}: {actual} / {expected:?}"));
                    }
                }
                let yaw = -(sample["yaw"].as_u64().unwrap() as u16 as i16 as f32) * core::f32::consts::TAU / 65536.0;
                if (f.yaw - yaw).sin().abs() > 0.016 {
                    errors.push(format!("{id} tracking yaw at {frame}: {} / {yaw}", f.yaw));
                }
            }
            // Original +0x98 is a displayed hips position during flight,
            // while its grounded value is the floor anchor.
            if f.air && row[3].as_bool().unwrap() {
                assert!((s.hips(0, f).y - f.pos.y).abs() < 0.002, "{id} posed hips detached from flight anchor at {frame}");
                if (f.pos.y - row[5].as_f64().unwrap() as f32).abs() >= 0.002 {
                    errors.push(format!("{id} height at {frame}: {} / {}", f.pos.y, row[5]));
                }
                if let (Some(x), Some(z)) = (row[6].as_f64(), row[7].as_f64()) {
                    if (f.pos.x - x as f32).hypot(f.pos.z - z as f32) > 0.025 {
                        errors.push(format!("{id} travel at {frame}: {}, {} / {x}, {z}", f.pos.x, f.pos.z));
                    }
                }
            }
            rows.next();
        }
        assert_eq!(rows.count(), 0, "unreached reference rows for {id}");
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
}

#[test]
fn wolf_low_reversal_checks_facing_instead_of_rejecting_crouch() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["WOL", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_low_reversal.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 9).unwrap(), 9);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 124).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    for _ in 0..220 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        let id = s.info(0, &fight.f[0].mot.name).unwrap().id;
        if id == 4861 {
            start.get_or_insert(fight.frame);
        }
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = reference["rows"].as_array().unwrap().get(frame as usize) else { break };
        assert_eq!(id, row[1].as_u64().unwrap() as u32, "motion at {frame}");
        assert_eq!(fight.f[0].mot.f as u64, row[2].as_u64().unwrap(), "animation at {frame}");
        assert_eq!(fight.f[0].crouch, row[3].as_bool().unwrap(), "posture at {frame}");
        assert_eq!(fight.f[0].move_memory.numbers[0], row[4].as_u64().unwrap() as u16, "command at {frame}");
        assert_eq!(fight.f[0].hp, row[7].as_i64().unwrap() as i32, "HP at {frame}");
        if id == 4753 {
            assert_eq!(s.info(1, &fight.f[1].mot.name).unwrap().id, row[5].as_u64().unwrap() as u32, "receiver at {frame}");
            assert_eq!(fight.f[1].mot.f as u64, row[6].as_u64().unwrap(), "receiver animation at {frame}");
        }
        checked += 1;
    }
    assert_eq!(checked, reference["rows"].as_array().unwrap().len());
}

#[test]
fn crouch_to_forward_punch_matches_original_posture_and_transition() {
    let Some(s) = setup(["AKI", "DUR"], "TRA1") else { return };
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_crouch.json")).unwrap();
    let mut fight = Fight::training(&s);
    let pads = reference["pad_steps"].as_array().unwrap().iter().flat_map(|step| {
        let bits = step[0].as_u64().unwrap();
        std::iter::repeat_n(Buttons { down: bits & 64 != 0, right: bits & 16 != 0, p: bits & 2 != 0, ..Default::default() }, step[1].as_u64().unwrap() as usize)
    });
    for (pad, row) in pads.zip(reference["rows"].as_array().unwrap()) {
        fight.step(&s, [pad, Buttons::default()]);
        let f = &fight.f[0];
        assert_eq!(s.info(0, &f.mot.name).unwrap().id, row[1].as_u64().unwrap() as u32, "motion at frame {}", fight.frame);
        assert_eq!(f.mot.f, row[2].as_u64().unwrap() as f32, "animation frame at {}", fight.frame);
        assert_eq!(f.crouch, row[3].as_bool().unwrap(), "posture at frame {}", fight.frame);
        assert_eq!(f.move_memory.numbers[0], row[4].as_u64().unwrap() as u16, "move number at frame {}", fight.frame);
    }
}

#[test]
fn brad_three_knee_hold_matches_original_counter_and_pairs() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["MUE", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_brad_hold.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 15).unwrap(), 15);
    training.exercise = 105;
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    for _ in 0..400 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        let ids = [0, 1].map(|i| s.info(i, &fight.f[i].mot.name).unwrap().id);
        if ids[0] == 6169 {
            start.get_or_insert(fight.frame);
        }
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = reference["rows"].as_array().unwrap().get(frame as usize) else { break };
        for seat in 0..2 {
            assert_eq!(ids[seat], row[1 + seat * 2].as_u64().unwrap() as u32, "frame {frame}, seat {seat}, log {:?}", fight.log);
            if !matches!(ids[seat], 6116 | 318) {
                assert_eq!(fight.f[seat].mot.f as u64, row[2 + seat * 2].as_u64().unwrap(), "frame {frame}, seat {seat}");
            }
            assert_eq!(fight.f[seat].rotation_counter as u64, row[5 + seat].as_u64().unwrap(), "frame {frame}, seat {seat}");
        }
        checked += 1;
    }
    assert_eq!(checked, reference["rows"].as_array().unwrap().len());
}

#[test]
fn goh_clinch_inputs_and_release_follow_the_original_pairs() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_clinch.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let command = case["exercise"].as_u64().unwrap() as u16;
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 14).unwrap(), 14);
        training.exercise = training.commands.entries.iter().position(|e| e.id == command).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut checked = 0;
        let mut recognized = false;
        for _ in 0..250 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            recognized |= fight.f[0].move_memory.numbers[0] == command;
            let ids = [0, 1].map(|i| s.info(i, &fight.f[i].mot.name).unwrap().id);
            if ids[0] == 5966 {
                start.get_or_insert(fight.frame);
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = case["rows"].as_array().unwrap().get(frame as usize) else { break };
            for seat in 0..2 {
                assert_eq!(ids[seat], row[1 + seat * 2].as_u64().unwrap() as u32, "command {command} frame {frame}, seat {seat}, log {:?}", fight.log);
                assert_eq!(fight.f[seat].mot.f as u64, row[2 + seat * 2].as_u64().unwrap(), "command {command} frame {frame}, seat {seat}");
            }
            checked += 1;
        }
        assert!(recognized, "exercise {command}");
        assert_eq!(checked, case["rows"].as_array().unwrap().len());
    }
}

#[test]
fn goh_counter_hit_followup_starts_both_throw_roles_like_ps2() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_counter.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 14).unwrap(), 14);
    training.exercise = 36;
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut counter_hits = 0;
    for _ in 0..100 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        counter_hits += fight.contacts.iter().filter(|c| c.kind == vf4::sound::ContactKind::Hit { counter: true }).count();
        let ids = [0, 1].map(|i| s.info(i, &fight.f[i].mot.name).unwrap().id);
        if ids[0] == 5943 {
            start.get_or_insert(fight.frame);
        }
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = reference["rows"].as_array().unwrap().get(frame as usize) else { break };
        assert_eq!([ids[0], fight.f[0].mot.f as u32], [row[1].as_u64().unwrap() as u32, row[2].as_u64().unwrap() as u32], "player at {frame}");
        // The contact tick still displays the kick even though the hit
        // has already resolved. The paired throw begins on the next tick.
        let visible = fight.displayed(1);
        let motion = s.info(1, &visible.mot.name).unwrap().id;
        assert_eq!([motion, visible.mot.f as u32], [row[3].as_u64().unwrap() as u32, row[4].as_u64().unwrap() as u32], "opponent at {frame}");
        if frame >= 24 {
            assert_eq!(fight.f[0].state, State::Throw);
            assert_eq!(fight.f[1].state, State::Thrown);
        }
        checked += 1;
    }
    assert_eq!(checked, 60);
    assert_eq!(counter_hits, 1);
    assert_eq!(fight.f[0].move_memory.numbers[0], 68);
}

#[test]
fn goh_deflects_the_training_attack_and_grabs_the_stagger_like_ps2() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_sabaki.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 14).unwrap(), 14);
    training.exercise = 28;
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    let mut deflections = 0;
    for _ in 0..150 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        for contact in &fight.contacts {
            assert_eq!(contact.kind, vf4::sound::ContactKind::Deflect);
            let cues = vf4::sound::contact_cues(contact, s.info(contact.actor, &contact.motion).unwrap(), [14, 13], &serde_json::Value::Null);
            assert_eq!(cues, vec![vf4::sound::Cue { source: vf4::sound::Source::Shared, id: 814 }], "PCSX2 captured sound 814 on port 1");
            deflections += 1;
        }
        let ids = [0, 1].map(|i| s.info(i, &fight.f[i].mot.name).unwrap().id);
        if ids[0] == 5961 {
            start.get_or_insert(fight.frame);
        }
        let Some(start) = start else { continue };
        let Some(row) = reference["rows"].as_array().unwrap().get((fight.frame - start) as usize) else { break };
        let actual = [(fight.frame - start) as u32, ids[0], fight.f[0].mot.f as u32, ids[1], fight.f[1].mot.f as u32];
        let expected: Vec<_> = row.as_array().unwrap().iter().map(|n| n.as_u64().unwrap() as u32).collect();
        assert_eq!(actual.as_slice(), expected.as_slice(), "native log: {:?}", fight.log);
        assert_eq!(fight.f[0].damage_taken, 0, "deflected attack must not inflict damage");
        checked += 1;
    }
    assert_eq!(checked, 48);
    assert_eq!(deflections, 1, "one sound per contact, no replay on later animation frames");
    assert_eq!(fight.f[0].move_memory.numbers[0], 60);
}

#[test]
fn command_training_ground_grabs_select_all_eight_original_pairs() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_ground.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 14).unwrap(), 14);
        training.exercise = case["exercise_index"].as_u64().unwrap() as usize;
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut seen = Vec::new();
        let mut matched = false;
        for frame in 0..180 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            let ids = [0, 1].map(|i| s.info(i, &fight.f[i].mot.name).unwrap().id);
            if frame == 0 {
                assert_eq!(u64::from(ids[1]), case["down_motion"].as_u64().unwrap());
                assert_eq!(fight.f[1].state, State::Down);
            }
            if seen.last() != Some(&ids) {
                seen.push(ids);
            }
            if ids == [case["throw"].as_u64().unwrap() as u32, case["victim"].as_u64().unwrap() as u32] {
                assert_eq!(u64::from(fight.f[0].move_memory.numbers[0]), case["command"].as_u64().unwrap());
                for (i, f) in fight.f.iter().enumerate() {
                    assert!(
                        (f.yaw + std::f32::consts::FRAC_PI_2).sin().abs() < 0.001 && (f.yaw + std::f32::consts::FRAC_PI_2).cos() > 0.999,
                        "exercise {} fighter {i}: yaw {}",
                        training.exercise,
                        f.yaw
                    );
                    assert!(!f.mot.mirror);
                }
                matched = true;
                break;
            }
        }
        assert!(matched, "original ground-grab pair missing: {case}; observed {seen:?}");
    }
}

#[test]
fn ground_grab_body_placement_matches_the_original_pair() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_ground.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 14).unwrap(), 14);
    training.exercise = 86;
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut checked = 0;
    let mut camera = vf4::camera::Camera::new(fight.f[0].pos, fight.f[1].pos, [5.0; 2], 4.0);
    let (eye, target) = training.camera().unwrap();
    camera.reset_view(eye, target);
    let mut camera_checked = 0;
    for _ in 0..230 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        camera.step_fight(&s, &fight, 0.1);
        if s.info(0, &fight.f[0].mot.name).unwrap().id != 5788 {
            continue;
        }
        let frame = fight.f[0].mot.f as u64;
        let Some(row) = reference["matasaki_positions"].as_array().unwrap().iter().find(|r| r["frame"].as_u64() == Some(frame)) else { continue };
        for (i, f) in fight.f.iter().enumerate() {
            let expected = &row["positions"][i];
            let target = glam::Vec2::new(expected[0].as_f64().unwrap() as f32, expected[1].as_f64().unwrap() as f32);
            let actual = glam::Vec2::new(f.pos.x, f.pos.z);
            assert!(actual.distance(target) < 0.025, "frame {frame}, fighter {i}: {actual}, PS2 {target}");
        }
        checked += 1;
        if let Some(reference) = reference["matasaki_camera"].as_array().unwrap().iter().find(|r| r["frame"].as_u64() == Some(frame)) {
            let eye: [f32; 3] = serde_json::from_value(reference["eye"].clone()).unwrap();
            let target: [f32; 3] = serde_json::from_value(reference["target"].clone()).unwrap();
            assert!(camera.eye.distance(eye.into()) < 0.15, "frame {frame}: camera eye {}, PS2 {eye:?}", camera.eye);
            assert!(camera.target.distance(target.into()) < 0.15, "frame {frame}: camera target {}, PS2 {target:?}", camera.target);
            camera_checked += 1;
        }
    }
    assert_eq!(camera_checked, reference["matasaki_camera"].as_array().unwrap().len());
    assert_eq!(checked, reference["matasaki_positions"].as_array().unwrap().len());
}

#[test]
fn drink_loss_requires_a_hit_and_never_underflows() {
    let Some(s) = setup(["AKI", "SHN"], "TRA1") else { return };
    for (initial, guard, distance) in [(6, false, 0.9), (6, true, 0.9), (6, false, 4.0), (1, false, 0.9), (0, false, 0.9)] {
        let mut fight = Fight::training(&s);
        fight.place(&s, distance);
        fight.f[1].drinks = initial;
        assert!(fight.start(&s, 0, "AKI_TA_MOUKO"));
        for _ in 0..25 {
            fight.step(&s, [Buttons::default(), Buttons { g: guard, ..Default::default() }]);
        }
        let hit = !guard && distance < 1.0;
        assert_eq!(fight.f[1].damage_taken > 0, hit);
        assert_eq!(fight.f[1].drinks, if hit { initial.saturating_sub(2) } else { initial }, "drinks={initial}, guard={guard}, distance={distance}");
    }
}

#[test]
fn shun_drinks_scale_damage_when_the_attack_starts() {
    let Some(s) = setup(["SHN", "DUR"], "TRA1") else { return };
    let mut results = Vec::new();
    for drinks in [0, 10, 40] {
        let mut fight = Fight::training(&s);
        fight.place(&s, 0.9);
        fight.f[0].drinks = drinks;
        assert!(fight.start(&s, 0, "SHN_PU_01_VFX"));
        for _ in 0..20 {
            fight.step(&s, [Buttons::default(); 2]);
        }
        results.push(fight.f[1].damage_taken);
    }
    assert_eq!(results, [10, 11, 14]);
}

#[test]
fn shun_drink_gain_matches_original_frames_and_caps_at_forty() {
    let Some(s) = setup(["SHN", "DUR"], "TRA1") else { return };
    assert!(!s.info(0, "SUI_DRINK_01").unwrap().drinks.is_empty(), "refresh the converter metadata");
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_drink.json")).unwrap();
    let expected: Vec<[u32; 5]> = serde_json::from_value(reference["rows"].clone()).unwrap();
    for initial in [0, 39, 40] {
        let mut fight = Fight::training(&s);
        fight.f[0].drinks = initial;
        let mut rows = Vec::new();
        let mut started = false;
        for frame in 0..100 {
            let pad = Buttons { p: frame < 3, k: frame < 3, g: frame < 3, ..Default::default() };
            fight.step(&s, [pad, Buttons::default()]);
            let f = &fight.f[0];
            let id = s.info(0, &f.mot.name).unwrap().id;
            started |= id == 4251;
            if started && rows.len() < expected.len() {
                rows.push([rows.len() as u32 + 1, id, f.mot.f as u32, u32::from(f.drinks), u32::from(f.move_memory.numbers[0])]);
            }
        }
        let mut expected = expected.clone();
        for row in &mut expected {
            row[3] = (row[3] + u32::from(initial)).min(40);
        }
        assert_eq!(rows, expected, "initial drink count {initial}");
    }
}

#[test]
fn shun_command_demo_temporarily_supplies_required_drinks() {
    use kumite_game::virtua_fighter::vf4::{
        command::{Commands, Page, Training},
        training::Input,
    };
    let Some(s) = setup(["SHN", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 3).unwrap(), 3);
    training.exercise = 3;
    assert_eq!(training.current().id, 35);
    let mut fight = Fight::training(&s);
    fight.f[0].drinks = 1;
    training.before(&s, &mut fight, Buttons::default());
    assert_eq!(fight.f[0].drinks, 1);
    training.page = Page::List;
    training.input(Input::Confirm);
    training.before(&s, &mut fight, Buttons::default());
    assert_eq!(fight.f[0].drinks, 6);
    let mut recognized = false;
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_drink_combo.json")).unwrap();
    let expected: Vec<[u32; 6]> = serde_json::from_value(reference["rows"].clone()).unwrap();
    let mut rows = Vec::new();
    let mut started = false;
    for _ in 0..180 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        recognized |= fight.f[0].move_memory.numbers[0] == 35;
        let f = &fight.f[0];
        let id = s.info(0, &f.mot.name).unwrap().id;
        started |= id == 4154;
        if started && rows.len() < expected.len() {
            rows.push([rows.len() as u32 + 1, id, f.mot.f as u32, u32::from(f.drinks), u32::from(f.move_memory.numbers[0])]);
        }
    }
    assert!(recognized, "six drinks must unlock the original PP2K demonstration");
    assert_eq!(rows, expected.iter().map(|r| [r[0], r[1], r[2], r[3], r[5]]).collect::<Vec<_>>());
    training.input(Input::Back);
    training.input(Input::Start);
    training.before(&s, &mut fight, Buttons::default());
    assert_eq!(fight.f[0].drinks, 1, "demo must restore the player's earned drinks");
    training.page = Page::List;
    training.input(Input::Confirm);
    training.before(&s, &mut fight, Buttons::default());
    fight.f[0].drinks = 5;
    for _ in 0..95 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        assert_ne!(fight.f[0].move_memory.numbers[0], 35, "five drinks must not unlock PP2K");
    }
}

#[test]
fn command_training_flamingo_transition_matches_live_original() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["SAR", "DUR"], "TRA1") else { return };
    if !s.info(0, "SAR_KI_RE_1").unwrap().timeline.iter().any(|e| e.kind == "style") {
        eprintln!("stance test requires refreshed move metadata");
        return;
    }
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 1).unwrap(), 1);
    training.exercise = 61;
    assert_eq!(training.current().id, 96);
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_style.json")).unwrap();
    let mut fight = Fight::training(&s);
    let mut rows = Vec::new();
    let mut started = false;
    for _ in 0..180 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        let f = &fight.f[0];
        let id = s.info(0, &f.mot.name).unwrap().id;
        started |= id == 3970;
        if started && rows.len() < reference["rows"].as_array().unwrap().len() {
            rows.push([rows.len() as u32 + 1, id, f.mot.f as u32, f.style as u32, u32::from(f.move_memory.numbers[0])]);
        }
    }
    let expected: Vec<[u32; 5]> = serde_json::from_value(reference["rows"].clone()).unwrap();
    assert_eq!(rows, expected);
}

#[test]
fn command_followup_grabs_stay_in_contact_during_motion_blends() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    for (character, dir, exercises) in [(1, "SAR", &[105, 113, 124][..]), (11, "BOZ", &[132, 133, 134, 135][..]), (15, "MUE", &[41][..])] {
        let Some(s) = setup([dir, "DUR"], "TRA1") else { return };
        let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), character).unwrap(), character);
        for &id in exercises {
            training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
            training.page = Page::List;
            training.input(vf4::training::Input::Confirm);
            let mut fight = Fight::training(&s);
            let mut connected = false;
            for _ in 0..180 {
                let pads = training.before(&s, &mut fight, Buttons::default());
                fight.step(&s, pads);
                if fight.f[0].move_memory.numbers[0] == id {
                    assert_eq!(fight.f[0].state, State::Throw, "{dir} command {id}");
                    assert_eq!(fight.f[1].state, State::Thrown, "{dir} command {id}");
                    connected = true;
                    break;
                }
            }
            assert!(connected, "{dir} command {id} missed its grab after motion blending");
        }
    }
}

#[test]
fn command_training_selects_original_side_rear_and_crouching_throws() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let root = std::path::Path::new(&root);
    if s.common.throws.is_none() {
        eprintln!("throw selection test requires a refreshed pack");
        return;
    }
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_throws.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let mut training = Training::new(Commands::load(root, 14).unwrap(), 14);
        training.exercise = case["exercise_index"].as_u64().unwrap() as usize;
        assert_eq!(u64::from(training.current().id), case["command"].as_u64().unwrap());
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut seen = Vec::new();
        let mut matched = false;
        for _ in 0..300 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            let ids = [0, 1].map(|i| s.info(i, &fight.f[i].mot.name).unwrap().id);
            if seen.last() != Some(&ids) {
                seen.push(ids);
            }
            if ids == [case["throw"].as_u64().unwrap() as u32, case["victim"].as_u64().unwrap() as u32] {
                assert_eq!(u64::from(fight.f[0].move_memory.numbers[0]), case["command"].as_u64().unwrap());
                matched = true;
                break;
            }
        }
        assert!(matched, "original throw pair missing: {case}; observed {seen:?}");
    }
}

#[test]
fn wall_jump_target_events_match_original_flight_and_landing_timing() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JAK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_wall_jump.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let id = case["command"].as_u64().unwrap() as u16;
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 6).unwrap(), 6);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut checked = 0;
        let mut started = false;
        let rows = case["rows"].as_array().unwrap();
        for _ in 0..160 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            let f = &fight.f[0];
            let motion = s.info(0, &f.mot.name).unwrap().id;
            started |= u64::from(motion) == case["initial_motion"].as_u64().unwrap() && f.mot.f == 1.0;
            if !started {
                continue;
            }
            let row = &rows[checked];
            assert_eq!(u64::from(motion), row[1].as_u64().unwrap(), "command {id}, frame {checked}");
            assert_eq!(f.mot.f, row[2].as_f64().unwrap() as f32, "command {id}, frame {checked}");
            assert_eq!(f.air, row[3].as_bool().unwrap(), "command {id}, frame {checked}");
            assert_eq!(u64::from(f.move_memory.numbers[0]), row[4].as_u64().unwrap(), "command {id}, frame {checked}");
            // Covers the ascent, held animation frame, descent, floor contact,
            // and the next grounded pose. Initial blend and lateral body
            // separation remain separate position-parity checks.
            if f.air || checked == if id == 162 { 49 } else { 56 } || checked == if id == 162 { 50 } else { 57 } {
                assert!((s.hips(0, f).y - row[6].as_f64().unwrap() as f32).abs() < 0.002, "command {id}, height at {checked}");
            }
            checked += 1;
            if checked == rows.len() {
                break;
            }
        }
        assert_eq!(checked, rows.len(), "unreached frames for command {id}");
    }
}

#[test]
fn lau_wall_throws_follow_original_pair_and_release_timing() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["LAU", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_lau_wall_throws.json")).unwrap();
    for exercise in reference["exercises"].as_array().unwrap() {
        let id = exercise["id"].as_u64().unwrap() as u16;
        let first = exercise["first_motion"].as_u64().unwrap() as u32;
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 2).unwrap(), 2);
        training.exercise = training.commands.entries.iter().position(|e| e.id == id).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let rows = exercise["rows"].as_array().unwrap();
        let mut checked = 0;
        for _ in 0..240 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            let ids = [0, 1].map(|i| s.info(i, &fight.f[i].mot.name).unwrap().id);
            if checked == 0 && (ids[0] != first || fight.f[0].mot.f != 1.0) {
                continue;
            }
            let row = &rows[checked];
            for seat in 0..2 {
                assert_eq!(ids[seat], row[1 + seat * 2].as_u64().unwrap() as u32, "command {id}, frame {checked}, seat {seat}");
                assert_eq!(fight.f[seat].mot.f, row[2 + seat * 2].as_u64().unwrap() as f32, "command {id}, frame {checked}, seat {seat}");
            }
            assert_eq!(u64::from(fight.f[0].move_memory.numbers[0]), row[5].as_u64().unwrap(), "command {id}, frame {checked}");
            checked += 1;
            if checked == rows.len() {
                break;
            }
        }
        assert_eq!(checked, rows.len(), "unreached command {id} frames");
    }
}

#[test]
fn jacky_wall_throw_matches_original_pair_and_falls_back_away_from_wall() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JAK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_wall_throw.json")).unwrap();
    for near_wall in [true, false] {
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 6).unwrap(), 6);
        training.exercise = training.commands.entries.iter().position(|e| e.id == 133).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut checked = 0;
        let mut started = false;
        let mut seen = std::collections::BTreeSet::new();
        let rows = reference["rows"].as_array().unwrap();
        for step in 0..150 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            if step == 0 && !near_wall {
                fight.reset_training_positions(
                    &s,
                    [glam::Vec3::new(-0.7, s.stage.floor_y, 0.0), glam::Vec3::new(0.7, s.stage.floor_y, 0.0)],
                    [-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2],
                );
            }
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            seen.insert(fight.f[0].move_memory.numbers[0]);
            if !near_wall {
                continue;
            }
            let ids = [0, 1].map(|i| s.info(i, &fight.f[i].mot.name).unwrap().id);
            // Ordinary contact starts the pair at counter zero; the
            // original fixture begins on its first displayed frame.
            started |= ids[0] == 1894 && fight.f[0].mot.f == 1.0;
            if !started {
                continue;
            }
            let row = &rows[checked];
            for i in 0..2 {
                assert_eq!(ids[i], row[1 + i * 2].as_u64().unwrap() as u32, "frame {checked}, fighter {i}");
                assert_eq!(fight.f[i].mot.f, row[2 + i * 2].as_u64().unwrap() as f32, "frame {checked}, fighter {i}");
            }
            assert_eq!(u64::from(fight.f[0].move_memory.numbers[0]), row[5].as_u64().unwrap(), "frame {checked}");
            checked += 1;
            if checked == rows.len() {
                break;
            }
        }
        if near_wall {
            assert_eq!(checked, rows.len());
        } else {
            assert!(seen.contains(&132), "ordinary throw fallback missing: {seen:?}");
            assert!(!seen.contains(&133), "wall throw must not activate in the centre");
        }
    }
}

#[test]
fn lion_pull_uses_timed_grab_and_completes_its_paired_motion() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["LIO", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_lion_pull.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 8).unwrap(), 8);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 107).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let rows = reference["rows"].as_array().unwrap();
    let mut checked = 0;
    for _ in 0..180 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        training.after(&fight.f[0].move_memory);
        let motion = s.info(0, &fight.f[0].mot.name).unwrap().id;
        if checked == 0 && (motion != 3325 || fight.f[0].mot.f != 1.0) {
            continue;
        }
        let row = &rows[checked];
        assert_eq!(motion, row[1].as_u64().unwrap() as u32, "frame {checked}");
        assert_eq!(fight.f[0].mot.f, row[2].as_u64().unwrap() as f32, "frame {checked}");
        assert_eq!(u64::from(fight.f[0].move_memory.numbers[0]), row[5].as_u64().unwrap(), "command at frame {checked}");
        if motion == 3323 {
            assert_eq!(s.info(1, &fight.f[1].mot.name).unwrap().id, row[3].as_u64().unwrap() as u32, "victim at {checked}");
            assert_eq!(fight.f[1].mot.f, row[4].as_u64().unwrap() as f32, "victim counter at {checked}");
            if fight.f[0].mot.f >= 2.0 {
                for i in 0..2 {
                    let yaw = -(row[6 + i].as_u64().unwrap() as f32) * std::f32::consts::TAU / 65536.0;
                    let delta = fight.f[i].yaw - yaw;
                    assert!(delta.sin().abs() < 0.001 && delta.cos() > 0.999, "yaw, fighter {i}, frame {checked}");
                }
            }
            if fight.f[0].mot.f >= 10.0 {
                let expected = glam::Vec3::from_array(std::array::from_fn(|k| row[8][k].as_f64().unwrap() as f32));
                let relative = s.hips(1, &fight.f[1]) - s.hips(0, &fight.f[0]);
                assert!((relative - expected).length() < 0.02, "paired hips at {checked}: {relative:?}, expected {expected:?}");
            }
            if let Some(expected) = reference["aligned_hips"].get((fight.f[0].mot.f as u32).to_string()) {
                for seat in 0..2 {
                    let position = glam::Vec3::from_array(std::array::from_fn(|k| expected[seat][k].as_f64().unwrap() as f32));
                    assert!((s.hips(seat, &fight.f[seat]) - position).length() < 0.03, "aligned stage position, seat {seat}, counter {}", fight.f[0].mot.f);
                }
            }
        }
        checked += 1;
        if checked == rows.len() {
            break;
        }
    }
    assert_eq!(checked, rows.len());
}

#[test]
fn recovery_pose_blend_matches_original_joint_matrices() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["LIO", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_recovery_poses.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 8).unwrap(), 8);
        training.exercise = training.commands.entries.iter().position(|e| u64::from(e.id) == case["exercise"].as_u64().unwrap()).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut checked = 0;
        let mut entry = Vec::new();
        for _ in 0..case["frames"].as_u64().unwrap() {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            if Some(fight.f[0].mot.name.as_str()) != case["motion"].as_str() {
                continue;
            }
            if case["exercise"].as_u64() == Some(107) && fight.f[0].mot.f <= 7.0 {
                entry.push(s.hips(1, &fight.f[1]));
            }
            let Some(row) = case["rows"].as_array().unwrap().iter().find(|r| r["counter"].as_f64() == Some(f64::from(fight.f[0].mot.f))) else { continue };
            for seat in 0..2 {
                let matrices = s.pose(seat, &fight.f[seat]);
                let hips = s.hips(seat, &fight.f[seat]);
                for (name, matrix) in row["joints"][seat].as_object().unwrap() {
                    let index = s.fighters[seat].joints.iter().position(|j| &j.name == name).unwrap();
                    let mut got = matrices[index].to_cols_array();
                    for k in 0..3 {
                        got[12 + k] -= hips[k];
                    }
                    for k in 0..16 {
                        let expected = matrix[k].as_f64().unwrap() as f32;
                        assert!((got[k] - expected).abs() < 0.001, "seat {seat}, {name}, frame {}, component {k}: {} / {expected}", fight.f[0].mot.f, got[k]);
                    }
                }
            }
            checked += 1;
        }
        assert_eq!(checked, case["rows"].as_array().unwrap().len());
        if case["exercise"].as_u64() == Some(107) {
            let expected: Vec<_> = reference["entry"]["hips"].as_array().unwrap().iter().map(|p| glam::Vec3::from_array(std::array::from_fn(|k| p[k].as_f64().unwrap() as f32))).collect();
            assert_eq!(entry.len(), expected.len());
            // Starting collision positions differ. Remove only the common
            // translation at the end of this blend, then compare its path.
            // The small tolerance allows the idle cycle's two-frame offset.
            for k in 0..entry.len() {
                let got = entry[k] - *entry.last().unwrap();
                let want = expected[k] - *expected.last().unwrap();
                assert!((got - want).length() < 0.006, "receiver entry path at {}: {got:?} / {want:?}", k + 1);
            }
        }
    }
}

#[test]
fn lion_pull_followups_match_original_motion_timing() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["LIO", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_lion_followups.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let exercise = case["exercise"].as_u64().unwrap() as u16;
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 8).unwrap(), 8);
        training.exercise = training.commands.entries.iter().position(|e| e.id == exercise).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let rows = case["rows"].as_array().unwrap();
        let mut checked = 0;
        for _ in 0..360 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            let motion = s.info(0, &fight.f[0].mot.name).unwrap().id;
            if checked == 0 && (motion != 3325 || fight.f[0].mot.f != 1.0) {
                continue;
            }
            let row = &rows[checked];
            assert_eq!(motion, row[1].as_u64().unwrap() as u32, "exercise {exercise}, player at {checked}");
            assert_eq!(fight.f[0].mot.f, row[2].as_u64().unwrap() as f32, "exercise {exercise}, player counter at {checked}");
            assert_eq!(u64::from(fight.f[0].move_memory.numbers[0]), row[5].as_u64().unwrap(), "exercise {exercise}, command at {checked}");
            if checked >= 19 {
                // Collision queues the original receiver's motion until the
                // next update; native installs it at counter zero immediately.
                // Require exactly that same motion at counter one next frame.
                let expected = if fight.f[1].mot.f == 0.0 && fight.f[1].state == State::Hitstun { &rows[checked + 1] } else { row };
                assert_eq!(s.info(1, &fight.f[1].mot.name).unwrap().id, expected[3].as_u64().unwrap() as u32, "exercise {exercise}, victim at {checked}");
                let offset = f32::from(fight.f[1].mot.f == 0.0 && fight.f[1].state == State::Hitstun);
                assert_eq!(fight.f[1].mot.f + offset, expected[4].as_u64().unwrap() as f32, "exercise {exercise}, victim counter at {checked}");
            }
            checked += 1;
            if checked == rows.len() {
                break;
            }
        }
        assert_eq!(checked, rows.len(), "exercise {exercise}");
    }
}

#[test]
fn command_training_tackle_uses_the_original_timed_throw_check() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    if s.info(0, "JDK_MOVE_TACKLE").unwrap().throw_checks.is_empty() {
        eprintln!("timed tackle test requires refreshed move metadata");
        return;
    }
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_tackle.json")).unwrap();
    for miss in [false, true] {
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 14).unwrap(), 14);
        training.exercise = 43;
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut rows = Vec::new();
        let mut started = false;
        let mut thrown = false;
        for _ in 0..180 {
            let mut pads = training.before(&s, &mut fight, Buttons::default());
            pads[1].down = miss;
            fight.step(&s, pads);
            let id = s.info(0, &fight.f[0].mot.name).unwrap().id;
            thrown |= fight.f[1].state == State::Thrown;
            if id == 5967 && fight.f[0].mot.f == 18.0 {
                started = true;
            }
            if started && rows.len() < 7 {
                rows.push([id, fight.f[0].mot.f as u32, s.info(1, &fight.f[1].mot.name).unwrap().id, fight.f[1].mot.f as u32]);
            }
        }
        assert!(started, "demo did not reach the tackle");
        if miss {
            assert!(!thrown, "standing-only tackle must not grab a crouching dummy");
        } else {
            for (observed, row) in rows.iter().zip(reference["rows"].as_array().unwrap()) {
                // Dummy animation time before the grab depends on demo setup;
                // the tackle and the paired throw must match frame for frame.
                assert_eq!(&observed[..2], &[row[0].as_u64().unwrap() as u32, row[1].as_u64().unwrap() as u32]);
                if observed[0] == 5975 {
                    assert_eq!(&observed[2..], &[row[3].as_u64().unwrap() as u32, row[4].as_u64().unwrap() as u32]);
                }
            }
            assert!(thrown);
        }
    }
}

/// The bank code of a fixture row: the shared bank's (CMN) rows are the fighter's in their label (WN_JEF_6K).
fn row_code<'a>(code: &'a str, label: Option<&'a str>) -> &'a str {
    if code == "CMN" {
        label.and_then(|l| l.split('_').nth(1)).unwrap_or(code)
    } else {
        code
    }
}

/// The pack's fighter folder of a motion bank's code (the PS2 measurements name the banks).
fn dir_of(code: &str) -> &str {
    match code {
        "WLF" => "WOL",
        "LEI" => "BOZ",
        "VAN" => "BLK",
        c => c,
    }
}

#[test]
fn arcade_round_time_survives_a_round_transition() {
    let Some(s) = setup(["AKI", "LAU"], "ARE") else { return };
    let mut f = Fight::new(&s);
    f.set_round_seconds(45).unwrap();
    let pads = [Buttons::default(); 2];
    while f.phase == Phase::Ready {
        f.step(&s, pads);
    }
    assert_eq!(f.time, 2700);
    f.f[1].hp = 100;
    f.time = 1;
    f.step(&s, pads);
    assert_eq!(f.winner, Some(0));
    assert_eq!(f.f[0].wins, 1);
    for _ in 0..150 {
        f.step(&s, pads);
    }
    assert_eq!(f.f[0].state, State::Win);
    // The complete victory animation must play before resetting the round.
    let pose_frames = f.f[0].mot.len;
    for _ in 0..pose_frames - 1 {
        f.step(&s, pads);
        assert_eq!(f.round, 1);
    }
    for _ in 0..400 {
        if f.round == 2 {
            break;
        }
        f.step(&s, pads);
    }
    assert_eq!(f.round, 2);
    assert_eq!(f.phase, Phase::Ready);
    assert_eq!(f.time, 2700);
    assert!(f.set_round_seconds(0).is_err());
    assert_eq!(f.time, 2700);
}

/// Akira's jab (P) on a standing Lau: it hits once on its first active frame for MOTHEAD's damage, Lau reacts; the
/// same inputs give the same fight (hash) twice.
#[test]
fn a_jab_hits() {
    let Some(s) = setup(["AKI", "LAU"], "ARE") else { return };
    let run = || {
        let mut f = Fight::new(&s);
        let idle = Buttons::default();
        while f.phase != Phase::Fight {
            f.step(&s, [idle, idle]);
        }
        // walk in to jab range
        for _ in 0..600 {
            if (f.f[0].pos - f.f[1].pos).length() <= 1.3 {
                break;
            }
            f.step(&s, [Buttons { right: true, ..idle }, idle]);
        }
        for _ in 0..30 {
            f.step(&s, [idle, idle]);
        }
        let start = f.f[1].hp;
        let mut log = Vec::new();
        for t in 0..120 {
            let p1 = Buttons { p: (2..6).contains(&t), ..idle };
            f.step(&s, [p1, idle]);
            log.push(format!("{t} {} {:.1} {} | {} {}", f.f[0].mot.name, f.f[0].mot.f, f.f[1].hp, f.f[1].mot.name, f.f[0].pos));
        }
        (start - f.f[1].hp, f.hash(), log, f.log.clone())
    };
    let (dmg, h, log, events) = run();
    eprintln!("{}\n{events:?}", log.join("\n"));
    assert!(dmg > 0, "the jab did no damage");
    assert_eq!(run().1, h, "the same inputs, another fight");
}

/// Free Training's hidden clock, damage and recovery measured in the original
/// for 1,950 frames. Windowed and headless play use this same constructor.
#[test]
fn free_training_keeps_fighting_without_consuming_health() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_training.json")).unwrap();
    let rows = reference["rows"].as_array().unwrap();
    assert!(rows.iter().all(|r| r[9] == 201));
    assert_eq!(rows.iter().map(|r| r[12].as_i64().unwrap()).max(), Some(12));
    let mut f = Fight::training(&s);
    assert_eq!(f.phase, Phase::Fight);
    f.place(&s, 0.9);
    let idle = Buttons::default();
    let mut hit_at = None;
    let mut cleared_at = None;
    for t in 0..reference["elapsed_frames"].as_u64().unwrap() {
        f.step(&s, [Buttons { p: t < 2, ..idle }, idle]);
        assert_eq!(f.phase, Phase::Fight, "Training stopped at {t}");
        assert_eq!(f.f[1].hp, 201);
        assert!((7199..=7200).contains(&f.time));
        if f.f[1].combo_damage == 12 && hit_at.is_none() {
            hit_at = Some(t);
            assert_eq!(f.f[1].combo, 1);
        }
        if hit_at.is_some() && f.f[1].combo == 0 && cleared_at.is_none() {
            cleared_at = Some(t);
            assert_eq!(f.f[1].combo_damage, 0);
        }
    }
    assert_eq!(f.f[1].damage_taken, 12);
    assert_eq!(cleared_at.unwrap() - hit_at.unwrap(), 17);
    assert_eq!(f.round, 1);
    assert_eq!(f.winner, None);
    // Repeated practice must survive more damage than an ordinary life bar.
    for _ in 0..20 {
        f.place(&s, 0.9);
        for t in 0..70 {
            f.step(&s, [Buttons { p: t < 2, ..idle }, idle]);
        }
    }
    assert_eq!(f.f[1].damage_taken, 21 * 12);
    assert_eq!(f.f[1].hp, 201);
    assert_eq!(f.phase, Phase::Fight);
    assert_eq!([f.f[0].wins, f.f[1].wins], [0, 0]);
    // Match rules retain their countdown and health loss.
    let mut ordinary = Fight::new(&s);
    assert_eq!(ordinary.phase, Phase::Ready);
    ordinary.place(&s, 0.9);
    for t in 0..40 {
        ordinary.step(&s, [Buttons { p: t < 2, ..idle }, idle]);
    }
    assert_eq!(ordinary.f[1].hp, 189);
    assert_eq!(ordinary.time, 1800 - 40);
}

#[test]
fn free_training_cpu_settings_change_the_actual_dummy() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_training_settings.json")).unwrap();
    let mut failures = Vec::new();
    let ai: serde_json::Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&std::env::var_os("OK_VF4_ASSETS").unwrap()).join("gameplay/cpu_ai.json")).unwrap()).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let mut t = vf4::training::Training::load(&ai).unwrap();
        t.state = case["state"].as_u64().unwrap() as usize;
        t.reaction = case["reaction"].as_u64().unwrap() as usize;
        let mut f = Fight::training(&s);
        f.place(&s, 0.9);
        // The original was sampled in real time. Align the jumping dummy's
        // animation phase before the jab, instead of assuming a wall-clock
        // half-second contained exactly 30 simulation frames.
        let jump_frame = (case["rows"][0][7].as_u64().unwrap() >> 16) as f32 - 1.0;
        for frame in 0..120 {
            if t.state == 2 {
                if f.f[1].mot.name == "VFX_TA_SJUMP" && f.f[1].mot.f >= jump_frame {
                    break;
                }
            } else if frame == 30 {
                break;
            }
            let dummy = t.dummy(&s, &f);
            f.step(&s, [Buttons::default(), dummy]);
        }
        if t.state == 2 {
            assert!(f.f[1].air, "jump must take off before the jab");
        }
        let mut damage = 0;
        let mut airborne = false;
        let mut motions = std::collections::BTreeSet::new();
        for frame in 0..100 {
            let dummy = t.dummy(&s, &f);
            f.step(&s, [Buttons { p: frame < 2, ..Default::default() }, dummy]);
            damage = damage.max(f.f[1].combo_damage);
            airborne |= f.f[1].air;
            motions.insert(f.f[1].mot.name.clone());
        }
        let expected = case["rows"].as_array().unwrap().iter().map(|r| r[12].as_u64().unwrap()).max().unwrap();
        eprintln!("state {} reaction {}: damage {damage}/{expected}, airborne {airborne}, motions {motions:?}, log {:?}", t.state, t.reaction, f.log);
        if damage as u64 != expected || t.state == 2 && !airborne {
            failures.push((t.state, t.reaction, damage, expected, airborne));
        }
        assert_eq!(f.f[1].hp, 201);
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn training_counterattacks_follow_a_real_guard() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let root = std::path::PathBuf::from(std::env::var_os("OK_VF4_ASSETS").unwrap());
    let ai = serde_json::from_slice(&std::fs::read(root.join("gameplay/cpu_ai.json")).unwrap()).unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_training_counter.json")).unwrap();
    // Every roster entry needs usable tables, including low-throw fallbacks.
    for character in 0..16 {
        let mut t = vf4::training::Training::load(&ai).unwrap();
        t.load_counters(&ai, character).unwrap();
    }
    for case in reference["cases"].as_array().unwrap() {
        let counter = case["counter"].as_u64().unwrap() as usize;
        let mut t = vf4::training::Training::load(&ai).unwrap();
        t.load_counters(&ai, s.fighters[1].char_id).unwrap();
        t.reaction = 3;
        t.counter = counter;
        let mut f = Fight::training(&s);
        f.place(&s, 0.9);
        for _ in 0..30 {
            let dummy = t.dummy(&s, &f);
            f.step(&s, [Buttons::default(), dummy]);
            assert!(f.f[1].state.free(), "counter must wait for contact, not attack while idle");
        }
        let mut guard_at = None;
        let mut attack = None;
        for frame in 0..120 {
            let dummy = t.dummy(&s, &f);
            f.step(&s, [Buttons { p: frame < 2, ..Default::default() }, dummy]);
            if f.f[1].state == State::Blockstun {
                guard_at.get_or_insert(frame);
            }
            if matches!(f.f[1].state, State::Attack | State::Throw) && attack.is_none() {
                attack = Some((frame, f.f[1].mot.name.clone()));
            }
        }
        eprintln!("counter {counter} guard {guard_at:?} attack {attack:?}");
        assert!(guard_at.is_some());
        assert_eq!(f.f[1].damage_taken, 0, "the triggering jab must be guarded");
        if counter == 0 {
            assert!(attack.is_none());
        } else {
            let (frame, name) = attack.expect("counter must execute through the fighter's normal controls");
            if matches!(counter, 2 | 3 | 5 | 6) {
                let rows = case["rows"].as_array().unwrap();
                let guard = rows.iter().find(|r| r[13].as_u64().unwrap() > 0).unwrap();
                let first = rows.iter().find(|r| r[8].as_u64().unwrap() & 1 != 0 && r[7].as_u64().unwrap() & 65535 >= 6086).unwrap();
                let id = (first[7].as_u64().unwrap() & 65535) as u32;
                assert_eq!(Some(&name), s.fighters[1].names.get(&id), "reference motion id {id}");
                assert_eq!((frame - guard_at.unwrap()) as u64, first[0].as_u64().unwrap() - guard[0].as_u64().unwrap(), "counter {counter} guard-to-attack timing");
            }
        }
    }
}

#[test]
fn training_positions_reset_motion_and_restore_places_and_camera() {
    use kumite_game::virtua_fighter::vf4::training::{Page, Training};
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let root = std::path::PathBuf::from(std::env::var_os("OK_VF4_ASSETS").unwrap());
    let modes = serde_json::from_slice(&std::fs::read(root.join("gameplay/modes.json")).unwrap()).unwrap();
    let mut t = Training::default();
    t.load_positions(&modes).unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_training_positions.json")).unwrap();
    let mut f = Fight::training(&s);
    let mut camera = None;
    let start_yaws = [f.f[0].yaw, f.f[1].yaw];
    for case in reference["cases"].as_array().unwrap() {
        t.ring = case["ring"].as_u64().unwrap() as usize;
        t.position(case["command"].as_u64().unwrap() as usize, &s, &mut f, &mut camera);
        for i in 0..2 {
            let expected: [f32; 3] = serde_json::from_value(case["positions"][i].clone()).unwrap();
            assert!((f.f[i].pos - glam::Vec3::from(expected)).length() < 1e-5);
            let yaw = -(case["yaws_s16"][i].as_u64().unwrap() as u16 as i16 as f32) * core::f32::consts::TAU / 65536.0;
            assert!((f.f[i].yaw - yaw).abs() < 1e-5);
            assert!((f.f[i].yaw - start_yaws[i]).abs() < 1e-5, "edge reset must face the opponent, as at the ordinary start");
        }
    }
    t.ring = 0;
    t.position(2, &s, &mut f, &mut camera);
    let saved = [f.f[0].pos, f.f[1].pos];
    camera = Some(vf4::camera::Camera::new(saved[0], saved[1], [5.0, 5.0], 4.0));
    let eye = camera.as_ref().unwrap().eye;
    t.position(3, &s, &mut f, &mut camera);
    assert!(t.enabled(Page::Position, 4));
    t.position(0, &s, &mut f, &mut camera);
    assert_eq!(f.f[0].pos, glam::Vec3::new(-1.0, 4.0, 0.0));
    assert!(f.start(&s, 0, "AKI_PU_01_VFX"));
    t.position(4, &s, &mut f, &mut camera);
    assert_eq!([f.f[0].pos, f.f[1].pos], saved);
    assert_eq!(camera.as_ref().unwrap().eye, eye);
    assert_eq!(f.f[0].state, State::Stand);
    for _ in 0..45 {
        f.step(&s, [Buttons::default(); 2]);
    }
    assert_eq!(f.f[1].damage_taken, 0, "restoring cannot leave the previous attack active");
    t.position(5, &s, &mut f, &mut camera);
    assert!(!t.enabled(Page::Position, 4) && !t.enabled(Page::Position, 5));
    assert_eq!(f.f[0].pos, glam::Vec3::new(-1.0, 4.0, 0.0));
    f.start(&s, 0, "AKI_PU_01_VFX");
    t.position(3, &s, &mut f, &mut camera);
    assert!(!t.enabled(Page::Position, 4), "cannot save a position during an attack");
}

#[test]
fn training_small_jump_matches_original_flight() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_small_jump.json")).unwrap();
    let ai: serde_json::Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&std::env::var_os("OK_VF4_ASSETS").unwrap()).join("gameplay/cpu_ai.json")).unwrap()).unwrap();
    let mut t = vf4::training::Training::load(&ai).unwrap();
    t.state = 2;
    let mut f = Fight::training(&s);
    for _ in 0..120 {
        let dummy = t.dummy(&s, &f);
        f.step(&s, [Buttons::default(), dummy]);
        if f.f[1].mot.name == "VFX_TA_SJUMP" && f.f[1].mot.f == 1.0 {
            break;
        }
    }
    let mut failures = Vec::new();
    for row in reference["rows"].as_array().unwrap() {
        let expected_frame = row[1].as_f64().unwrap() as f32;
        let expected_y = row[3].as_f64().unwrap() as f32;
        let actual = &f.f[1];
        eprintln!("jump {}: motion {} / {}, air {} / {}, y {} / {}", row[0], actual.mot.f, expected_frame, actual.air, row[2], actual.pos.y, expected_y);
        if actual.mot.name != "VFX_TA_SJUMP" || (actual.mot.f.floor() - expected_frame).abs() > 0.01 || actual.air != row[2].as_bool().unwrap() || (actual.pos.y - expected_y).abs() > 0.002 {
            failures.push(row[0].clone());
        }
        let dummy = t.dummy(&s, &f);
        f.step(&s, [Buttons::default(), dummy]);
    }
    assert!(failures.is_empty(), "jump mismatch at {failures:?}");
}

#[test]
fn free_training_slow_speed_advances_half_as_many_simulation_frames() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    for (speed, expected) in [(0, 120), (1, 120), (2, 120), (3, 60)] {
        let mut t = vf4::training::Training::default();
        t.speed = speed;
        let mut f = Fight::training(&s);
        let before = f.frame;
        for _ in 0..120 {
            if t.advance(&f) {
                f.step(&s, [Buttons::default(); 2]);
            }
        }
        assert_eq!(f.frame - before, expected, "speed {speed}");
    }
}

#[test]
fn free_training_records_throw_impacts_without_health_loss() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let mut f = Fight::training(&s);
    f.place(&s, 0.9);
    assert!(f.start(&s, 0, "AKI_ASIBR_VF3_NA"));
    let mut peak = 0;
    for _ in 0..200 {
        f.step(&s, [Buttons::default(); 2]);
        if f.f[1].mot.name == "AKI_ASIBR_VF2_YA" {
            let damage = match f.f[1].mot.f as i32 {
                0..=33 => 0,
                34..=39 => 10,
                40..=46 => 20,
                47..=61 => 25,
                _ => 35,
            };
            assert_eq!(f.f[1].damage_taken, damage);
        }
        peak = peak.max(f.f[1].combo_damage);
        assert_eq!(f.f[1].hp, 201);
        assert_eq!(f.phase, Phase::Fight);
    }
    assert_eq!(peak, 35);
    assert_eq!(f.f[1].damage_taken, 35);
}

/// PCSX2 2.8.2, SLUS-20616, Aoi Free training (2026-12-05): after
/// requesting Tenchi and holding G+P+K, up/down/release at motion frame 14
/// starts the left/right turn/exit at frame 1 on the next update.
#[test]
fn aoi_tenchi_branches_follow_the_ps2() {
    let Some(s) = setup(["AOI", "LAU"], "ARE") else { return };
    let held = Buttons { g: true, p: true, k: true, ..Buttons::default() };
    for (input, expected) in [(Buttons { up: true, ..held }, "AOI_TENCHI_HAIMEN_L"), (Buttons { down: true, ..held }, "AOI_TENCHI_HAIMEN_R"), (Buttons::default(), "AOI_TENCHI_KAMAE_EN")] {
        let mut f = Fight::new(&s);
        f.place(&s, 2.0);
        for _ in 0..5 {
            f.step(&s, [held, Buttons::default()]);
        }
        assert!(f.start(&s, 0, "AOI_TENCHI_KAMAE"));
        for _ in 0..14 {
            f.step(&s, [held, Buttons::default()]);
            assert_eq!(f.f[0].mot.name, "AOI_TENCHI_KAMAE");
        }
        f.step(&s, [input, Buttons::default()]);
        assert_eq!(f.f[0].mot.name, expected);
        assert_eq!(f.f[0].mot.f, 1.0);
    }
}

/// The moves PCSX2 measured (evo_ps2_moves.json, a copy of ok_vf4_converter's tests/: Free training, the dummy standing): each
/// starts at the measured distance when supplied, otherwise approximately 0.9 m. It hits on the PS2's frame for
/// the PS2's damage against the recorded opponent (default Lau); the jab's lock (the
/// victim's hit stun) is the PS2's 17.
#[test]
fn moves_hit_as_on_the_ps2() {
    let Some(_) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let ps2: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_moves.json")).unwrap();
    let (mut ok, mut all, mut off) = (0, 0, Vec::new());
    for (code, rows) in ps2.as_object().unwrap().iter().filter(|(k, _)| k.len() == 3 && k.chars().all(|c| c.is_ascii_uppercase())) {
        for r in rows.as_array().unwrap() {
            let dir = dir_of(row_code(code, r[3].as_str()));
            // The Dural reference state used Sarah (motion 3901), not Lau.
            // Opponent geometry matters once swept sphere origins include body push.
            let opponent = ps2["opponents"][code].as_str().unwrap_or(if dir == "LAU" { "AKI" } else { "LAU" });
            let s = setup([dir, opponent], "ARE").unwrap();
            let (id, frame, damage) = (r[0].as_u64().unwrap() as u32, r[1].as_i64().unwrap() as i32, r[2].as_i64().unwrap() as i32);
            let name = s.fighters[0].names.get(&id).or_else(|| s.common.names.get(&id)).cloned().unwrap();
            let mut got = None;
            let measured_gap = ps2["start_gap"][code][id.to_string()].as_f64().unwrap_or(0.9) as f32;
            for gap in [measured_gap, 0.7, 1.1] {
                let mut f = Fight::new(&s);
                f.place(&s, gap);
                assert!(f.start(&s, 0, &name), "{name}");
                for _ in 0..80 {
                    let hp = f.f[1].hp;
                    f.step(&s, [Buttons::default(); 2]);
                    if f.f[1].hp < hp {
                        got = Some((f.f[0].mot.f as i32, hp - f.f[1].hp));
                        break;
                    }
                }
                if got.is_some() {
                    break;
                }
            }
            all += 1;
            if got == Some((frame, damage)) {
                ok += 1;
            } else {
                off.push(format!("{dir} {name}: ours {got:?}, PS2 ({frame}, {damage})"));
            }
        }
    }
    eprintln!("{ok} of {all} as on the PS2; {off:#?}");
    // (Akira's MOUKO-like distance damage and the crouch jabs out of reach are the converter's known ones)
    assert_eq!(ok, all, "{off:#?}");
}

/// The advantage rows PCSX2 measured (ok_vf4_converter's tests/evo_ps2_moves.json "advantage": hit and guard, the
/// move started at the recorded distance, otherwise approximately 0.9 m, from a standing or guarding dummy):
/// the contact on the PS2's frame, the victim's lock and
/// the advantage (the victim's first free frame less the attacker's) the PS2's; a hit the PS2 does not answer with a
/// plain stun (advantage null) knocks ours down with the PS2's lock (rcc_set_down's F+0x12). Counter hits need the
/// dummy attacking (not here); a string's later contacts are left out.
#[test]
fn locks_and_advantage_are_the_ps2s() {
    let Some(_) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let ps2: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_moves.json")).unwrap();
    let (mut all, mut off) = (0, Vec::new());
    for (code, rows) in ps2["advantage"].as_object().unwrap() {
        for r in rows.as_array().unwrap() {
            let dir = dir_of(row_code(code, r[5].as_str()));
            // The Dural reference state used Sarah (motion 3901), not Lau.
            // Opponent geometry matters once swept sphere origins include body push.
            let opponent = ps2["opponents"][code].as_str().unwrap_or(if dir == "LAU" { "AKI" } else { "LAU" });
            let s = setup([dir, opponent], "ARE").unwrap();
            // (the advantage where it was measured, else the lock alone)
            let (Some(c), Some(lock)) = (r[2].as_i64(), r[3].as_i64()) else { continue };
            let (id, mode, c, lock, adv) = (r[0].as_u64().unwrap() as u32, r[1].as_str().unwrap(), c as i32, lock as i32, r[4].as_i64().map(|a| a as i32));
            let name = s.fighters[0].names.get(&id).or_else(|| s.common.names.get(&id)).cloned().unwrap();
            let first = s.fighters[0].moves.get(&name).and_then(|m| m.hit_start);
            if mode == "counter" || first != Some(c) {
                continue;
            }
            all += 1;
            let mut f = Fight::new(&s);
            f.place(&s, ps2["start_gap"][code][id.to_string()].as_f64().unwrap_or(0.9) as f32);
            // (the dummy's "guard all" crouches under a low: levels 3, 5, 12 hit a standing guard)
            let low = s.fighters[0].moves.get(&name).and_then(|m| m.attack).is_some_and(|a| matches!(a.hit_level, 3 | 5 | 12));
            let g = Buttons { g: mode == "guard", down: mode == "guard" && low, ..Buttons::default() };
            for _ in 0..5 {
                f.step(&s, [Buttons::default(), g]);
            }
            let (start, mut contact, mut a_free, mut v_free, mut down) = (f.frame, None, None, None, None);
            f.start(&s, 0, &name);
            for _ in 0..90 {
                f.step(&s, [Buttons::default(), g]);
                let t = (f.frame - start) as i32;
                let stunned = matches!(f.f[1].state, State::Hitstun | State::Blockstun);
                if contact.is_none() && f.f[1].state == State::Falling {
                    (contact, down) = (Some(t), Some(f.f[1].stun));
                }
                if contact.is_none() && stunned {
                    contact = Some(t);
                }
                if contact.is_some() && v_free.is_none() && !stunned {
                    v_free = Some(t);
                }
                if a_free.is_none() && !matches!(f.f[0].state, State::Attack | State::Throw) {
                    a_free = Some(t);
                }
            }
            let got = match down {
                Some(l) if mode == "hit" && adv.is_none() => contact.map(|c| (c, l, None)),
                _ => contact.zip(v_free).zip(a_free).map(|((c, v), a)| (c, v - c - 1, adv.map(|_| v - a))),
            };
            if got != Some((c, lock, adv)) {
                off.push(format!("{dir} {name} {mode}: ours (contact, lock, advantage) {got:?}, PS2 ({c}, {lock}, {adv:?})"));
            }
        }
    }
    assert!(all >= 28 && off.is_empty(), "{all} rows; {off:#?}");
}

/// PCSX2's training state 16 (Akira vs Brad, both standing at x -1 / +1): Brad stands in the other stance (F+0x306
/// 0x58: his motion mirrored, rob_open), so his right ankle is on the far side; the joints' places as the PS2's joint
/// matrices (0x7c2d70.., 0x7c5630..) within 2 cm.
#[test]
fn brad_stands_mirrored_as_on_the_ps2() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let mut f = Fight::new(&s);
    f.place(&s, vf4::fight::START_GAP);
    f.step(&s, [Buttons::default(); 2]);
    assert!(!f.f[0].mot.mirror && f.f[1].mot.mirror);
    // (PS2 matrix index: Akira 17 the left toe; Brad 20 the right ankle, 17 the left toe)
    for (i, joint, ps2) in [(0, "k_toe_l", [-1.229, 4.019, -0.256]), (1, "k_asi_r", [1.318, 4.131, -0.172]), (1, "k_toe_l", [0.452, 4.023, 0.121])] {
        let j = s.fighters[i].joints.iter().position(|j| j.name == joint).unwrap();
        let at = s.pose(i, &f.f[i])[j].w_axis.truncate();
        assert!(at.distance(glam::Vec3::from(ps2)) < 0.02, "{i} {joint} at {at}, the PS2's {ps2:?}");
    }
}

/// PCSX2's slow trace of training state 16 (vf4eng2: Akira walks in, jabs and kicks Brad; the pad script as
/// vf4front's `--p1`): after `t` frames each fighter plays the PS2's motion with its hips (F+0x98) within 5 cm, the
/// motion changes blended (smooth_before_init) and the push split as the PS2's; Brad's flight after the kick's launch
/// (take-off, the push both ways in the air, the landing) too; on the frames the jab connects (F+0x20 & 0x4000) only
/// Brad is pushed, Akira within 5 mm of the PS2's place (vf4eng4's trace3: 1.2 cm off when both were). (Akira's
/// anchor then is up to 9 cm behind the PS2's during the K: his hips lean back against the planted foot more than
/// the PS2's, a pose difference; open, not checked.) With Brad's arms solved on table 0 (vf4eng10: his hands
/// within 0.3 cm of the PS2's) the jab's place holds; Brad's reaction (K_UFYARA1) moves its root at once as the PS2's
/// (Blend::root), 2.1 cm further out from frame 68 on (open: the push at 68).
#[test]
fn the_traced_fight_follows_pcsx2() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let ps2 = [
        (24, "AKI_TA_WALKF", -0.937, "MUE_TA_IDOL", 1.002),
        (40, "AKI_TA_WALKF", -0.356, "MUE_TA_IDOL", 1.019),
        (64, "AKI_PU_01_VFX", 0.12, "MUE_TA_IDOL", 1.102),
        (72, "AKI_PU_01_VFX", 0.169, "K_UFYARA1", 1.324),
        (88, "AKI_PU_01_VFX", 0.053, "K_UFYARA1", 1.551),
        (112, "AKI_TA_KI_VFX", 0.397, "MUE_TA_IDOL", 1.544),
        (128, "", 0.0, "VFX_TD_NORMAL", 1.909),
        (144, "", 0.0, "VFX_TD_NORMAL", 2.423),
        (156, "", 0.0, "VFX_TD_NORMAL", 2.809),
    ];
    let (n, r, p, k) = (Buttons::default(), Buttons { right: true, ..Buttons::default() }, Buttons { p: true, ..Buttons::default() }, Buttons { k: true, ..Buttons::default() });
    let script: Vec<Buttons> = [(n, 20), (r, 25), (n, 10), (p, 3), (n, 45), (k, 3), (n, 60)].iter().flat_map(|&(b, c)| std::iter::repeat_n(b, c)).collect();
    let mut f = Fight::new(&s);
    f.place(&s, vf4::fight::START_GAP);
    // (the PS2's state 16 has Brad 4 frames into his idle: trace2's t 0 MUE_TA_IDOL frame 4)
    f.f[1].mot.f = 4.0;
    let still = [(68, 0.1925), (69, 0.1919)];
    let mut off = Vec::new();
    for (t, pad) in script.iter().enumerate() {
        f.step(&s, [*pad, n]);
        for &(at, x) in still.iter().filter(|e| e.0 == t + 1) {
            if (f.f[0].pos.x - x).abs() > 0.005 {
                off.push(format!("{at} 0: ours at {:.4}, the PS2's at {x}", f.f[0].pos.x));
            }
        }
        // (ours after t + 1 steps is PCSX2's frame t + 1: its pad shows a frame late)
        for &(at, ma, xa, mb, xb) in ps2.iter().filter(|e| e.0 == t + 1) {
            for (i, m, x) in [(0, ma, xa), (1, mb, xb)].into_iter().filter(|e| !e.1.is_empty()) {
                if f.f[i].mot.name != m || (f.f[i].pos.x - x).abs() > 0.05 {
                    off.push(format!("{at} {i}: ours {} at {:.3}, the PS2's {m} at {x}", f.f[i].mot.name, f.f[i].pos.x));
                }
            }
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// Akira's P+G on the training dummy as PCSX2's trace3 (vf4eng4's `ps2_trace3_throw.json`): the grab PG_NG_MIS_00
/// (8 frames), then AKI_ASIBR_VF3_NA / AKI_ASIBR_VF2_YA on both from the same frame, the victim carried about the
/// thrower's anchor (x and the side it lands on), its lie after the throw (pp_set_down_cnt) and its rise on the PS2's
/// frames; 10 + 25 damage (type 6, the victim motion's ex_damage). (Places within 8 cm: the walk before ends 4-6 cm
/// off the PS2's; the thrower's drift after the release, frames 74.., is not checked: ours goes 0.3 m further.)
#[test]
fn a_throw_follows_pcsx2() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    // (PCSX2 frame, fighter, motion, hips x, z)
    let ps2 = [
        (54, 0, "PG_NG_MIS_00", -0.046, -0.014),
        (62, 0, "AKI_ASIBR_VF3_NA", 0.183, 0.044),
        (62, 1, "AKI_ASIBR_VF2_YA", 1.170, -0.001),
        (96, 1, "AKI_ASIBR_VF2_YA", 0.621, 0.247),
        (104, 0, "AKI_ASIBR_VF3_NA", 0.101, 0.196),
        (135, 1, "VFX_DD_KAMAE", 0.621, 0.248),
        (143, 1, "VFX_DT_SONOBA", 0.623, 0.248),
        (184, 1, "MUE_TA_IDOL", f32::NAN, f32::NAN),
        (187, 0, "AKIRA_TA_KAMAE_VFX", f32::NAN, f32::NAN),
    ];
    let (n, r, g, pg) = (Buttons::default(), Buttons { right: true, ..Buttons::default() }, Buttons { g: true, ..Buttons::default() }, Buttons { p: true, g: true, ..Buttons::default() });
    let script: Vec<Buttons> = [(n, 20), (r, 30), (n, 2), (g, 1), (pg, 3), (n, 150)].iter().flat_map(|&(b, c)| std::iter::repeat_n(b, c)).collect();
    let mut f = Fight::new(&s);
    f.place(&s, vf4::fight::START_GAP);
    let mut off = Vec::new();
    let mut voice_cuts = 0;
    for (t, pad) in script.iter().enumerate() {
        f.step(&s, [*pad, n]);
        for contact in f.contacts.iter().filter(|c| c.kind == vf4::sound::ContactKind::Caught) {
            assert_eq!(contact.actor, 1, "the grab interrupts the receiver's voice");
            assert_eq!(f.f[1].mot.name, "AKI_ASIBR_VF2_YA");
            assert_eq!(f.f[1].mot.f, 0.0, "stop the old voice at contact, before the pair advances");
            voice_cuts += 1;
        }
        // PCSX2 2.8.2, 2026-12-05: type-6 damage is delayed until
        // AKI_ASIBR_VF2_YA frame 34; its later hits land at 40, 47 and 62.
        if f.f[1].mot.name == "AKI_ASIBR_VF2_YA" {
            let damage = match f.f[1].mot.f as i32 {
                0..=33 => 0,
                34..=39 => 10,
                40..=46 => 20,
                47..=61 => 25,
                _ => 35,
            };
            assert_eq!(f.f[1].hp, vf4::fight::MAX_HP - damage, "victim frame {}", f.f[1].mot.f);
        }
        for &(at, i, m, x, z) in ps2.iter().filter(|e| e.0 == t + 1) {
            let p = f.f[i].pos;
            if f.f[i].mot.name != m || (!x.is_nan() && ((p.x - x).abs() > 0.08 || (p.z - z).abs() > 0.08)) {
                off.push(format!("{at} {i}: ours {} at {:.3} {:.3}, the PS2's {m} at {x} {z}", f.f[i].mot.name, p.x, p.z));
            }
        }
    }
    assert_eq!(f.f[1].hp, vf4::fight::MAX_HP - 35);
    assert_eq!(voice_cuts, 1, "a successful grab cuts the voice once, not throughout the paired animation");
    assert!(off.is_empty(), "{off:#?}");
}

/// PCSX2 2.8.2 / SLUS-20616, 2026-12-05, Brad P+G against human Akira.
/// Neutral P+G during victim frames 2..3 escapes at frame 10; left/right
/// P+G fail. Escape controls unlock separately at 41/47, with no damage.
#[test]
fn brad_throw_escape_follows_pcsx2() {
    let n = Buttons::default();
    let pg = Buttons { p: true, g: true, ..n };
    for victim in 0..2 {
        let Some(s) = setup(if victim == 0 { ["AKI", "MUE"] } else { ["MUE", "AKI"] }, "TRA1") else { return };
        let attacker = 1 - victim;
        for (label, input, press_frame, escapes) in
            [("neutral", pg, 2, true), ("left", Buttons { left: true, ..pg }, 2, false), ("right", Buttons { right: true, ..pg }, 2, false), ("late", pg, 11, false), ("none", n, 2, false)]
        {
            let mut f = Fight::new(&s);
            f.place(&s, 0.9);
            let mut escaped = false;
            let mut thrown = false;
            let mut recovered = false;
            for t in 0..110 {
                let before = f.f[victim].mot.f as i32;
                let yaw_before = f.f[victim].yaw;
                let in_throw = f.f[victim].mot.name == "MUE_PG_ELBOW_Y";
                thrown |= in_throw;
                let mut pads = [n; 2];
                pads[attacker] = if t == 0 {
                    Buttons { g: true, ..n }
                } else if t < 4 {
                    pg
                } else {
                    n
                };
                if in_throw && (press_frame..press_frame + 2).contains(&before) {
                    pads[victim] = input;
                }
                f.step(&s, pads);
                if f.f[victim].mot.name == "DMY_AK_PG_SK_YA" {
                    if !escaped {
                        assert_eq!(before, 9, "{label}: escape frame");
                        assert_eq!(f.f[victim].mot.f, 1.0);
                        assert!((f.f[victim].yaw - yaw_before).cos() < -0.9999, "escape must turn half a circle");
                        assert!((f.f[victim].yaw - f.f[attacker].yaw).cos() > 0.9999);
                    }
                    escaped = true;
                    let frame = f.f[victim].mot.f as i32;
                    assert_eq!(f.f[attacker].mot.name, "DMY_AK_PG_SK_NA");
                    assert_eq!(f.f[victim].state.free(), frame >= 41, "{label}: escaping player frame {frame}");
                    assert_eq!(f.f[attacker].state.free(), frame >= 47, "{label}: former thrower frame {frame}");
                    recovered |= frame >= 47;
                }
                if escapes {
                    assert_eq!(f.f[victim].hp, vf4::fight::MAX_HP, "{label}: damage after escape");
                }
            }
            assert!(thrown, "{label}: throw never connected");
            assert_eq!(escaped, escapes, "{label}: escape result, seat {victim}");
            assert_eq!(recovered, escapes);
            assert_eq!(f.f[victim].hp, vf4::fight::MAX_HP - if escapes { 0 } else { 35 });
        }
    }
}

/// The original accepts P on escape frame 41 and starts Akira's jab on
/// the next update while Brad is still finishing his escape animation.
#[test]
fn an_escape_allows_the_measured_early_followup() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let mut f = Fight::new(&s);
    f.place(&s, 0.9);
    let n = Buttons::default();
    let pg = Buttons { g: true, p: true, ..n };
    let mut attacked = false;
    for t in 0..100 {
        let frame = f.f[0].mot.f as i32;
        let escape = f.f[0].mot.name == "DMY_AK_PG_SK_YA";
        let p1 = if f.f[0].mot.name == "MUE_PG_ELBOW_Y" && (2..4).contains(&frame) {
            pg
        } else if escape && (40..42).contains(&frame) {
            Buttons { p: true, ..n }
        } else {
            n
        };
        let p2 = if t == 0 {
            Buttons { g: true, ..n }
        } else if t < 4 {
            pg
        } else {
            n
        };
        f.step(&s, [p1, p2]);
        if escape && f.f[0].mot.name != "DMY_AK_PG_SK_YA" {
            assert_eq!(frame, 41);
            assert_eq!(s.fighters[0].names.get(&1079), Some(&f.f[0].mot.name));
            assert_eq!(f.f[0].mot.f, 1.0);
            assert_eq!(f.f[1].mot.name, "DMY_AK_PG_SK_NA");
            assert_eq!(f.f[1].mot.f, 42.0);
            attacked = true;
            break;
        }
    }
    assert!(attacked);
}

/// Neutral escape destinations and start frames measured on the original
/// for all 16 fighters (fixture documents the measurement procedure).
#[test]
fn roster_throw_escapes_follow_pcsx2() {
    if std::env::var_os("OK_VF4_ASSETS").is_none() {
        return;
    }
    let fixture: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_escapes.json")).unwrap();
    let rows = fixture["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 16);
    let n = Buttons::default();
    let pg = Buttons { p: true, g: true, ..n };
    for row in rows {
        let dir = row["fighter"].as_str().unwrap();
        let s = setup([dir, if dir == "LAU" { "AKI" } else { "LAU" }], "ARE").unwrap();
        let mut f = Fight::new(&s);
        f.place(&s, 0.9);
        let mut escaped = false;
        let mut recovered = [false; 2];
        let mut idle_facing: [Option<f32>; 2] = [None; 2];
        for t in 0..160 {
            let before = s.info(1, &f.f[1].mot.name).unwrap().id;
            let frame = f.f[1].mot.f as i32;
            let yaw_before = [f.f[1].yaw, f.f[0].yaw];
            let ids_before = [1, 0].map(|j| s.info(j, &f.f[j].mot.name).unwrap().id);
            let input = if before == row["victim"].as_u64().unwrap() as u32 && (2..4).contains(&frame) { pg } else { n };
            f.step(
                &s,
                [
                    if t == 0 {
                        Buttons { g: true, ..n }
                    } else if t < 4 {
                        pg
                    } else {
                        n
                    },
                    input,
                ],
            );
            for (side, j) in [1, 0].into_iter().enumerate() {
                if let Some(yaw) = idle_facing[side] {
                    assert!((f.f[j].yaw - yaw).cos() > 0.9999, "{dir} seat {j}: idle facing drifted");
                }
                if ids_before[side] == row["motions"][side].as_u64().unwrap() as u32 && s.info(j, &f.f[j].mot.name).unwrap().id != ids_before[side] {
                    if let Some(delta) = row["exit_yaw_change"][side].as_i64() {
                        // Native model yaw uses the opposite sign to PS2 yaw.
                        idle_facing[side] = Some(f.f[j].yaw);
                        let expected = -delta as f32 / 65536.0 * core::f32::consts::TAU;
                        assert!((f.f[j].yaw - yaw_before[side] - expected).cos() > 0.9999, "{dir} seat {j}: exit facing, actual {}, expected {expected}", f.f[j].yaw - yaw_before[side]);
                    }
                }
            }
            let id = s.info(1, &f.f[1].mot.name).unwrap().id;
            if id == row["motions"][0].as_u64().unwrap() as u32 {
                if !escaped {
                    assert_eq!(frame + 1, row["escape_at"].as_i64().unwrap() as i32, "{dir}: escape timing");
                    assert_eq!(f.f[1].mot.f, 1.0);
                    for (side, j) in [1, 0].into_iter().enumerate() {
                        let expected = row["yaw_change"][side].as_i64().unwrap() as f32 / 65536.0 * core::f32::consts::TAU;
                        assert!((f.f[j].yaw - yaw_before[side] - expected).cos() > 0.9999, "{dir}: escape facing");
                    }
                }
                escaped = true;
                for (side, j) in [1, 0].into_iter().enumerate() {
                    if s.info(j, &f.f[j].mot.name).unwrap().id == row["motions"][side].as_u64().unwrap() as u32 {
                        let ready = f.f[j].mot.f as i32 >= row["recovery"][side].as_i64().unwrap() as i32;
                        assert_eq!(f.f[j].state.free(), ready, "{dir} seat {j} frame {} state {:?}", f.f[j].mot.f, f.f[j].state);
                        recovered[side] |= ready;
                    }
                }
            }
            assert_eq!(f.f[1].hp, vf4::fight::MAX_HP, "{dir}: escape damage");
        }
        assert!(escaped, "{dir}: no escape");
        assert_eq!(recovered, [true; 2], "{dir}: recovery");
    }
}

/// PCSX2 2.8.2 / SLUS-20616: Brad's left side throw requires back+P+G,
/// his right side throw forward+P+G. Neutral or the opposite direction fails.
#[test]
fn brad_side_throw_escapes_follow_pcsx2() {
    let n = Buttons::default();
    let pg = Buttons { p: true, g: true, ..n };
    for victim in 0..2 {
        let Some(s) = setup(if victim == 0 { ["AKI", "MUE"] } else { ["MUE", "AKI"] }, "TRA1") else { return };
        let attacker = 1 - victim;
        for (throw, reaction, escape, partner, required, frame) in
            [("MUE_PG_LSAND_N", "MUE_PG_LSAND_Y", "MUE_LEFT_NAGE_SK_Y", "MUE_LEFT_NAGE_SK_N", -1, 10), ("MUE_PG_RKYOSOKU_N", "MUE_PG_RKYOSOKU_Y", "MUE_RIGHT_NAGE_SK_Y", "MUE_RIGHT_NAGE_SK_N", 1, 4)]
        {
            for direction in [-1, 0, 1] {
                let mut f = Fight::new(&s);
                f.place(&s, 2.0);
                assert!(f.start(&s, attacker, throw));
                assert_eq!(f.f[victim].mot.name, reaction);
                let mut escaped = false;
                for _ in 0..75 {
                    let before = f.f[victim].mot.f as i32;
                    let mut pads = [n; 2];
                    if f.f[victim].mot.name == reaction && (3..5).contains(&before) {
                        let screen = if victim == 0 { direction } else { -direction };
                        pads[victim] = Buttons { left: screen < 0, right: screen > 0, ..pg };
                    }
                    f.step(&s, pads);
                    if !escaped && f.f[victim].mot.name == escape {
                        escaped = true;
                        assert_eq!(before + 1, frame, "{throw}: escape timing");
                        assert_eq!(f.f[attacker].mot.name, partner);
                        assert_eq!(f.f[victim].mot.f, 1.0);
                    }
                }
                assert_eq!(escaped, direction == required, "{throw} direction {direction}, seat {victim}");
                if escaped {
                    assert_eq!(f.f[victim].hp, vf4::fight::MAX_HP);
                }
            }
        }
    }
}

/// The original allows one direction attempt during a side throw: a wrong
/// back+P+G consumes it, so a later forward+P+G in the window cannot escape.
#[test]
fn a_wrong_side_escape_spends_the_attempt() {
    let Some(s) = setup(["AKI", "MUE"], "TRA1") else { return };
    let n = Buttons::default();
    for wrong_first in [false, true] {
        let mut f = Fight::new(&s);
        f.place(&s, 2.0);
        assert!(f.start(&s, 1, "MUE_PG_RKYOSOKU_N"));
        let mut escaped = false;
        for t in 0..75 {
            let input = if wrong_first && t == 3 {
                Buttons { left: true, p: true, g: true, ..n }
            } else if (5..7).contains(&t) {
                Buttons { right: true, p: true, g: true, ..n }
            } else {
                n
            };
            f.step(&s, [input, n]);
            escaped |= f.f[0].mot.name == "MUE_RIGHT_NAGE_SK_Y";
        }
        assert_eq!(escaped, !wrong_first);
        assert_eq!(f.f[0].hp, vf4::fight::MAX_HP - if wrong_first { 10 } else { 0 });
    }
}

/// Live SLUS-20616 traces (`pre_escape_reference.json`, 2026-12-05):
/// two samples of neutral P+G before a forced Brad grab can escape from idle
/// or a busy jab. Delays 2/4/8 escape; 12/16 expire. The original replays
/// unprocessed history through branch records marked with flag 2.
#[test]
fn pre_grab_escape_inputs_follow_pcsx2() {
    let n = Buttons::default();
    let fixture: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_escape_buffer.json")).unwrap();
    for victim in 0..2 {
        let Some(s) = setup(if victim == 0 { ["AKI", "MUE"] } else { ["MUE", "AKI"] }, "TRA1") else { return };
        for case in fixture["cases"].as_array().unwrap() {
            let busy = case["busy"].as_bool().unwrap();
            let delay = case["delay"].as_i64().unwrap() as i32;
            let mut f = Fight::new(&s);
            f.place(&s, 2.0);
            if busy {
                assert!(f.start(&s, victim, "AKI_PU_01_VFX"));
            }
            let mut escaped = false;
            for t in 0..90 {
                let before = f.f[victim].mot.f as i32;
                let mut pads = [n; 2];
                if (3..5).contains(&t) {
                    pads[victim] = Buttons { p: true, g: true, ..n };
                }
                f.step(&s, pads);
                // PINE's forced request is applied after the sampled
                // command frame, so its first branch check is next frame.
                if t == 3 + delay {
                    assert!(f.start(&s, 1 - victim, "MUE_PG_ELBOW_N"));
                }
                if !escaped && f.f[victim].mot.name == "DMY_AK_PG_SK_YA" {
                    assert_eq!(before + 1, 10);
                    escaped = true;
                }
            }
            assert_eq!(escaped, case["escaped"].as_bool().unwrap(), "seat {victim}, busy {busy}, delay {delay}");
        }
    }
}

/// Actual input/update frames from a forced, whiffing Akira jab in PCSX2.
/// Inputs on 13 are too old at recovery; 14..24 buffer a jab on update 25.
/// Input after recovery retains the original one-frame press-combining delay.
#[test]
fn ordinary_recovery_buffers_follow_pcsx2() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_buffer.json")).unwrap();
    let n = Buttons::default();
    for actor in 0..2 {
        let Some(s) = setup(if actor == 0 { ["AKI", "MUE"] } else { ["MUE", "AKI"] }, "TRA1") else { return };
        for case in fixture["cases"].as_array().unwrap() {
            let mut f = Fight::new(&s);
            f.place(&s, 5.0);
            assert!(f.start(&s, actor, "AKI_PU_01_VFX"));
            let mut starts = Vec::new();
            for t in 1..=60 {
                let mut pads = [n; 2];
                pads[actor].p = case["held_at"].as_array().unwrap().iter().any(|v| v.as_i64() == Some(t));
                f.step(&s, pads);
                if f.f[actor].mot.name == "AKI_PU_01_VFX" && f.f[actor].mot.f == 1.0 {
                    starts.push(t);
                }
            }
            assert_eq!(starts.first(), Some(&1));
            assert_eq!(starts.get(1).copied(), case["second_jab_at"].as_i64(), "seat {actor}, {case}");
            assert!(starts.len() <= 2, "consumed input started another jab: {starts:?}");
            assert_eq!(f.f[1 - actor].hp, vf4::fight::MAX_HP, "reference is a whiff");
        }
    }
}

/// Starting the jab with actual P input installs its follow-up script. This
/// must retain priority during the combo window, then give way to a fresh jab.
#[test]
fn a_player_jab_preserves_its_followup_window() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_jab_followup.json")).unwrap();
    let n = Buttons::default();
    for actor in 0..2 {
        let Some(s) = setup(if actor == 0 { ["AKI", "MUE"] } else { ["MUE", "AKI"] }, "TRA1") else { return };
        for case in fixture["cases"].as_array().unwrap() {
            let mut f = Fight::new(&s);
            f.place(&s, 5.0);
            let mut starts = Vec::new();
            for t in 0..60 {
                let mut pads = [n; 2];
                pads[actor].p = case["held_at"].as_array().unwrap().iter().any(|v| v.as_i64() == Some(t));
                f.step(&s, pads);
                if f.f[actor].mot.f == 1.0 {
                    let id = s.info(actor, &f.f[actor].mot.name).unwrap().id;
                    if matches!(id, 1079 | 1332) {
                        starts.push((t, id));
                    }
                }
            }
            assert_eq!(starts.first(), Some(&(1, 1079)));
            assert_eq!(starts.get(1).copied(), Some((case["next_at"].as_i64().unwrap(), case["next_motion"].as_u64().unwrap() as u32)), "seat {actor}, {case}");
            assert_eq!(starts.len(), 2, "input replayed more than once");
        }
    }
}

/// Every fighter's P+G as PCSX2 measured it (the fixture's "throws": the throw motion, the victim's whole damage),
/// pressed through the CTRL script on a standing Lau 0.9 m away: the grab connects, the throw is the PS2's and deals
/// type 6's damage plus its victim motion's ex_damage.
#[test]
fn every_throw_is_the_ps2s() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let ps2: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_moves.json")).unwrap();
    let m = vf4::manifest(std::path::Path::new(&root)).unwrap();
    let (n, g, pg) = (Buttons::default(), Buttons { g: true, ..Buttons::default() }, Buttons { p: true, g: true, ..Buttons::default() });
    let mut off = Vec::new();
    // (the rows with a caught attack are the reversals': every_reversal_is_the_ps2s)
    for r in ps2["throws"].as_array().unwrap().iter().filter(|r| r.get(3).is_none()) {
        let (id, damage, label) = (r[0].as_u64().unwrap() as u32, r[1].as_i64().unwrap() as i32, r[2].as_str().unwrap());
        // Fixture character labels mapped to the disc's motion banks.
        let bank = match label.split('_').nth(1).unwrap() {
            "JAC" => "JAK",
            "BRD" => "MUE",
            "GOH" => "JDK",
            bank => bank,
        };
        let dir =
            m["fighters"].as_array().unwrap().iter().find(|f| f["bank"] == bank).and_then(|f| f["dir"].as_str()).unwrap_or_else(|| panic!("{label}: missing {bank} in the supplied Evolution pack"));
        let s = setup([dir, if dir == "LAU" { "AKI" } else { "LAU" }], "ARE").unwrap();
        let mut f = Fight::new(&s);
        f.place(&s, 0.9);
        let mut thrown = String::new();
        for t in 0..300 {
            f.step(
                &s,
                [
                    if t == 0 {
                        g
                    } else if t < 4 {
                        pg
                    } else {
                        n
                    },
                    n,
                ],
            );
            if f.f[0].state == State::Throw && s.fighters[0].names.get(&id).is_some_and(|x| *x == f.f[0].mot.name) {
                thrown.clone_from(&f.f[0].mot.name);
            }
        }
        let got = vf4::fight::MAX_HP - f.f[1].hp;
        if thrown.is_empty() || got != damage {
            off.push(format!("{label}: ours {:?} {got}, PS2 {id} {damage}", thrown));
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// Every reversal PCSX2 measured (the fixture's "throws" rows with the attack caught): the attacker (Sarah, Brad for
/// Akira, Goh for Brad) starts the caught attack 0.9 m away, the reverser inputs the row's command (4P+K, 1P+K, ...)
/// a few frames before it lands: its catch takes it, the reversal is the PS2's and deals type 6's damage, its victim
/// motion's ex_damage and half the caught attack's.
#[test]
fn every_reversal_is_the_ps2s() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let ps2: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_moves.json")).unwrap();
    let m = vf4::manifest(std::path::Path::new(&root)).unwrap();
    let dir = |bank: &str| m["fighters"].as_array().unwrap().iter().find(|f| f["bank"] == bank).and_then(|f| f["dir"].as_str()).map(str::to_string);
    let mut off = Vec::new();
    let mut n = 0;
    for r in ps2["throws"].as_array().unwrap().iter().filter(|r| r.get(3).is_some()) {
        let (id, damage, label, caught) = (r[0].as_u64().unwrap() as u32, r[1].as_i64().unwrap() as i32, r[2].as_str().unwrap(), r[3].as_u64().unwrap() as u32);
        let code = label.split('_').nth(1).unwrap();
        let bank = match code {
            "BRD" => "MUE",
            "GOH" => "JDK",
            c => c,
        };
        let by = match code {
            "AKI" => "MUE",
            "BRD" => "JDK",
            _ => "SAR",
        };
        let (me, them) = (dir(bank).unwrap_or_else(|| panic!("{label}: missing {bank}")), dir(by).unwrap_or_else(|| panic!("{label}: missing {by}")));
        let s = setup([&me, &them], "ARE").unwrap();
        let Some(attack) = s.fighters[1].names.get(&caught).cloned() else {
            off.push(format!("{label}: no attack {caught}"));
            continue;
        };
        let hs = s.fighters[1].moves.get(&attack).and_then(|m| m.hit_start).unwrap_or(10);
        // the command: its direction from the label (1P on the left: 4 is left), then P+K
        let cmd = label.split("_KA_").nth(1).and_then(|c| c.chars().next()).unwrap();
        let d = Buttons { left: matches!(cmd, '1' | '4'), right: matches!(cmd, '3' | '6'), down: matches!(cmd, '1' | '2' | '3'), ..Buttons::default() };
        let pk = Buttons { p: true, k: true, ..d };
        let mut f = Fight::new(&s);
        f.place(&s, 0.9);
        let mut got = String::new();
        let press = hs - 6;
        for t in -4..200 {
            if t == 0 {
                f.start(&s, 1, &attack);
            }
            let p1 = if t < press - 2 {
                Buttons::default()
            } else if t < press {
                d
            } else if t < press + 3 {
                pk
            } else {
                Buttons::default()
            };
            f.step(&s, [p1, Buttons::default()]);
            if f.f[0].state == State::Throw && s.fighters[0].names.get(&id).is_some_and(|x| *x == f.f[0].mot.name) {
                got.clone_from(&f.f[0].mot.name);
            }
        }
        n += 1;
        let dealt = vf4::fight::MAX_HP - f.f[1].hp;
        if got.is_empty() || dealt != damage {
            off.push(format!("{label} on {attack}: ours {got:?} {dealt}, PS2 {id} {damage}; {:?}", f.log));
        }
    }
    assert!(n > 0 && off.is_empty(), "{off:#?}");
}

/// ROME's fence breaks (ok_vf4_converter's tests/evo_ps2_moves.json "fence_breaks", PCSX2 vf4conv10: [Goh's attack,
/// the fence broke]): the knockdowns whose type 3 flags have 0x2000_0000 break it (the toe kick has the flag and no
/// knockdown).
#[test]
fn rome_fence_breaks_by_the_ps2s_flag() {
    let Some(s) = setup(["JDK", "SAR"], "ROM") else { return };
    assert!(s.stage.breakable, "stages.json: ROME's ring is a breakable fence");
    let ps2: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_moves.json")).unwrap();
    for row in ps2["fence_breaks"].as_array().unwrap() {
        let id = row[0].as_u64().unwrap() as u32;
        let name = &s.fighters[0].names[&id];
        let flags = s.fighters[0].moves[name].attack.as_ref().unwrap().flags;
        // (the standing victim's knockdown: 0x400 or 0x800, rcc_attack_hit_sub)
        assert_eq!(flags & 0x2000_0000 != 0 && flags & 0xc00 != 0, row[1].as_bool().unwrap(), "{name} flags {flags:#x}");
    }
}

/// set_motion_main applies a throw victim's exit heading before the down
/// animation. Previously only escapes applied it, leaving the recovered CPU
/// permanently looking away during the gameplay demo.
#[test]
fn throw_victim_exit_rotation_is_applied_once() {
    let Some(s) = setup(["AKI", "LAU"], "ARE") else { return };
    for mirror in [false, true] {
        let mut f = Fight::new(&s);
        f.place(&s, 0.9);
        f.f[1].stance = mirror;
        assert!(f.start(&s, 0, "AKI_ASIBR_VF3_NA"));
        let initial = f.f[1].yaw;
        let info = s.info(1, &f.f[1].mot.name).unwrap();
        let exit = -f32::from(info.exit_turn.unwrap()) / 65536.0 * std::f32::consts::TAU * if f.f[1].mot.mirror { -1.0 } else { 1.0 };
        for _ in 0..150 {
            f.step(&s, [Buttons::default(); 2]);
            if f.f[1].state == State::Down {
                break;
            }
        }
        assert_eq!(f.f[1].state, State::Down);
        let error = (f.f[1].yaw - initial - exit).cos();
        assert!(error > 0.99999, "mirror {mirror}: yaw {} initial {initial} exit {exit}", f.f[1].yaw);
        let down_yaw = f.f[1].yaw;
        f.step(&s, [Buttons::default(); 2]);
        assert_eq!(f.f[1].yaw, down_yaw);
    }
}

/// Evolution Command Training, retail Goh: K leaves Shouda selected;
/// P clears it even at the starting distance and advances to Tsurane Shouda.
/// CMTR's scripted demonstrations must run through input recognition and must
/// never earn practice credit. Live PCSX2 observation: 2026-12-07.
#[test]
fn command_training_goh_practice_and_demonstration() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    use kumite_game::virtua_fighter::vf4::training::Input;
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let commands = Commands::load(std::path::Path::new(&root), s.fighters[0].char_id).unwrap();
    assert_eq!(commands.entries.len(), 98);
    assert_eq!(commands.menu_order.len(), 99);
    assert_eq!(s.fighters[0].char_id, 14);
    assert_eq!(commands.entries[0].name_key, "WN_GOH_P");
    let mut t = Training::new(commands, s.fighters[0].char_id);
    let mut f = Fight::training(&s);
    let advance = |t: &mut Training, f: &mut Fight, pad| {
        let pads = t.before(&s, f, pad);
        f.step(&s, pads);
        t.after(&f.f[0].move_memory)
    };
    for frame in 0..50 {
        assert!(!advance(&mut t, &mut f, Buttons { k: frame < 3, ..Default::default() }));
    }
    assert_eq!(t.exercise, 0);
    let mut credited = 0;
    for frame in 0..50 {
        credited += usize::from(advance(&mut t, &mut f, Buttons { p: frame < 3, ..Default::default() }));
    }
    assert_eq!(credited, 1);
    assert_eq!(t.exercise, 1);
    assert_eq!(t.completed.iter().filter(|&&v| v).count(), 1);
    t.open();
    t.input(Input::Confirm);
    t.input(Input::Confirm);
    assert_eq!(t.page, Page::Demo);
    let target = t.current().id;
    let mut demonstrated = false;
    for frame in 1..=180 {
        let pads = t.before(&s, &mut f, Buttons::default());
        if frame <= 16 {
            assert_eq!(pads[0].p, frame == 16, "reset initializes the pose before fifteen countdown frames");
        }
        f.step(&s, pads);
        assert!(!t.after(&f.f[0].move_memory));
        demonstrated |= f.f[0].move_memory.numbers[0] == target;
    }
    assert!(demonstrated, "Goh's PP demo must execute the actual follow-up");
    assert_eq!(t.completed.iter().filter(|&&v| v).count(), 1);
}

#[test]
fn command_training_lists_load_for_every_character() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    for character in 0..16 {
        let commands = vf4::command::Commands::load(std::path::Path::new(&root), character).unwrap();
        for exercise in &commands.entries {
            assert!(commands.text_index(exercise.id).is_some());
        }
    }
}

/// Retail SLUS-20616 Command Training's Goh 66P demo (2026-12-07):
/// F two frames, neutral one frame, F+P three frames. Dash 416 frame 1
/// is followed immediately by 5815 frame 1 / command 37. This must work
/// in ordinary combat too, without the training controller forcing a move.
#[test]
fn forward_dash_accepts_the_combined_attack_on_the_next_frame() {
    let Some(s) = setup(["JDK", "DUR"], "TRA1") else { return };
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_dash.json")).unwrap();
    let mut f = Fight::training(&s);
    let pads = reference["pad_steps"].as_array().unwrap().iter().flat_map(|step| {
        let bits = step[0].as_u64().unwrap();
        std::iter::repeat_n(Buttons { right: bits & 16 != 0, p: bits & 2 != 0, ..Default::default() }, step[1].as_u64().unwrap() as usize)
    });
    for (pad, row) in pads.zip(reference["rows"].as_array().unwrap()) {
        f.step(&s, [pad, Buttons::default()]);
        assert_eq!(s.info(0, &f.f[0].mot.name).unwrap().id, row[2].as_u64().unwrap() as u32, "motion at frame {}", f.frame);
        assert_eq!(f.f[0].mot.f, row[3].as_u64().unwrap() as f32, "animation frame at {}", f.frame);
        assert_eq!(f.f[0].move_memory.numbers[0], row[1].as_u64().unwrap() as u16, "move number at {}", f.frame);
    }
}

/// Back-turned attacks follow the fighter's facing, including the one-frame
/// walk/crouch preparation. The command-training demo must use ordinary input.
#[test]
fn sarah_back_turned_kicks_match_original_command_playback() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    use kumite_game::virtua_fighter::vf4::training::Input;
    let Some(s) = setup(["SAR", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_back_turned.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let command = case["command"].as_u64().unwrap() as u16;
        let commands = Commands::load(std::path::Path::new(&root), 1).unwrap();
        let mut training = Training::new(commands, 1);
        training.exercise = training.commands.entries.iter().position(|entry| entry.id == command).unwrap();
        training.page = Page::List;
        training.input(Input::Confirm);
        let mut fight = Fight::training(&s);
        let rows = case["rows"].as_array().unwrap();
        let first = &rows[0];
        let mut entry = None;
        for _ in 0..60 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            if s.info(0, &fight.f[0].mot.name).unwrap().id == first[1].as_u64().unwrap() as u32 {
                entry = Some(fight.frame);
                break;
            }
        }
        let entry = entry.expect("the original preparation motion must start");
        for row in rows {
            let frame = row[0].as_u64().unwrap() - first[0].as_u64().unwrap() + entry;
            while fight.frame < frame {
                let pads = training.before(&s, &mut fight, Buttons::default());
                fight.step(&s, pads);
                training.after(&fight.f[0].move_memory);
            }
            let fighter = &fight.f[0];
            assert_eq!(s.info(0, &fighter.mot.name).unwrap().id, row[1].as_u64().unwrap() as u32, "command {command}, frame {frame}");
            assert_eq!(fighter.mot.f, row[2].as_u64().unwrap() as f32, "command {command}, frame {frame}");
            assert_eq!(fighter.move_memory.numbers[0], row[3].as_u64().unwrap() as u16, "command {command}, frame {frame}");
        }
    }
}

#[test]
fn paired_command_directions_follow_the_visible_fighter() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    use kumite_game::virtua_fighter::vf4::training::Input;
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_paired_facing.json")).unwrap();
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    for case in reference["cases"].as_array().unwrap() {
        let Some(s) = setup([case["character"].as_str().unwrap(), "DUR"], "TRA1") else { return };
        let character = s.fighters[0].char_id;
        let command = case["command"].as_u64().unwrap() as u16;
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), character).unwrap(), character);
        training.exercise = training.commands.entries.iter().position(|entry| entry.id == command).unwrap();
        training.page = Page::List;
        training.input(Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let rows = case["rows"].as_array().unwrap();
        let mut checked = 0;
        for _ in 0..400 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            let ids = [0, 1].map(|i| s.info(i, &fight.f[i].mot.name).unwrap().id);
            if ids[0] == case["start_motion"].as_u64().unwrap() as u32 {
                start.get_or_insert(fight.frame);
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = rows.get(frame as usize) else { break };
            for (seat, id) in ids.into_iter().enumerate() {
                let column = if seat == 0 { 1 } else { 4 };
                assert_eq!(id, row[column].as_u64().unwrap() as u32, "command {command}, frame {frame}, seat {seat}");
                assert_eq!(fight.f[seat].mot.f, row[column + 1].as_u64().unwrap() as f32, "command {command}, frame {frame}, seat {seat}");
            }
            assert_eq!(fight.f[0].move_memory.numbers[0], row[3].as_u64().unwrap() as u16, "command {command}, frame {frame}");
            checked += 1;
        }
        assert_eq!(checked, rows.len());
    }
}

#[test]
fn kage_stance_followups_match_original_commands() {
    original_stance_commands("KAG", 7, include_str!("evo_ps2_command_kage_stance.json"));
}

#[test]
fn lau_stance_followups_match_original_commands() {
    original_stance_commands("LAU", 2, include_str!("evo_ps2_command_lau_stance.json"));
}

#[test]
fn pai_stance_followups_match_original_commands() {
    original_stance_commands("PAI", 5, include_str!("evo_ps2_command_pai_stance.json"));
}

#[test]
fn shun_stance_followups_match_original_commands() {
    original_stance_commands("SHN", 3, include_str!("evo_ps2_command_shun_stance.json"));
}

#[test]
fn aoi_tenchi_catches_match_original_commands() {
    original_stance_commands("AOI", 10, include_str!("evo_ps2_command_aoi_catches.json"));
}

#[test]
fn jacky_passive_parry_and_counterpunch_match_original_commands() {
    original_stance_commands("JAK", 6, include_str!("evo_ps2_command_passive_catches.json"));
}

#[test]
fn leifei_timed_turns_and_passive_parry_match_original_commands() {
    original_stance_commands("BOZ", 11, include_str!("evo_ps2_command_leifei_stance.json"));
}

#[test]
fn empty_parry_demo_keeps_the_dummy_active_without_resetting_contacts() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["JAK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 6).unwrap(), 6);
    training.exercise = training.commands.entries.iter().position(|entry| entry.id == 138).unwrap();
    assert!(training.current().steps.is_empty());
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut catches = 0;
    let mut voice_cuts = 0;
    for _ in 0..360 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        for contact in fight.contacts.iter().filter(|c| c.kind == vf4::sound::ContactKind::Caught) {
            assert_eq!(contact.actor, 1, "stop the caught attacker's voice, not the defender's");
            voice_cuts += 1;
        }
        let f = &fight.f[0];
        let id = s.info(0, &f.mot.name).unwrap().id;
        if matches!(id, 1974 | 1978) && f.mot.f == 1.0 {
            catches += 1;
            assert_eq!(f.move_memory.numbers[0], 138);
        }
        for (seat, fighter) in fight.f.iter().enumerate() {
            let difference = s.hips(seat, fighter) - fighter.pos;
            assert!(glam::Vec2::new(difference.x, difference.z).length() < 0.03, "frame {}: visible hips and collision position diverged for seat {seat}", fight.frame);
            assert_ne!(fighter.state, State::Down, "a zero-damage parry must recover standing");
        }
        assert_eq!(f.damage_taken, 0);
    }
    assert_eq!(fight.frame, 360, "an empty demonstration must not erase a pending catch by resetting");
    assert!(catches >= 2, "the original neutral demonstration repeatedly parries the dummy");
    assert_eq!(voice_cuts, catches, "each caught attack needs exactly one voice cutoff");
}

#[test]
fn passive_parry_keeps_the_original_attack_class_and_level_restrictions() {
    let Some(s) = setup(["JAK", "DUR"], "TRA1") else { return };
    // Dural's jab, knee and crouching punch: Jacky's idle catches only
    // standing punches (setup 14 mask 0x03000001).
    for (motion, catches) in [(6346, true), (6398, false), (6450, false)] {
        let mut fight = Fight::training(&s);
        fight.place(&s, 0.9);
        assert!(fight.start(&s, 1, &s.fighters[1].names[&motion]));
        let mut caught = false;
        for _ in 0..70 {
            fight.step(&s, [Buttons::default(); 2]);
            caught |= fight.f[0].state == State::Throw;
        }
        assert_eq!(caught, catches, "incoming motion {motion}");
        assert_eq!(fight.f[0].damage_taken == 0, catches, "incoming motion {motion}");
    }
}

#[test]
fn wolf_resistance_and_followup_entries_match_original_timing() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["WOL", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_resistance.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let command = case["command"].as_u64().unwrap() as u16;
        // This fixture checks resistance and the next command's entry before
        // that command makes its own contact. Its subsequent strike/throw
        // collision is a separate comparison, retained in the reference data.
        let last = match command {
            77 => 42,
            78 => 45,
            79 => 37,
            _ => 78,
        };
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 9).unwrap(), 9);
        training.exercise = training.commands.entries.iter().position(|e| e.id == command).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut checked = 0;
        for _ in 0..180 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            if s.info(0, &fight.f[0].mot.name).unwrap().id == 4908 {
                start.get_or_insert(fight.frame);
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            if frame > last {
                break;
            }
            let Some(row) = case["rows"].as_array().unwrap().get(frame as usize) else { break };
            for (seat, f) in fight.f.iter().enumerate() {
                // The dummy's approach starts before the authored resistance;
                // compare from its jab onward, independently of the idle loop.
                if seat == 1 && frame < 11 {
                    continue;
                }
                let offset = if seat == 0 { 1 } else { 4 };
                assert_eq!(s.info(seat, &f.mot.name).unwrap().id, row[offset].as_u64().unwrap() as u32, "command {command}, frame {frame}, seat {seat}");
                assert_eq!(f.mot.f as u64, row[offset + 1].as_u64().unwrap(), "command {command}, frame {frame}, seat {seat}");
            }
            assert_eq!(fight.f[0].damage_taken, if frame < 22 { 0 } else { 10 }, "command {command}, frame {frame}, resisted damage");
            checked += 1;
        }
        assert_eq!(checked, last + 1, "command {command}");
    }
}

#[test]
fn wolf_attack_height_matches_original_through_strike_and_recovery() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["WOL", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_resistance.json")).unwrap();
    let rows = reference["cases"][0]["hip_height"].as_array().unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 9).unwrap(), 9);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 77).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut start = None;
    let mut checked = 0;
    for _ in 0..132 {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 4908 {
            start.get_or_insert(fight.frame);
        }
        let Some(start) = start else { continue };
        let frame = fight.frame - start;
        let Some(row) = rows.iter().find(|row| row[0].as_u64() == Some(frame)) else { continue };
        let original = row[1].as_f64().unwrap() as f32;
        let native = s.hips(0, &fight.f[0]).y;
        assert!((native - original).abs() < 0.0001, "frame {frame}: original {original}, native {native}");
        if let Some(joints) = reference["cases"][0]["joint_heights"].as_array().unwrap().iter().find(|row| row[0].as_u64() == Some(frame)) {
            let pose = s.pose(0, &fight.f[0]);
            for (index, name) in reference["cases"][0]["joint_height_names"].as_array().unwrap().iter().enumerate() {
                let name = name.as_str().unwrap();
                let slot = s.fighters[0].joints.iter().position(|joint| joint.name == name).unwrap();
                let original = joints[index + 1].as_f64().unwrap() as f32;
                let native = pose[slot].w_axis.y;
                assert!((native - original).abs() < 0.002, "frame {frame}, {name}: original {original}, native {native}");
            }
        }
        checked += 1;
    }
    assert_eq!(checked, rows.len());
}

#[test]
fn wolf_running_attacks_follow_original_dash_transition_and_input_timing() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["WOL", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_running.json")).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let command = case["command"].as_u64().unwrap() as u16;
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), 9).unwrap(), 9);
        training.exercise = training.commands.entries.iter().position(|e| e.id == command).unwrap();
        training.page = Page::List;
        training.input(vf4::training::Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let mut checked = 0;
        let mut recognized = false;
        // Include the lariat's face-down recovery, rather than returning to
        // standing as soon as its attack window closes.
        let last = if command == 81 { 67 } else { 120 };
        for _ in 0..140 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            recognized |= fight.f[0].move_memory.numbers[0] == command;
            if s.info(0, &fight.f[0].mot.name).unwrap().id == 416 {
                start.get_or_insert(fight.frame);
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            if frame > last {
                break;
            }
            let row = &case["rows"][frame as usize];
            assert_eq!(s.info(0, &fight.f[0].mot.name).unwrap().id, row[1].as_u64().unwrap() as u32, "command {command}, frame {frame}");
            assert_eq!(fight.f[0].mot.f as u64, row[2].as_u64().unwrap(), "command {command}, frame {frame}");
            if let Some(stun) = case["stun"].as_array() {
                assert_eq!(fight.f[0].stun, stun[frame as usize][1].as_i64().unwrap() as i32, "command {command}, stun at {frame}");
            }
            if let Some(victim) = case["victim_rows"].as_array().and_then(|rows| rows.iter().find(|r| r[0].as_u64() == Some(frame))) {
                let f = &fight.f[1];
                assert_eq!(s.info(1, &f.mot.name).unwrap().id, victim[1].as_u64().unwrap() as u32, "victim motion at {frame}");
                assert_eq!(f.mot.f as u64, victim[2].as_u64().unwrap(), "victim counter at {frame}");
                assert_eq!(f.air, victim[3].as_bool().unwrap(), "victim airborne at {frame}");
                assert!((f.pos.y - victim[4].as_f64().unwrap() as f32).abs() < 0.0001, "victim anchor height at {frame}");
            }
            checked += 1;
        }
        assert_eq!(checked, last + 1);
        assert!(recognized, "command {command}");
    }
}

#[test]
fn wolf_lariat_demo_repeats_while_still_down_at_the_original_interval() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["WOL", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 9).unwrap(), 9);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 82).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    let mut starts = Vec::new();
    let mut restarted_down = false;
    for frame in 0..210 {
        let down = fight.f[0].state == State::Down;
        let pads = training.before(&s, &mut fight, Buttons::default());
        restarted_down |= down && fight.f[0].state != State::Down;
        fight.step(&s, pads);
        if s.info(0, &fight.f[0].mot.name).unwrap().id == 416 && fight.f[0].mot.f == 1.0 {
            starts.push(frame);
        }
    }
    // wolf82-down-original.json: forward-dash entries at 34517 and 34685.
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[1] - starts[0], 168);
    assert!(restarted_down);
}

#[test]
fn wolf_resistance_keeps_attack_restrictions_and_damage_limits() {
    let Some(mut s) = setup(["WOL", "DUR"], "TRA1") else { return };
    let name = s.fighters[1].names[&6346].clone();
    let jab = s.fighters[1].moves[&name].clone();
    // Keep identical contact geometry while changing the attack descriptor.
    // This separates resistance eligibility from an attack missing Wolf's
    // retreating body. The class masks come from Dural's jab and knee.
    for (class, level, damage, hp, reduced) in [
        (0x80010001, 1, 12, 201, Some(10)),
        (0x80010001, 1, 28, 201, Some(14)),
        (0x80010001, 1, 30, 201, None),
        (0x00400040, 2, 12, 201, None),
        (0x80010001, 3, 12, 201, None),
        (0x80010001, 1, 12, 10, None),
    ] {
        let mut incoming = jab.clone();
        incoming.kaesare = Some((class, 0));
        let attack = incoming.attack.as_mut().unwrap();
        attack.hit_level = level;
        attack.damage = damage;
        s.fighters[1].moves.insert(name.clone(), incoming);
        let mut fight = Fight::training(&s);
        fight.place(&s, 0.7);
        fight.f[0].hp = hp;
        assert!(fight.start(&s, 0, "WLF_TEC_G"));
        assert!(fight.start(&s, 1, &name));
        let mut reacted = false;
        for _ in 0..25 {
            fight.step(&s, [Buttons::default(); 2]);
            reacted |= matches!(fight.f[0].state, State::Hitstun | State::Falling | State::Down);
        }
        assert!(fight.f[0].damage_taken > 0, "class {class:x}, level {level}, damage {damage}: must connect");
        assert_eq!(reacted, reduced.is_none(), "class {class:x}, level {level}, damage {damage}, hp {hp}");
        if let Some(reduced) = reduced {
            assert_eq!(fight.f[0].damage_taken, reduced);
        }
    }
}

fn original_stance_commands(character: &str, id: usize, reference: &str) {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    use kumite_game::virtua_fighter::vf4::training::Input;
    let Some(s) = setup([character, "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(reference).unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let command = case["command"].as_u64().unwrap() as u16;
        let mut training = Training::new(Commands::load(std::path::Path::new(&root), id).unwrap(), id);
        training.exercise = training.commands.entries.iter().position(|entry| entry.id == command).unwrap();
        training.page = Page::List;
        training.input(Input::Confirm);
        let mut fight = Fight::training(&s);
        let mut start = None;
        let rows = case["rows"].as_array().unwrap();
        let mut checked = 0;
        for _ in 0..350 {
            let pads = training.before(&s, &mut fight, Buttons::default());
            fight.step(&s, pads);
            training.after(&fight.f[0].move_memory);
            let f = &fight.f[0];
            let motion = s.info(0, &f.mot.name).unwrap().id;
            if motion == case["start_motion"].as_u64().unwrap() as u32 {
                start.get_or_insert(fight.frame);
            }
            let Some(start) = start else { continue };
            let frame = fight.frame - start;
            let Some(row) = rows.get(frame as usize) else { break };
            assert_eq!(frame, row[0].as_u64().unwrap(), "command {command}");
            assert_eq!(motion, row[1].as_u64().unwrap() as u32, "command {command}, frame {frame}");
            assert_eq!(f.mot.f, row[2].as_u64().unwrap() as f32, "command {command}, frame {frame}");
            assert_eq!(f.move_memory.numbers[0], row[3].as_u64().unwrap() as u16, "command {command}, frame {frame}");
            assert_eq!(f.crouch, row[4].as_bool().unwrap(), "command {command}, frame {frame}, posture");
            if case["no_damage"] == true {
                assert_eq!(f.damage_taken, 0, "command {command}, frame {frame}, caught attack inflicted damage");
            }
            checked += 1;
        }
        assert_eq!(checked, rows.len(), "command {command}");
    }
}

#[test]
fn command_reset_initializes_original_anchor_pose_before_demo_input() {
    use kumite_game::virtua_fighter::vf4::command::{Commands, Page, Training};
    let Some(s) = setup(["BLK", "DUR"], "TRA1") else { return };
    let root = std::env::var_os("OK_VF4_ASSETS").unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_command_reset.json")).unwrap();
    let mut training = Training::new(Commands::load(std::path::Path::new(&root), 12).unwrap(), 12);
    training.exercise = training.commands.entries.iter().position(|e| e.id == 164).unwrap();
    training.page = Page::List;
    training.input(vf4::training::Input::Confirm);
    let mut fight = Fight::training(&s);
    for row in reference["rows"].as_array().unwrap() {
        let pads = training.before(&s, &mut fight, Buttons::default());
        fight.step(&s, pads);
        for i in 0..2 {
            assert_eq!(s.info(i, &fight.f[i].mot.name).unwrap().id, row["motions"][i][0].as_u64().unwrap() as u32);
            assert_eq!(fight.f[i].mot.f as u64, row["motions"][i][1].as_u64().unwrap());
            if row["frame"].as_u64().unwrap() < 15 {
                let expected: [f32; 3] = serde_json::from_value(row["hips"][i].clone()).unwrap();
                assert!(s.hips(i, &fight.f[i]).distance(glam::Vec3::from(expected)) < 0.00001, "frame {} seat {i}", row["frame"]);
            }
        }
    }
}
