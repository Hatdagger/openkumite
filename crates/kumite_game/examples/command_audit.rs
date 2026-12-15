//! Exercise the disc's demos through the native simulation, recording gaps.
//! cargo run -p kumite_game --example command_audit -- ASSETS OUTPUT.json [CHAR_ID]
use anyhow::{Context, Result};
use kumite_game::virtua_fighter::vf4;
use kumite_game::virtua_fighter::vf4::{
    command::{Commands, Page, Training},
    fight::{Buttons, Fight},
};
use serde_json::json;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    let root = std::path::Path::new(args.get(1).context("assets directory")?);
    let out = args.get(2).context("output JSON")?;
    let only = args.get(3).map(|v| v.to_string_lossy().parse::<usize>()).transpose()?;
    let exercise_only = args.get(4).map(|v| v.to_string_lossy().parse::<u16>()).transpose()?;
    let spheres = args.get(5).is_some_and(|v| v == "--spheres");
    let dirs = ["AKI", "SAR", "LAU", "SHN", "JEF", "PAI", "JAK", "KAG", "LIO", "WOL", "AOI", "BOZ", "BLK", "DUR", "JDK", "MUE"];
    let mut rows = Vec::new();
    for (character, dir) in dirs.into_iter().enumerate().filter(|(id, _)| only.is_none_or(|i| i == *id)) {
        let setup = vf4::setup(root, [dir, "DUR"], "TRA1")?;
        let commands = Commands::load(root, character)?;
        let mut training = Training::new(commands, character);
        let mut passed = 0;
        let mut checked = 0;
        for index in 0..training.commands.entries.len() {
            if exercise_only.is_some_and(|id| id != training.commands.entries[index].id) {
                continue;
            }
            training.exercise = index;
            checked += 1;
            training.page = Page::List;
            training.input(vf4::training::Input::Confirm);
            let mut fight = Fight::training(&setup);
            let expected = training.current().id;
            let frames = training.current().steps.iter().map(|s| s.frames).sum::<u32>().saturating_add(360).min(3600);
            let mut seen = std::collections::BTreeSet::new();
            let mut motions = Vec::new();
            let mut last_revision = 0;
            let mut trace = Vec::new();
            for _ in 0..frames {
                let pads = training.before(&setup, &mut fight, Buttons::default());
                fight.step(&setup, pads);
                training.after(&fight.f[0].move_memory);
                seen.insert(fight.f[0].move_memory.numbers[0]);
                if exercise_only.is_some() {
                    let fighters = [0, 1].map(|i| {
                        let mut value = json!({"motion":fight.f[i].mot.name,"frame":fight.f[i].mot.f,"pos":fight.f[i].pos.to_array(),"hips":setup.hips(i,&fight.f[i]).to_array(),"yaw":fight.f[i].yaw,"air":fight.f[i].air,"crouch":fight.f[i].crouch,"stun":fight.f[i].stun,"mirror":fight.f[i].mot.mirror,"drinks":fight.f[i].drinks,"damage_taken":fight.f[i].damage_taken,"state":format!("{:?}",fight.f[i].state)});
                        if spheres {
                            value["root_zero"] = json!(setup.motion(i, &fight.f[i].mot.name).map(|(m, _)| m.root(0.0, fight.f[i].mot.mirror)));
                            value["mirror"] = json!(fight.f[i].mot.mirror);
                            value["root_channels"] = json!(setup.motion(i, &fight.f[i].mot.name).map(|(m, _)| { let v = m.ch.sample((fight.f[i].mot.f - 1.0).max(0.0)); [v[0], v[1], v[46]] }));
                            let posed = setup.pose(i, &fight.f[i]);
                            let data = &setup.fighters[i];
                            value["joints"] = json!(data.joints.iter().zip(&posed).map(|(j, m)| (&j.name, m.to_cols_array())).collect::<std::collections::BTreeMap<_, _>>());
                            value["neck"] = json!(data.joints.iter().position(|j| j.name == "j_kubi").map(|at| posed[at].to_cols_array()));
                            value["chest"] = json!(data.joints.iter().position(|j| j.name == "STN_MUNE").map(|at| posed[at].to_cols_array()));
                            value["spheres"] = json!(data.spheres.iter().map(|sphere| {
                                data.joints.iter().position(|j| j.name == sphere.joint).map(|at| {
                                    let point = posed[at].transform_point3(glam::Vec3::from(sphere.offset));
                                    [point.x, point.y, point.z, sphere.radius]
                                })
                            }).collect::<Vec<_>>());
                        }
                        value
                    });
                    trace.push(json!({"frame":fight.frame,"fighters":fighters}));
                }
                if last_revision != fight.f[0].move_memory.revision {
                    last_revision = fight.f[0].move_memory.revision;
                    motions.push(json!([fight.frame, fight.f[0].mot.name, fight.f[0].move_memory.numbers[0]]));
                }
                if exercise_only.is_none() && seen.contains(&expected) {
                    break;
                }
            }
            let recognized = seen.contains(&expected);
            passed += usize::from(recognized);
            rows.push(json!({"character":dir,"id":expected,"name_key":training.current().name_key,"recognized":recognized,
                "observed":seen,"motions":motions,"trace":trace,"setup":[training.current().u12,training.current().u16,training.current().u20]}));
        }
        eprintln!("{dir}: {passed}/{checked} demos recognized (not a full gameplay-parity test)");
        // Save after each character so an interrupted audit retains evidence.
        std::fs::write(out, serde_json::to_vec_pretty(&json!({"format":"vf4_command_audit","rows":rows}))?)?;
    }
    Ok(())
}
