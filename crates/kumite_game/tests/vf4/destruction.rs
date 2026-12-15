use glam::Vec3;
use kumite_game::virtua_fighter::vf4::{
    data::Bank,
    destruction::{matrices, Statues},
};

#[test]
fn retail_statue_selection_timing_and_rubble_persist_across_rounds() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let root = std::path::Path::new(&root);
    let table: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("gameplay/dynamic_lights.json")).unwrap()).unwrap();
    let bank = Bank::load(root, "EP").unwrap();
    let lengths: Vec<_> = bank.motions.iter().map(|m| m.frames).collect();
    let mut s = Statues::load(&table["rome"]).unwrap().unwrap();
    s.step(1, Vec3::ZERO, Vec3::new(25.1, 0.0, -4.2), false, &lengths);
    assert!(s.active.is_none());
    s.step(1, Vec3::ZERO, Vec3::new(25.1, 0.0, -4.2), true, &lengths);
    assert_eq!(s.active, Some((0, 0)));
    assert_eq!(s.static_group(0), Some(53));
    for _ in 0..31 {
        s.step(1, Vec3::ZERO, Vec3::Z, true, &lengths);
    }
    assert_eq!(s.static_group(0), None);
    let sequence = &s.data[0].sequences[0];
    assert_eq!(sequence.group_at(26), None);
    assert_eq!(sequence.group_at(27), Some(138));
    assert_eq!(sequence.group_at(28), Some(138));
    assert_eq!(sequence.group_at(29), Some(139));
    for _ in 0..600 {
        s.step(1, Vec3::ZERO, Vec3::Z, true, &lengths);
    }
    assert_eq!(s.static_group(0), Some(44));
    assert!(s.active.is_none());
    s.step(2, Vec3::ZERO, Vec3::new(-32.2, 0.0, -10.4), true, &lengths);
    assert_eq!(s.active, Some((1, 0)));
    assert_eq!(s.static_group(0), Some(44));
}

#[test]
fn authored_fragments_move_without_humanoid_ik() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let bank = Bank::load(std::path::Path::new(&root), "EP").unwrap();
    for index in [9, 23, 24, 35, 36, 37, 38] {
        let m = &bank.motions[index];
        let start = matrices(m, 0.0);
        let end = matrices(m, (m.frames - 1) as f32);
        assert_eq!(start.len(), 32);
        assert!(start.iter().chain(&end).all(|m| m.is_finite() && (m.determinant() - 1.0).abs() < 0.001));
        assert!(start.iter().zip(end).any(|(a, b)| !a.abs_diff_eq(b, 0.01)), "{} must animate", m.name);
    }
}

#[test]
fn all_converted_costume_chains_stay_finite_and_attached() {
    use glam::Mat4;
    use kumite_game::virtua_fighter::vf4::{
        data::Joint,
        secondary::{Rig, State},
    };
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let root = std::path::Path::new(&root);
    let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let mut tested = 0;
    let mut chains = 0;
    for fighter in manifest["fighters"].as_array().unwrap() {
        for costume in fighter["costumes"].as_array().unwrap() {
            let table: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join(costume["rig"].as_str().unwrap())).unwrap()).unwrap();
            let joints: Vec<_> = table["joints"]
                .as_array()
                .unwrap()
                .iter()
                .map(|j| Joint {
                    name: j["name"].as_str().unwrap().into(),
                    parent: j["parent"].as_u64().map(|v| v as usize),
                    inv_bind: std::array::from_fn(|i| j["inv_bind"][i].as_f64().unwrap() as f32),
                })
                .collect();
            let rig = Rig::load(root, &joints, &[]).unwrap();
            let rest: Vec<_> = joints.iter().map(|j| Mat4::from_cols_array(&j.inv_bind).inverse()).collect();
            let mut state = State::default();
            for frame in 0..180 {
                let move_body = Mat4::from_translation(Vec3::new((frame as f32 * 0.1).sin() * 0.5, 2.0, 0.0)) * Mat4::from_rotation_z((frame as f32 * 0.02).sin());
                let mut posed: Vec<_> = rest.iter().map(|m| move_body * *m).collect();
                let anchors: Vec<_> = rig.chains.iter().map(|c| (posed[c.root] * c.offset).w_axis.truncate()).collect();
                state.step(&rig, &posed, -10.0, frame);
                state.apply(&rig, &mut posed);
                for (c, anchor) in rig.chains.iter().zip(anchors) {
                    let mut parent = anchor;
                    for link in &c.links {
                        let matrix = posed[link.joint];
                        assert!(matrix.is_finite());
                        assert!(matrix.w_axis.truncate().abs_diff_eq(parent, 0.0001));
                        parent = matrix.transform_point3(Vec3::X * link.length);
                    }
                }
            }
            chains += rig.chains.len();
            tested += 1;
        }
    }
    assert!(tested >= 32 && chains > 100, "tested {tested} costumes, {chains} chains");
}
