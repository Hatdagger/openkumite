use super::*;
use crate::games::tobal2::{EguiLayer, Scene};
use kumite_game::tobal2::{
    fight::{catalog, Fight},
    quest::{
        field::{Event, Place},
        items::Item,
    },
};
use kumite_render::Renderer;
use std::path::PathBuf;

fn menu(root: &Path) -> Result<Menu> {
    let mut menu = Menu::new(false);
    menu.roster = catalog(root)?;
    menu.adventure = Adventure::open(root);
    Ok(menu)
}
fn select(root: &Path, menu: &Menu, rule: Rule) -> Result<Party> {
    let mut p = Party::new("");
    p.rule = rule;
    p.resume = false;
    p.row = 4;
    p.setup(root, menu, 257, 540)?;
    assert_eq!(p.phase, Phase::Select);
    p.select(root, menu, [128, 64, 2, 256])?;
    assert_eq!(p.picks[0].slot, 1);
    assert_eq!(p.picks[1].slot, 0);
    assert_eq!(p.ready, [false, false, false, true]);
    p.select(root, menu, [1; 4])?;
    Ok(p)
}
#[test]
fn invalid_multiplayer_setup_is_rejected() {
    let mut p = Party::new("");
    let menu = Menu::new(false);
    let s = Setup { stage: STAGES.len(), seed: 0, roster: vec![usize::MAX], progress: vec![] };
    assert!(p.start(Path::new(""), &menu, s).is_err());
    assert!(p.resume(Path::new(""), vec![]).is_err());
}
#[test]
fn three_four_and_team_limits() {
    let mut p = Party::new("");
    let m = Menu::new(false);
    let path = Path::new("");
    p.setup(path, &m, 32, 1).unwrap();
    p.setup(path, &m, 64, 1).unwrap();
    assert_eq!(p.count, 3);
    p.setup(path, &m, 16, 1).unwrap();
    p.setup(path, &m, 128, 1).unwrap();
    assert_eq!((p.rule, p.count), (Rule::Teams, 4));
}
#[test]
#[ignore = "requires OK_TOBAL2_EXPORT"]
fn tobal2_play_both_four_player_modes_on_disc() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("disc")?);
    let m = menu(&root)?;
    for rule in [Rule::Free, Rule::Teams] {
        let mut p = select(&root, &m, rule)?;
        assert_eq!(p.phase, Phase::Battle);
        for _ in 0..5401 {
            let g = p.battle.as_ref().context("match")?;
            let pads = std::array::from_fn(|i| g.cpu(i, 2));
            p.step(&root, &m, pads, 0)?;
            if p.phase == Phase::Result {
                break;
            }
        }
        let g = p.battle.as_ref().context("result")?;
        assert_eq!(p.phase, Phase::Result);
        assert!(g.hits.iter().sum::<u16>() > 0);
        p.step(&root, &m, Default::default(), 0)?;
        p.step(&root, &m, [Pad { start: true, ..Default::default() }; 4], 0)?;
        assert_eq!(p.phase, Phase::Select);
    }
    Ok(())
}
#[test]
#[ignore = "requires OK_TOBAL2_EXPORT and a disposable OPENKUMITE_SAVE_DIR"]
fn tobal2_four_heroes_collect_fight_and_resume() -> Result<()> {
    ensure!(std::env::var_os("OPENKUMITE_SAVE_DIR").is_some(), "test save directory required");
    let root = PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("disc")?);
    let m = menu(&root)?;
    let mut p = select(&root, &m, Rule::Quest)?;
    assert_eq!(p.phase, Phase::Field);
    let idle = Default::default();
    for b in [8, 1, 2, 1] {
        p.explore(&root, idle, [b, 0, 0, 0])?;
    }
    assert_eq!(p.heroes[1].progress.quest.as_ref().unwrap().place, Place::Dungeon);
    let sites = p.heroes[0].adventure.field.as_ref().unwrap().sites.clone();
    let item = sites.iter().find(|s| matches!(s.event, Event::Pickup(_))).context("pickup")?;
    let monster = sites.iter().find(|s| matches!(s.event, Event::Encounter(_))).context("encounter")?;
    let bags: Vec<_> = p.heroes.iter().map(|m| m.progress.quest.as_ref().unwrap().pack.bag.len()).collect();
    p.heroes[1].progress.quest.as_mut().unwrap().pos = item.at;
    p.explore(&root, idle, [0, 1, 0, 0])?;
    for (i, m) in p.heroes.iter().enumerate() {
        assert_eq!(m.progress.quest.as_ref().unwrap().pack.bag.len(), bags[i] + usize::from(i == 1));
    }
    p.heroes[2].progress.quest.as_mut().unwrap().pack.insert(Item::Ruby);
    p.heroes[3].progress.quest.as_mut().unwrap().pos = monster.at;
    p.explore(&root, idle, [0, 0, 0, 1])?;
    assert_eq!(p.phase, Phase::Battle);
    assert_eq!(p.battle.as_ref().unwrap().players.len(), 5);
    p.battle.as_mut().unwrap().players[4].hp = 0;
    p.step(&root, &m, idle, 0)?;
    assert_eq!(p.phase, Phase::Result);
    p.finish_encounter(&root)?;
    assert_eq!(p.phase, Phase::Field);
    let data = crate::save::party_progress(4, false).context("party checkpoint")?;
    let mut reload = Party::new("");
    reload.rule = Rule::Quest;
    reload.resume(&root, serde_json::from_str(&data)?)?;
    for (a, b) in p.heroes.iter().zip(&reload.heroes) {
        let q = b.progress.quest.as_ref().unwrap();
        assert!(q.key);
        assert_eq!(a.progress.quest.as_ref().unwrap().hero, q.hero);
        assert_eq!(a.progress.quest.as_ref().unwrap().pack.bag, q.pack.bag);
    }
    assert!(m.progress.quest.is_none());
    Ok(())
}
#[test]
#[ignore = "requires OK_TOBAL2_EXPORT, GPU and disposable save directory"]
fn tobal2_party_camera_and_panels() -> Result<()> {
    let out = PathBuf::from(std::env::var_os("OPENKUMITE_SAVE_DIR").context("test save directory required")?);
    std::fs::create_dir_all(&out)?;
    let root = PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("disc")?);
    let menu = menu(&root)?;
    let mut r = Renderer::headless(960, 720)?;
    let mut scene = Scene::new(&root, &Fight::load(&root)?)?;
    let mut layer = EguiLayer::new(r.device(), r.overlay_format(), None);
    let mut draw = |p: &Party, name: &str| -> Result<()> {
        let mut result = Ok(());
        let mut hud = layer.run(None, r.size(), |ctx| result = scene.party(ctx, &root, p, &menu));
        result?;
        Scene::draw(&mut r, &mut hud)?;
        crate::write_png(&out.join(format!("party-{name}.png")), &r.capture()?)?;
        Ok(())
    };
    let mut p = Party::new("ws://127.0.0.1:3536");
    draw(&p, "setup")?;
    p.row = 4;
    p.setup(&root, &menu, 1, 222)?;
    draw(&p, "picks")?;
    p.select(&root, &menu, [1; 4])?;
    draw(&p, "match")?;
    let mut quest = select(&root, &menu, Rule::Quest)?;
    for k in [8, 1] {
        quest.explore(&root, Default::default(), [k, 0, 0, 0])?;
    }
    for _ in 0..36 {
        quest.explore(
            &root,
            [Pad { left: true, ..Default::default() }, Pad { right: true, ..Default::default() }, Pad { down: true, ..Default::default() }, Pad { up: true, ..Default::default() }],
            [0; 4],
        )?;
    }
    draw(&quest, "quest")?;
    Ok(())
}

#[test]
#[ignore = "needs OK_TOBAL2_EXPORT, a disposable save directory and local Matchbox"]
fn tobal2_four_webrtc_seats_run_the_same_quest_and_team_battle() -> Result<()> {
    ensure!(std::env::var_os("OPENKUMITE_SAVE_DIR").is_some(), "test save directory required");
    let root = PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("disc")?);
    let m = menu(&root)?;
    let signal = std::env::var("OK_TOBAL2_SIGNAL").context("local Matchbox")?;
    for rule in [Rule::Quest, Rule::Teams, Rule::Free] {
        let mut players = Vec::new();
        let code = kumite_net::link::new_token().to_le_bytes();
        for i in 0..4 {
            let mut p = Party::new(&signal);
            p.rule = rule;
            p.method = if i == 0 { 1 } else { 2 };
            p.resume = false;
            p.code = std::array::from_fn(|j| code[j] % 10);
            p.row = 6;
            p.setup(&root, &m, 1, 120 + i)?;
            players.push(p);
        }
        let start = std::time::Instant::now();
        let mut states = [None; 4];
        while states.iter().any(Option::is_none) {
            ensure!(start.elapsed().as_secs() < 40, "room wait {:?} {:?}", rule, players.iter().map(|p| (p.phase, p.tick, p.session.as_ref().map(Session::connected))).collect::<Vec<_>>());
            for (i, p) in players.iter_mut().enumerate() {
                if states[i].is_some() {
                    continue;
                }
                let mut pads = [Pad::default(); 4];
                pads[0] = match p.tick {
                    4 => Pad { buttons: 1, ..Default::default() },
                    20 if rule == Rule::Quest => Pad { buttons: 8, ..Default::default() },
                    35 if rule == Rule::Quest => Pad { buttons: 1, ..Default::default() },
                    50 if rule == Rule::Quest => Pad { buttons: 2, ..Default::default() },
                    65 if rule == Rule::Quest => Pad { buttons: 1, ..Default::default() },
                    _ if p.phase == Phase::Battle => p.battle.as_ref().unwrap().cpu(p.session.as_ref().unwrap().seat().unwrap(), 2),
                    _ => Pad::default(),
                };
                p.step(&root, &m, pads, 0)?;
                if p.tick == 180 {
                    if rule == Rule::Quest {
                        assert_eq!(p.phase, Phase::Field);
                        assert_eq!(p.heroes.len(), 4);
                        assert_eq!(p.heroes[2].progress.quest.as_ref().unwrap().place, Place::Dungeon);
                    } else {
                        assert_eq!(p.phase, Phase::Battle);
                    }
                    states[i] = Some(p.checksum()?);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(states.iter().all(|s| *s == states[0]));
    }
    Ok(())
}
