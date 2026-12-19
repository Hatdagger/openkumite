//! Read display names and available costumes on entering the picker. The
//! selection uses exactly the same game identifiers as command-line launches.
use super::{load::assets, *};
use crate::gamedata::cross::{Character, Menu, Roster as Selection};
use serde_json::Value;

fn read(path: &Path) -> Value {
    kumite_fs::read(path).ok().and_then(|v| serde_json::from_slice(&v).ok()).unwrap_or_default()
}
pub(crate) fn menu(root: &Path) -> Menu {
    roster_menu(root, crate::save::unlock_all_characters())
}

fn roster_menu(root: &Path, all: bool) -> Menu {
    let (games, stages) = rosters(root, all);
    Menu::new(games, stages).with_art(root)
}

/// The installed games' fighters and the arenas (`all`: the locked fighters too), the picker's order.
pub(crate) fn rosters(root: &Path, all: bool) -> (Vec<Selection>, Vec<(String, String)>) {
    let mut games = Vec::new();
    let mut stages = Vec::new();
    let (tag_stage, t4_earned) = if all { (0, 0) } else { crate::save::Records::cross_tekken_unlocks() };
    for title in kumite_game::crossover::registry::titles() {
        let dir = assets(root, title);
        if !load::installed(root, title) {
            continue;
        }
        let id = title.part().kind();
        let manifest = read(&root.join("packs").join(id).join("manifest.json"));
        let mut fighters = Vec::new();
        let mut add = |label: &str, choices: Vec<String>| {
            if !choices.is_empty() {
                fighters.push(Character { label: label.into(), choices });
            }
        };
        match title {
            Title::Sc2 => {
                use kumite_game::soulcalibur2::{data, STAGES};
                let Ok(names) = data::roster(&dir) else { continue };
                let progress = crate::save::load_weapon_master();
                for (i, name) in names.iter().enumerate() {
                    if sc2::roster::available(i, all) || progress.unlocked(i) {
                        add(name, (1..=sc2::costume_count(&dir, i)).map(|n| format!("{id}:{i}:{n}")).collect());
                    }
                }
                for number in STAGES {
                    if kumite_fs::exists(&dir.join(format!("olk/3-{number}.bin"))) {
                        stages.push((format!("SOULCALIBUR II · {number}"), format!("{id}:{number}")));
                    }
                }
            }
            Title::Sc1 => {
                // (the costumes a fighter has: HUMAN.DAT's slots 0-3; read when a fighter loads)
                let Ok(have) = sc1::costumes(&dir) else { continue };
                for (group, name) in ok_soulcalibur_dc_converter::fighters::NAMES.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
                    add(name, (1..=4).filter(|&n| have.get(group).is_some_and(|h| h[n - 1])).map(|n| format!("{id}:{group}:{n}")).collect());
                }
            }
            Title::Tobal2 => {
                let Ok(roster) = kumite_game::tobal2::fight::catalog(&dir) else { continue };
                let progress = crate::save::Records::load_tobal2().tobal2.unwrap_or_default();
                for (slot, ch) in roster.iter().enumerate() {
                    if all || progress.available(slot) {
                        let last = if ch.models[0] == ch.models[1] { 1 } else { 2 };
                        add(&ch.name, (1..=last).map(|n| format!("{id}:{slot}:{n}")).collect());
                    }
                }
                for n in kumite_game::tobal2::quest::STAGES {
                    if kumite_fs::exists(&dir.join(format!("raw/{n:04}.bin"))) {
                        stages.push((format!("TOBAL 2 · {n}"), format!("{id}:{n}")));
                    }
                }
            }
            Title::T3 | Title::Ttt => {
                if !kumite_fs::exists(&dir.join("gamedata/roster.json")) {
                    continue;
                }
                let roster = Roster::load(&dir.join("gamedata"));
                for c in &roster.characters {
                    if c.prefix.is_empty() && (all || roster.ttt.as_ref().is_none_or(|t| t.selectable(tag_stage, c.id))) {
                        add(&c.name, (1..=c.costumes.len()).map(|n| format!("{id}:{}:{n}", c.id)).collect());
                    }
                }
                if title == Title::Ttt {
                    let index = read(&dir.join("stages/index.json"));
                    for s in index.as_array().into_iter().flatten() {
                        if let (Some(n), Some(name)) = (s["id"].as_u64(), s["name"].as_str()) {
                            stages.push((format!("TAG · {name}"), format!("ttt:{n}")));
                        }
                    }
                }
            }
            Title::T4 => {
                for f in manifest["fighters"].as_array().into_iter().flatten() {
                    if let (Some(name), Some(index)) = (f["name"].as_str(), f["id"].as_u64()) {
                        if !all && !crate::t4front::cross_selectable(name, t4_earned) {
                            continue;
                        }
                        let Ok(bytes) = kumite_fs::read(&dir.join(format!("t4/fighters/{index:02}.json"))) else { continue };
                        let Ok(fields) = serde_json::from_slice::<std::collections::BTreeMap<&str, &serde_json::value::RawValue>>(&bytes) else { continue };
                        let Some(costumes) = fields.get("costumes").and_then(|v| serde_json::from_str(v.get()).ok()) else { continue };
                        let list = kumite_sim::t4::MoveList { costumes, ..Default::default() };
                        let mut seen = HashSet::new();
                        add(name, (1..=4).filter(|&n| seen.insert(tekken::t4::costume(&list, index as usize, n, None))).map(|n| format!("t4:{name}:{n}")).collect());
                    }
                }
                for (n, name) in ttt::t4_arenas(&dir) {
                    stages.push((format!("T4 · {name}"), format!("t4:{n}")));
                }
            }
            Title::Vf4 => {
                for f in manifest["fighters"].as_array().into_iter().flatten() {
                    if let Some(code) = f["dir"].as_str() {
                        add(f["name"].as_str().unwrap_or(code), (1..=f["costumes"].as_array().map_or(0, Vec::len)).map(|n| format!("vf4:{code}:{n}")).collect());
                    }
                }
                for s in manifest["stages"].as_array().into_iter().flatten() {
                    if let Some(code) = s["code"].as_str() {
                        stages.push((format!("VF4 · {}", s["name"].as_str().unwrap_or(code)), format!("vf4:{code}")));
                    }
                }
            }
            Title::Doa2 => {
                for (name, prefix, _, display) in doa2play::ROSTER {
                    let choices = manifest["fighters"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|s| {
                            let code = s.as_str()?;
                            let n = code.strip_prefix(prefix)?.parse::<u8>().ok()?;
                            kumite_fs::exists(&dir.join(format!("models/char/{code}.glb"))).then(|| format!("doa2:{name}:{n:02}"))
                        })
                        .collect();
                    add(display, choices);
                }
                for (n, name) in [(44, "NIGHT RIG"), (38, "SUNSET RIG"), (36, "CAGE")] {
                    if kumite_fs::exists(&dir.join(format!("models/stage/stage{n}.glb"))) && (n == 36 || cage::night_rig_available(&dir)) {
                        stages.push((format!("DOA2 · {name}"), format!("doa2:stage{n}")));
                    }
                }
            }
            Title::Br3 => {
                for f in manifest["fighters"].as_array().into_iter().flatten() {
                    if let Some(code) = f["code"].as_str() {
                        if !all && matches!(code, "MBA" | "URA") {
                            continue;
                        }
                        add(f["name"].as_str().unwrap_or(code), (1..=3).map(|n| format!("br3:{code}:{n}")).collect());
                    }
                }
            }
            Title::Br1 | Title::Br2 => {
                if !kumite_fs::exists(&assets(root, Title::Br2).join("engine/tables.okt")) {
                    continue;
                }
                let list = if title == Title::Br1 { "fighters" } else { "characters" };
                for f in manifest[list].as_array().into_iter().flatten() {
                    if let Some(code) = f["code"].as_str() {
                        if !all && title == Title::Br2 && matches!(code, "GAD" | "RON") {
                            continue;
                        }
                        add(f["name"].as_str().unwrap_or(code), (1..=f["costumes"].as_array().map_or(0, Vec::len)).map(|n| format!("{id}:{code}:{n}")).collect());
                    }
                }
            }
        }
        if !fighters.is_empty() {
            games.push(Selection { game: title, fighters });
        }
    }
    // Show a mix of installed games on the first page.
    let featured = ["vf4:NOH", "t4:205", "ttt:1", "vf4:GDN", "doa2:stage44", "t4:204", "vf4:CAS", "ttt:6", "t4:203", "vf4:SUI"];
    stages.sort_by_key(|s| featured.iter().position(|&id| id == s.1).unwrap_or(featured.len()));
    (games, stages)
}

#[test]
#[ignore = "needs converted packs in OPENKUMITE_ASSETS"]
fn crossover_picker_installed_packs() {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").unwrap());
    let menu = roster_menu(&root, true);
    let limited = roster_menu(&root, false);
    for (game, code) in [(Title::Br2, "GAD"), (Title::Br2, "RON"), (Title::Br3, "URA"), (Title::Br3, "MBA")] {
        let contains = |m: &Menu| m.games.iter().filter(|g| g.game == game).flat_map(|g| &g.fighters).any(|f| f.choices[0].split(':').nth(1) == Some(code));
        assert!(contains(&menu) && !contains(&limited), "{game:?} {code}");
    }
    for r in &menu.games {
        println!("{:?} {} fighters {} costumes", r.game, r.fighters.len(), r.fighters.iter().map(|f| f.choices.len()).sum::<usize>());
        for id in r.fighters.iter().flat_map(|f| &f.choices) {
            assert_eq!(Choice::parse(id).unwrap().title, r.game);
        }
    }
    println!("{} arenas", menu.stages.len());
    assert_eq!(menu.games.len(), kumite_game::crossover::registry::titles().count());
    for game in [Title::T4, Title::Ttt, Title::Vf4, Title::Doa2, Title::Tobal2, Title::Sc2] {
        assert!(menu.stages.iter().any(|s| Choice::parse(&s.1).unwrap().title == game), "{game:?}");
    }
}
