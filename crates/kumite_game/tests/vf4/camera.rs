//! Authored winner cameras checked against live original camera work values.
#![allow(clippy::unwrap_used, clippy::panic)]
use glam::{Mat4, Vec3};
use kumite_game::virtua_fighter::vf4;

#[test]
fn native_throw_dispatches_and_releases_the_receiving_fighters_camera() {
    use kumite_game::virtua_fighter::vf4::{
        camera::{Camera, MotionCamera},
        fight::{Buttons, Fight},
    };
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let setup = vf4::setup(std::path::Path::new(&root), ["JDK", "DUR"], "TRA1").unwrap();
    let mut fight = Fight::training(&setup);
    fight.place(&setup, 0.9);
    let mut camera = Camera::new(fight.f[0].pos, fight.f[1].pos, [5.0; 2], 4.0);
    let mut authored = MotionCamera::default();
    assert!(fight.start(&setup, 0, "JD_BACK_NA"));
    let mut active = 0;
    let mut selected = None;
    for _ in 0..230 {
        fight.step(&setup, [Buttons::default(); 2]);
        let hips = [0, 1].map(|i| setup.hips(i, &fight.f[i]).y);
        camera.step(fight.f[0].pos, fight.f[1].pos, hips, 4.0, 0.1);
        let shot = authored.step(&setup, &fight, &camera);
        let victim = &fight.f[1];
        let frame = (victim.mot.f - 1.0).max(0.0);
        if victim.mot.name != "JD_BACK_YA" {
            assert!(shot.is_none(), "camera must release with the paired motion");
            continue;
        }
        if victim.mot.f < 15.0 {
            assert!(shot.is_none(), "camera starts at its authored frame");
            continue;
        }
        let (eye, target, roll, fov) = shot.expect("receiving fighter's camera event");
        let index = (54..=55)
            .find(|&index| {
                let expected = setup.cameras.grapple(index, frame, setup.model_transform(1, victim), victim.mot.mirror, 4.0).unwrap();
                eye.distance(expected.0) < 0.0001 && target.distance(expected.1) < 0.0001 && (roll - expected.2).abs() < 0.0001 && (fov - expected.3).abs() < 0.0001
            })
            .expect("must sample the receiving fighter's curve and anchor");
        assert_eq!(*selected.get_or_insert(index), index, "the camera side must stay fixed as bodies cross");
        active += 1;
    }
    assert!(active > 80);
    assert!(authored.step(&setup, &fight, &camera).is_none());
}

#[test]
fn throw_camera_matches_live_ps2() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let data = vf4::camera::Cameras::load(std::path::Path::new(&root)).unwrap();
    let fixture: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_throw_camera.json")).unwrap();
    for row in fixture["rows"].as_array().unwrap() {
        let matrix: [f32; 16] = serde_json::from_value(row["matrix"].clone()).unwrap();
        let eye: [f32; 3] = serde_json::from_value(row["eye"].clone()).unwrap();
        let target: [f32; 3] = serde_json::from_value(row["target"].clone()).unwrap();
        let frame = row["time"].as_f64().unwrap() as f32 * 60.0 - 1.0;
        let (e, t, roll, fov) = data.grapple(row["index"].as_u64().unwrap() as usize, frame, Mat4::from_cols_array(&matrix), row["mirror"].as_bool().unwrap(), 4.0).unwrap();
        assert!((e - Vec3::from(eye)).length() < 0.0001, "frame {frame} eye {e:?} expected {eye:?}");
        assert!((t - Vec3::from(target)).length() < 0.0001, "frame {frame} target {t:?} expected {target:?}");
        assert!((roll - row["roll"].as_f64().unwrap() as f32).abs() < 0.00001);
        assert!((fov - row["fov"].as_f64().unwrap() as f32).abs() < 0.00001);
    }
}
#[test]
fn winner_camera_matches_live_ps2() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let data = vf4::camera::Cameras::load(std::path::Path::new(&root)).unwrap();
    let fixture: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_winner_camera.json")).unwrap();
    for row in fixture["rows"].as_array().unwrap() {
        let matrix: [f32; 16] = serde_json::from_value(row["matrix"].clone()).unwrap();
        let eye: [f32; 3] = serde_json::from_value(row["eye"].clone()).unwrap();
        let target: [f32; 3] = serde_json::from_value(row["target"].clone()).unwrap();
        let frame = row["time"].as_f64().unwrap() as f32 * 60.0 - 1.0;
        let (e, t, roll, fov) = data.winner(0, 1043, frame, Mat4::from_cols_array(&matrix), false).unwrap();
        assert!((e - Vec3::from(eye)).length() < 0.00001, "frame {frame} eye {e:?}");
        assert!((t - Vec3::from(target)).length() < 0.00001, "frame {frame} target {t:?}");
        assert_eq!(roll, 0.0);
        assert_eq!(fov, row["fov"][0].as_f64().unwrap() as f32);
    }
}
#[test]
fn every_exported_winner_camera_is_finite_and_mirrors() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let data = vf4::camera::Cameras::load(std::path::Path::new(&root)).unwrap();
    assert_eq!(data.winners.len(), 17);
    for (character, poses) in data.winners.iter().enumerate() {
        for pose in poses {
            for frame in (0..=360).step_by(10) {
                let Some((e, t, roll, fov)) = data.winner(character, pose.motion, frame as f32, Mat4::IDENTITY, false) else { continue };
                let (em, tm, _, _) = data.winner(character, pose.motion, frame as f32, Mat4::IDENTITY, true).unwrap();
                assert!(e.is_finite() && t.is_finite() && roll.is_finite());
                assert!((1.0..170.0).contains(&fov));
                assert!((e - t).length() > 0.01);
                assert_eq!(em, e * Vec3::new(-1.0, 1.0, 1.0));
                assert_eq!(tm, t * Vec3::new(-1.0, 1.0, 1.0));
            }
        }
    }
}

#[test]
fn vanessa_ground_throw_camera_dispatch_matches_original_motion_counters() {
    use kumite_game::virtua_fighter::vf4::{
        camera::{Camera, MotionCamera},
        fight::{Buttons, Fight},
    };
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let setup = vf4::setup(std::path::Path::new(&root), ["BLK", "DUR"], "TRA1").unwrap();
    let fixture: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_throw_camera_dispatch.json")).unwrap();
    let mut fight = Fight::training(&setup);
    fight.place(&setup, 0.9);
    let mut camera = Camera::new(fight.f[0].pos, fight.f[1].pos, [5.0; 2], 4.0);
    let mut authored = MotionCamera::default();
    assert!(fight.start(&setup, 0, fixture["motion"].as_str().unwrap()));
    for row in fixture["rows"].as_array().unwrap() {
        let frame = row["frame"].as_u64().unwrap() as f32;
        fight.step(&setup, [Buttons::default(); 2]);
        camera.step_fight(&setup, &fight, 0.1);
        assert_eq!(fight.f[0].mot.f, frame);
        assert_eq!(fight.f[0].mot.name, "BLK_MI2_NA");
        assert_eq!(authored.step(&setup, &fight, &camera).is_some(), row["authored"].as_bool().unwrap(), "motion counter {frame}");
    }
}
