//! Real converted assets exercise the recording/controller handoff and restore.
#![allow(clippy::unwrap_used)]
use kumite_game::virtua_fighter::vf4;
use kumite_game::virtua_fighter::vf4::{
    fight::{Buttons, Fight, State},
    training_record::{Mode, Recorder},
};

#[test]
fn recorded_opponent_attacks_replay_with_positions_camera_and_player_control() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else {
        eprintln!("OK_VF4_ASSETS is not set: skipped");
        return;
    };
    let s = vf4::setup(std::path::Path::new(&root), ["AKI", "SAR"], "TRA1").unwrap();
    let mut fight = Fight::training(&s);
    let mut camera = Some(vf4::camera::Camera::new(fight.f[0].pos, fight.f[1].pos, [1.0; 2], s.stage.floor_y));
    let mut recorder = Recorder::default();
    let initial = fight.f.each_ref().map(|f| f.pos);
    let view = camera.as_ref().unwrap().eye;
    recorder.start_record(&s, &mut fight, &mut camera, 0);
    let mut recorded = Vec::new();
    for tick in 0..150 {
        let human = Buttons { p: (12..16).contains(&tick), k: (75..79).contains(&tick), ..Default::default() };
        let pads = recorder.pads(&s, &fight, human).unwrap();
        assert_eq!(pads[0], Buttons::default(), "recording leaves P1 idle");
        assert_eq!(pads[1], human, "P1 input controls the opponent");
        fight.step(&s, pads);
        if fight.f[1].state == State::Attack {
            recorded.push((tick, fight.f[1].mot.name.clone()));
        }
    }
    recorder.stop();
    assert!(!recorded.is_empty());
    assert_eq!(recorder.slots[0].as_ref().unwrap().frames(), 148, "the original two-tick lead is excluded");
    // Exercise the named-file menu and serialization using a real recording.
    use kumite_game::virtua_fighter::vf4::{
        training::Input,
        training_files::{Event, Files, Page},
    };
    let metadata: serde_json::Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&root).join("gameplay/modes.json")).unwrap()).unwrap();
    let mut files = Files::default();
    files.set_keyboard(&metadata["free_training"]["action_files"]);
    assert!(files.available());
    files.begin_save(recorder.slots[0].as_ref().unwrap().clone());
    files.input(Input::Confirm);
    assert_eq!(files.page, Page::Comment);
    for _ in 0..20 {
        files.input(Input::Confirm);
    }
    assert_eq!(files.comment.chars().count(), 15, "original comment limit");
    files.input(Input::Start);
    assert_eq!(files.input(Input::Confirm), Some(Event::Saved));
    let saved = serde_json::to_vec(&files.saved).unwrap();
    let mut restored = Files::default();
    restored.load(serde_json::from_slice(&saved).unwrap());
    restored.begin_load(0);
    assert!(!restored.enabled(0), "another character's Action File is unavailable");
    assert_eq!(restored.input(Input::Confirm), None);
    restored.begin_load(1);
    let Some(Event::Loaded(clip, comment)) = restored.input(Input::Confirm) else { panic!("load saved action") };
    assert_eq!(comment.chars().count(), 15);
    assert_eq!(&clip, recorder.slots[0].as_ref().unwrap());
    recorder.slots[0] = Some(clip);
    files.begin_save(recorder.slots[0].as_ref().unwrap().clone());
    files.input(Input::Vertical(1));
    files.input(Input::Confirm);
    assert_eq!(files.page, Page::Overwrite);
    files.input(Input::Confirm); // default No
    assert_eq!(serde_json::to_vec(&files.saved).unwrap(), saved, "cancel preserves the saved file");
    fight.f[0].pos.x += 2.0;
    fight.f[1].pos.x += 2.0;
    camera.as_mut().unwrap().eye.x += 5.0;
    assert!(recorder.start_play(&s, &mut fight, &mut camera, 0, false));
    assert_eq!(fight.f.each_ref().map(|f| f.pos), initial);
    assert_eq!(camera.as_ref().unwrap().eye, view);
    let mut replayed = Vec::new();
    for tick in 0..149 {
        let human = Buttons::default();
        let pads = recorder.pads(&s, &fight, human).unwrap();
        assert_eq!(pads[0], human, "P1 retains control during playback");
        fight.step(&s, pads);
        if fight.f[1].state == State::Attack {
            replayed.push((tick + 2, fight.f[1].mot.name.clone()));
        }
    }
    assert_eq!(replayed, recorded, "recorded attacks execute on the same simulation ticks");
    assert_eq!(recorder.mode, Mode::Idle);
    assert!(recorder.start_play(&s, &mut fight, &mut camera, 0, false));
    let human = Buttons { g: true, ..Default::default() };
    assert_eq!(recorder.pads(&s, &fight, human).unwrap()[0], human, "P1 controls remain independent");
    fight.f[1].state = State::Hitstun;
    recorder.pads(&s, &fight, Buttons::default());
    fight.f[1].state = State::Stand;
    assert_eq!(recorder.pads(&s, &fight, Buttons::default()).unwrap()[1], Buttons::default());
    assert_eq!(recorder.mode, Mode::Idle, "interrupted playback stops when the opponent recovers");
    assert!(recorder.start_play(&s, &mut fight, &mut camera, 0, true));
    // Continuous cycles must not teleport the fighters back to the recording
    // position; only the initial start restores placement.
    fight.f[0].pos.x += 1.0;
    let position = fight.f[0].pos;
    let mut cycles = 0;
    for _ in 0..450 {
        let before = recorder.elapsed;
        recorder.pads(&s, &fight, Buttons::default()).unwrap();
        cycles += usize::from(recorder.elapsed < before);
        assert_eq!(recorder.mode, Mode::Playing);
        assert_eq!(fight.f[0].pos, position);
    }
    assert!(cycles >= 3, "continuous playback repeats beyond the first clip");
}
