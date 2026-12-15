use glam::Vec3;
use kumite_game::virtua_fighter::vf4;

#[test]
fn new_york_search_light_matches_original_runtime() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let root = std::path::Path::new(&root);
    let lights = vf4::lighting::SearchLights::load(root, "NYC").unwrap().expect("converted dynamic lights");
    assert!(vf4::lighting::SearchLights::load(root, "TRA1").unwrap().is_none());
    let data: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_dynamic_lights.json")).unwrap();
    let v3 = |v: &serde_json::Value| Vec3::from_array(std::array::from_fn(|i| v[i].as_f64().unwrap() as f32));
    for sample in data["samples"].as_array().unwrap() {
        let light = lights.fighter(sample["side"].as_u64().unwrap() as usize, v3(&sample["centre"]), sample["camera_yaw"].as_u64().unwrap() as i16, sample["tilt"].as_u64().unwrap() as i16);
        assert!((v3(&sample["base_ambient"]) * light.ambient_scale - v3(&sample["ambient"])).abs().max_element() < 0.0001, "ambient {sample}");
        assert!((light.color - v3(&sample["color"])).abs().max_element() < 0.001, "colour {sample}");
        // The PINE movement sample can include one tick between the motion
        // centre and the light output. Idle samples agree more closely.
        assert!((light.toward + v3(&sample["direction"]).normalize()).abs().max_element() < 0.0003, "direction {sample}");
        assert!((light.toward.length() - 1.0).abs() < 0.00001);
    }
}

#[test]
fn scenery_curves_match_original_runtime() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let env = vf4::lighting::Environment::load(std::path::Path::new(&root)).unwrap().unwrap();
    let data: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_scenery_lights.json")).unwrap();
    for row in data["scenery"].as_array().unwrap() {
        let beacon = env.programs[2].sample_seconds(row["time"][2].as_f64().unwrap() as f32 + env.programs[2].start)[0];
        let red = row["beacons"][0][12].as_f64().unwrap() as f32 * 0.5;
        assert!((beacon.color.x - red).abs() < 0.00001, "beacon {row}");
        let spots = env.programs[3].sample_seconds(row["time"][0].as_f64().unwrap() as f32 + env.programs[3].start);
        for (i, spot) in spots.iter().enumerate() {
            let yaw = vf4::lighting::angle(spot.direction.x, spot.direction.z);
            let original = row["scenery_angles"][i][1].as_u64().unwrap() as i16;
            // The light and angle stores can straddle one simulation tick.
            assert!(yaw.wrapping_sub(original).unsigned_abs() < 160, "scenery {i}: {yaw}, {original}");
        }
    }
}

#[test]
fn point_and_spot_falloff_and_body_tilt_are_bounded() {
    use glam::Mat4;
    use kumite_game::virtua_fighter::vf4::lighting::{body_tilt, LocalLight};
    let light = LocalLight { position: Vec3::Y * 10.0, direction: Vec3::NEG_Y, color: Vec3::ONE, spot: true };
    assert!(light.diffuse(Vec3::ZERO, Vec3::Y).min_element() > 0.0);
    assert_eq!(light.diffuse(Vec3::X * 10.0, Vec3::Y), Vec3::ZERO);
    assert_eq!(light.diffuse(Vec3::ZERO, Vec3::NEG_Y), Vec3::ZERO);
    let point = LocalLight { spot: false, ..light };
    assert!(point.diffuse(Vec3::ZERO, Vec3::Y).x > point.diffuse(Vec3::NEG_Y * 10.0, Vec3::Y).x);
    assert_eq!(body_tilt(Mat4::IDENTITY), 0);
    assert!((body_tilt(Mat4::from_rotation_x(std::f32::consts::FRAC_PI_4)) - 8192).abs() <= 1);
}

#[test]
fn animated_body_tilt_matches_original_poses() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let setup = vf4::setup(std::path::Path::new(&root), ["JDK", "MUE"], "NYC").unwrap();
    let data: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_scenery_lights.json")).unwrap();
    let mut fight = vf4::fight::Fight::training(&setup);
    for row in data["tilt"].as_array().unwrap() {
        let id = row["motion"].as_u64().unwrap() as u32;
        let name = setup.name_of(0, id).unwrap();
        fight.f[0].mot.name = name.to_string();
        fight.f[0].mot.len = setup.motion(0, name).unwrap().0.frames as i32;
        fight.f[0].mot.f = row["counter"].as_u64().unwrap() as f32;
        let (_, tilt) = setup.light_anchor(0, &fight.f[0]);
        let original = row["tilt"].as_u64().unwrap() as i16;
        eprintln!("body tilt {id}: {tilt}, expected {original}");
        assert!(tilt.wrapping_sub(original).unsigned_abs() <= 2, "{id}: {tilt} vs {original}");
    }
}

#[test]
fn material_highlights_follow_eye_and_reject_back_faces() {
    use kumite_game::virtua_fighter::vf4::lighting::specular;
    assert_eq!(specular(Vec3::ZERO, Vec3::Z, Vec3::Z, Vec3::Z), 1.0);
    assert_eq!(specular(Vec3::ZERO, Vec3::NEG_Z, Vec3::Z, Vec3::Z), 0.0);
    assert_eq!(specular(Vec3::ZERO, Vec3::Z, Vec3::Z, Vec3::NEG_Z), 0.0);
    assert!((specular(Vec3::ZERO, Vec3::Z, Vec3::new(1.0, 0.0, 1.0), Vec3::Z) - 0.5).abs() < 0.00001);
}

#[test]
fn rome_thunder_uses_authored_variants_and_bounded_bolt_lifetimes() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let root = std::path::Path::new(&root);
    let env = vf4::lighting::Environment::load(root).unwrap().unwrap();
    let mut thunder = vf4::scenery::Thunder::load(root).unwrap().unwrap();
    assert_eq!(thunder.variant, 4);
    assert_eq!(thunder.data.variants[4].bolts.len(), 3);
    assert_eq!(thunder.data.variants[0].bolts.len(), 4);
    assert_eq!(thunder.data.variants[0].bolts[0].angles, [-18932, -22027, 5461]);
    let mut flashes = 0;
    let mut bolts = 0;
    let mut variants = std::collections::BTreeSet::new();
    for _ in 0..2400 {
        thunder.step(&env);
        variants.insert(thunder.variant);
        assert!(thunder.age <= 120);
        assert!(thunder.light.color.is_finite());
        if thunder.sky != 671 {
            flashes += 1;
        }
        for (_, group) in thunder.bolts() {
            bolts += 1;
            assert!(group == 603 || thunder.data.afterimages.contains(&group));
            if group == 603 {
                assert!((3..6).contains(&thunder.age));
            }
        }
    }
    assert!(flashes > 20 && bolts > 20, "flashes {flashes}, bolts {bolts}");
    assert!(variants.len() >= 6, "variant selection {variants:?}");
}

#[test]
fn rome_light_curves_match_original_ps2_samples() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let root = std::path::Path::new(&root);
    let env = vf4::lighting::Environment::load(root).unwrap().unwrap();
    let thunder = vf4::scenery::Thunder::load(root).unwrap().unwrap();
    let data: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_rome_lights.json")).unwrap();
    for row in data["samples"].as_array().unwrap() {
        let index = thunder.data.variants[row["variant"].as_u64().unwrap() as usize].channel;
        let native = env.programs[4].sample_seconds(row["time"].as_f64().unwrap() as f32)[index];
        let original = Vec3::from_array(std::array::from_fn(|i| row["color"][i].as_f64().unwrap() as f32));
        assert!((native.color * 2.0 - original).abs().max_element() < 0.002, "Rome light {native:?}, original {original}, row {row}");
    }
}
