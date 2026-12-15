#![allow(clippy::unwrap_used, clippy::panic)]
use glam::Mat4;
#[test]
fn facial_nodes_match_ps2_captures() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let root = std::path::Path::new(&root);
    let fixture: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_facial_animation.json")).unwrap();
    for row in fixture["poses"].as_array().unwrap() {
        let code = row["character"].as_str().unwrap();
        let setup = kumite_game::virtua_fighter::vf4::setup(root, [code, "LAU"], "ARE").unwrap();
        let rig = kumite_game::virtua_fighter::vf4::face::Rig::load(root, setup.fighters[0].char_id, 0).unwrap();
        let id = row["face_motion"].as_u64().unwrap() as u32;
        let name = setup.name_of(0, id).unwrap();
        let (motion, _) = setup.motion(0, name).unwrap();
        let frame = row["frame"].as_f64().unwrap() as f32;
        let got = rig.nodes(&motion.ch, frame);
        for (i, expected) in row["nodes"].as_array().unwrap().iter().enumerate() {
            let expected = Mat4::from_cols_array(&std::array::from_fn(|k| expected[k].as_f64().unwrap() as f32));
            let error = got[i].to_cols_array().iter().zip(expected.to_cols_array()).map(|(a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
            assert!(error < 0.0001, "{code} {name} frame {frame}, node {i}: error {error}; got {:?}, expected {:?}", got[i], expected);
        }
    }
}
