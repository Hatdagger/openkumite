//! Resolve assets for a fighter or stage once. No hidden Tag or VF controller.
use super::*;
use kumite_game::crossover::squad::{Format, Squad};

pub(super) fn load_scene(renderer: &Renderer, base: &Path, id: usize) -> Scene {
    let gd = base.join("gamedata");
    SceneSource { assets: &kumite_assets::Assets { root: base.to_owned() }, tag: true, arcade_stages: false, stage_lights: &stage_lights(&gd), scene_lights: &scene_lights(&gd) }
        .stage_scene(renderer, id)
}
pub(super) fn t4_spawn(root: &Path, stage: usize) -> Result<Option<[Vec3; 2]>> {
    let entry = ttt::t4_entry(root, stage).context("missing arena metadata")?;
    Ok(ttt::t4_area(root, stage, entry["start"].as_u64().unwrap_or(0) as usize).map(|p| [Vec3::new(p[0], 0., p[1]) / 1000., Vec3::new(p[2], 0., p[3]) / 1000.]))
}
pub(super) struct Loader<'a> {
    pub root: &'a Path,
    pub renderer: &'a Renderer,
    pub vf_stage: Option<&'a str>,
    pub floor: Option<Arc<kumite_sim::Floor>>,
    pub floor_y: f32,
    pub br3: bool,
    pub cage: bool,
    pub audio: bool,
    /// Every fighter is the CPU's (a match to watch): each game's CPU at its hardest.
    pub hardest: bool,
}
impl Loader<'_> {
    pub(super) fn player(&self, choice: &Choice, ai: bool) -> Result<(Fighter, Body, String)> {
        let renderer = self.renderer;
        let root = self.root;
        let title = choice.title;
        let dir = assets(root, title);
        let name = &choice.name;
        match title {
            Title::Sc2 => {
                let names = kumite_game::soulcalibur2::data::roster(&dir)?;
                let (name, outfit) = name.split_once(':').unwrap_or((name, "1"));
                let id = name.parse::<usize>().ok().filter(|&i| i < names.len()).or_else(|| names.iter().position(|n| norm(n) == norm(name))).context("unknown Soulcalibur II fighter")?;
                let outfit = outfit.parse::<usize>()?;
                ensure!((1..=sc2::costume_count(&dir, id)).contains(&outfit), "unknown Soulcalibur II costume");
                let guest = kumite_game::soulcalibur2::guest::Guest::load(&dir, id)?;
                let skin = sc2::view::Player::load_guest(renderer, &dir, &guest.actor, outfit - 1)?;
                Ok((Fighter::Soul(Box::new(guest)), Body::Soul(Box::new(skin)), names[id].clone()))
            }
            Title::Sc1 => {
                let (who, outfit) = name.split_once(':').unwrap_or((name, "1"));
                let names = ok_soulcalibur_dc_converter::fighters::NAMES;
                let group = match who.parse::<usize>() {
                    Ok(g) => kumite_game::soulcalibur1::group(&g.to_string())?,
                    Err(_) => names.iter().position(|n| !n.is_empty() && norm(n) == norm(who)).context("unknown Soulcalibur fighter")?,
                };
                let slot = outfit.parse::<usize>().ok().filter(|n| (1..=4).contains(n)).context("unknown Soulcalibur costume")? - 1;
                let guest = kumite_game::soulcalibur1::guest::Guest::load(&dir, group)?;
                let weapon = kumite_game::soulcalibur1::weapon(&dir, group).unwrap_or_else(|e| {
                    log::warn!("Soulcalibur fighter {group}: no weapon ({e:#})");
                    None
                });
                let mounts = kumite_game::soulcalibur1::weapon::mounts(&dir, group);
                let body = sc1::Body::load(renderer, &kumite_game::soulcalibur1::costume(&dir, group, slot)?, weapon.as_ref(), mounts)?;
                Ok((Fighter::Soul1(Box::new(guest)), Body::Soul1(Box::new(body)), names[group].to_uppercase()))
            }
            Title::Tobal2 => {
                use kumite_game::tobal2::fight::{catalog, guest::Guest, Pick};
                let (who, outfit) = name.split_once(':').unwrap_or((name, "1"));
                let roster = catalog(&dir)?;
                let slot = who.parse::<usize>().ok().or_else(|| roster.iter().position(|c| norm(&c.name) == norm(who))).context("unknown Tobal 2 fighter")?;
                let entry = roster.get(slot).context("Tobal 2 fighter outside roster")?;
                ensure!(matches!(outfit, "1" | "2") && (outfit == "1" || entry.models[0] != entry.models[1]), "missing Tobal 2 outfit");
                let guest = Guest::load(&dir, Pick { slot, alternate: outfit == "2" })?;
                let model = super::super::tobal2::frame::gpu::skin(renderer, &dir, guest.actor.model)?;
                Ok((Fighter::Tobal(Box::new(guest)), Body::Tobal(Box::new(model)), entry.name.clone()))
            }
            Title::T3 | Title::Ttt => {
                let roster = Roster::load(&dir.join("gamedata"));
                let (i, c) = launch::fighter(&roster, name)?;
                let ch = roster.characters.get(i).context("fighter missing from roster")?;
                let model = *ch.costumes.get(c).context("fighter has no costume")?;
                let controller = Fighter::tekken(title, &kumite_assets::Assets::new(dir)?, model)?;
                let Fighter::Tekken(_, g) = &controller else { bail!("missing Tekken controller") };
                let body = skinned_character(renderer, &g.bodies[0].character, model, false);
                Ok((controller, Body::Tekken(Box::new(body)), ch.name.to_uppercase()))
            }
            Title::T4 => {
                let m: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("packs/t4/manifest.json"))?)?;
                let fighters: Vec<(usize, String)> = m["fighters"].as_array().into_iter().flatten().filter_map(|f| Some((f["id"].as_u64()? as usize, f["name"].as_str()?.to_string()))).collect();
                let (who, costume) = name.split_once(':').unwrap_or((name, "1"));
                let button: u8 = costume.parse().context("T4 costume button")?;
                ensure!((1..=4).contains(&button), "T4 costume button must be 1..4");
                let (id, full) = t4_named(&fighters, who).with_context(|| format!("no Tekken 4 fighter {who:?}"))?;
                let mut t = tekken::t4::T4Fight::load(&dir, [*id; 2], [button; 2], self.floor.clone(), Arc::new(vec![]))?;
                // Apply the same metre conversion to the controller and uploaded normals.
                t.crossover_calibrate();
                if ai {
                    // (the parameters' 5 difficulties 0..4: VS's second, or the last for CPUs alone)
                    let difficulty = if self.hardest { 4 } else { 1 };
                    t.set_cpu([true, false], kumite_sim::t4::cpu::Level { mode: 2, difficulty, stage: 7 });
                }
                let body = skinned_character(renderer, &t.characters[0], usize::MAX, true);
                Ok((Fighter::Tekken4(Box::new(t)), Body::Tekken(Box::new(body)), full.to_uppercase()))
            }
            Title::Vf4 => {
                let m: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("packs/vf4/manifest.json"))?)?;
                let (name, costume) = name.split_once(':').unwrap_or((name, "1"));
                let costume = costume.parse::<usize>().context("VF4 costume number")?;
                let record =
                    m["fighters"].as_array().into_iter().flatten().find(|f| ["dir", "name"].iter().any(|k| f[*k].as_str().is_some_and(|s| norm(s) == norm(name)))).context("no such VF4 fighter")?;
                let code = record["dir"].as_str().context("missing VF4 fighter code")?;
                ensure!(costume > 0 && record["costumes"].get(costume - 1).is_some(), "no VF4 costume {costume} for {code}");
                let v = Virtua::load_costume(&dir, code, self.vf_stage, costume - 1)?;
                let body = vf4front::SoloBody::load(renderer, &v.setup)?;
                Ok((Fighter::Virtua(Box::new(v)), Body::Virtua(Box::new(body)), record["name"].as_str().unwrap_or(code).to_uppercase()))
            }
            Title::Br3 => {
                // VF4's arena light expects a material ambient share. Taking the full
                // ambient as a Tag model clips highlights on both BR3 forms.
                let look = if self.vf_stage.is_some() { [0., 5., AMBIENT_SHARE, 0.] } else { [0.; 4] };
                let (body, f) = br3::Body::load(renderer, &dir, name, self.cage, self.audio, look)?;
                let display = body.name.clone();
                Ok((Fighter::BloodyRoar(Box::new(f)), Body::Beast(Box::new(body)), display))
            }
            Title::Doa2 => {
                let doa2_root = dir;
                let (who, nn) = name.split_once(':').unwrap_or((name, "00"));
                let (fighter, prefix, chr, display) = *doa2play::ROSTER.iter().find(|r| norm(r.0) == norm(who) || norm(r.3) == norm(who)).with_context(|| format!("no DOA2 fighter {who}"))?;
                let nn: u8 = nn.parse().context("DOA2 costume number")?;
                let folder = format!("{prefix}{nn:02}");
                let setup = doa2::setup(&doa2_root, [&folder, &folder], "stage05").or_else(|_| -> Result<_> {
                    // (any stage: only the costume is read)
                    let m = doa2::manifest(&doa2_root)?;
                    let st = m["stages"][0].as_str().context("DOA2 pack has no stages")?.to_string();
                    doa2::setup(&doa2_root, [&folder, &folder], &st)
                })?;
                use kumite_game::dead_or_alive::doa2::action::crossover::Cross;
                let load = if self.br3 { Cross::load_for_br3 } else { Cross::load };
                let mut cross = load(&doa2_root, fighter, chr, nn, self.floor_y, ai)?;
                if ai && self.hardest {
                    cross.hardest_cpu();
                }
                let ch = Arc::new(kumite_assets::Character::load(&setup.fighters[0])?);
                let mut bodies = doa2front::body(renderer, &ch);
                // her drop shadow as the VF4 fighters' (make_shadow_mesh 0x2b4d20): her opaque triangles on the floor,
                // on her first part (all her parts share one skin)
                if let (Some((_, m, _)), Some(opaque)) = (bodies.first_mut(), ch.indices.get(..ch.blend_from)) {
                    let v: Vec<_> = ch.vertices.iter().map(|v| SkinVertex { pos: v.pos, uv: v.uv, joints: v.joints, weights: v.weights, normal: v.normal, look: [0.0; 4] }).collect();
                    renderer.set_shadow(m, &v, opaque);
                }
                // her parts take the arena's ambient by VF4's share, not whole (DOA2's colour x (ambient + lights)):
                // the colour scale and highlight by the share, her own lights' colours divided by it (draw)
                for ((_, m, _), l) in bodies.iter().zip(&ch.part_lights) {
                    if l[10] != 6.0 {
                        let mut l = *l;
                        // (2..5 the colour scale, 5 its alpha, 6..9 the highlight's colour)
                        for i in [2, 3, 4, 6, 7, 8] {
                            l[i] *= AMBIENT_SHARE;
                        }
                        renderer.set_model_doa2(m, l);
                    }
                }
                let faces = doa2front::face_of(&setup.fighters[0], &bodies);
                let cloths = doa2front::cloths_of(&setup.fighters[0], &bodies);
                let chains = doa2front::chains_of(&setup.fighters[0]);

                let sounds = if self.audio { doa2play::Sounds::load(&doa2_root) } else { None };
                let controller = Fighter::Doa(Box::new(cross), ch.clone());
                let body = Doa2Body { ch, bodies, faces, cloths, chains, chains_on: false, sounds };
                Ok((controller, Body::Doa(Box::new(body)), display.into()))
            }
            Title::Br1 | Title::Br2 => {
                let (body, mut controller, name) = psx::Body::load(renderer, root, title, name)?;
                if ai && self.hardest {
                    controller.set_cpu_level(kumite_game::crossover::psx::HARDEST);
                }
                Ok((Fighter::Psx(Box::new(controller)), Body::Psx(Box::new(body)), name))
            }
        }
    }
}
pub(super) fn assets(root: &Path, title: Title) -> PathBuf {
    let p = root.join("packs").join(title.part().kind());
    if !cfg!(target_arch = "wasm32") && title == Title::T3 && !kumite_fs::exists(&p.join("assets/gamedata/roster.json")) && kumite_fs::exists(&root.join("gamedata/roster.json")) {
        return root.to_owned();
    }
    if matches!(title, Title::Br1 | Title::Br2 | Title::Br3 | Title::Tobal2 | Title::Sc2 | Title::Sc1) {
        p
    } else {
        p.join("assets")
    }
}
pub(super) fn installed(root: &Path, title: Title) -> bool {
    let dir = assets(root, title);
    match title {
        Title::T3 | Title::Ttt => kumite_fs::exists(&dir.join("gamedata/roster.json")),
        _ => kumite_fs::exists(&root.join("packs").join(title.part().kind()).join("manifest.json")),
    }
}
impl Runtime {
    pub(super) fn load(root: &Path, args: &[String], mut renderer: Renderer, window: Option<&Window>) -> Result<Self> {
        ensure!(arg(args, "--rules").is_none_or(|s| s == "crossover-v1"), "only --rules crossover-v1 is supported");
        ensure!(!args.iter().any(|s| ["--host", "--join"].contains(&s.as_str())), "use --online CODE or --net-local PORT --net-peer ADDRESS:PORT --net-player 0|1");
        let player = arg(args, "--player").unwrap_or_else(|| "ttt:paul".into());
        let opponent = arg(args, "--opponent").unwrap_or_else(|| "vf4:AKI".into());
        let mut picks = vec![Choice::parse(&player)?, Choice::parse(&opponent)?];
        for (i, key) in [(2, "--player3"), (3, "--player4")] {
            if let Some(value) = arg(args, key) {
                ensure!(picks.len() == i, "--player4 requires --player3");
                picks.push(Choice::parse(&value)?)
            }
        }
        let group = picks.len() > 2;
        // Training (the start menu's TRAINING): one fighter against one opponent, offline, with no clock or rounds.
        let training = args.iter().any(|a| a == "--training");
        ensure!(!training || !group, "Training is one fighter against one opponent");
        ensure!(!training || !args.iter().any(|s| s.starts_with("--net-") || matches!(s.as_str(), "--online" | "--signal" | "--host-room")), "Training is offline only");
        let teams = args.iter().any(|s| s == "--teams");
        ensure!(!teams || picks.len() == 4, "--teams needs four players");
        let format = match (args.iter().any(|s| s == "--tag"), args.iter().any(|s| s == "--team-battle")) {
            (true, true) => bail!("choose --tag or --team-battle"),
            (true, false) => match arg(args, "--tag-rule").as_deref() {
                None | Some("tekken") => Some(Format::Tag),
                Some("doa") => Some(Format::Relay),
                Some(other) => bail!("--tag-rule is tekken or doa, not {other}"),
            },
            (false, true) => Some(Format::Team),
            (false, false) => None,
        };
        ensure!(format.is_none() || picks.len() >= 3, "--tag and --team-battle need three or four players (P1 and P3 against P2 and P4)");
        // With three players, P3 partners P1 and P2 fights alone, unless --solo 1 leaves P1 alone.
        let solo_left = match arg(args, "--solo").as_deref() {
            None | Some("2") => false,
            Some("1") => true,
            Some(other) => bail!("--solo is 1 or 2, not {other}"),
        };
        ensure!(!solo_left || (format.is_some() && picks.len() == 3), "--solo 1 needs a tag or team battle with three players");
        ensure!(format.is_none() || !teams, "--teams is a free 2 vs 2; leave it off for a tag or team battle");
        ensure!(!group || !args.iter().any(|s| s.starts_with("--net-") || matches!(s.as_str(), "--online" | "--signal" | "--host-room")), "online Cross-fight requires two fighters");
        let br3 = picks.iter().any(|p| p.title == Title::Br3);
        let doa_root = assets(root, Title::Doa2);
        let ttt_root = assets(root, Title::Ttt);
        let vf4_root = assets(root, Title::Vf4);
        let t4_root = assets(root, Title::T4);
        let requested = arg(args, "--stage").unwrap_or_else(|| {
            if !br3 && installed(root, Title::T4) {
                "t4:statue".into()
            } else if cage::night_rig_available(&doa_root) {
                "doa2:stage44".into()
            } else if kumite_fs::exists(&doa_root.join("models/stage/stage36.glb")) {
                "doa2:stage36".into()
            } else if picks.iter().any(|p| p.title == Title::Sc2) {
                "sc2:20".into()
            } else if picks.iter().any(|p| p.title == Title::Tobal2) {
                "tobal2:632".into()
            } else if installed(root, Title::Ttt) {
                "ttt:yoshimitsu-a".into()
            } else {
                "vf4:ARE".into()
            }
        });
        let lineup = if group { Lineup::party(&picks, &requested)? } else { Lineup::new(&player, &opponent, &requested)? };
        if group {
            // Use the pack's canonical choices. Different T4 buttons can name the same costume.
            let menu = menu(root);
            for pick in &picks {
                ensure!(
                    menu.games.iter().filter(|g| g.game == pick.title).flat_map(|g| &g.fighters).flat_map(|f| &f.choices).any(|id| id.split_once(':').is_some_and(|(_, name)| name == pick.name)),
                    "choose a listed fighter and outfit for {}",
                    pick.title.part().name()
                );
            }
        }
        for part in lineup.packs() {
            let title = Title::from_part(part).context("missing game")?;
            ensure!(installed(root, title), "missing {} converted pack", part.kind());
        }
        let has = |title| picks.iter().any(|p| p.title == title);
        let mut ai = [false; MAX];
        if let Some(list) = arg(args, "--ai") {
            for s in list.split(',') {
                let n = s.parse::<usize>().context("--ai expects player numbers")?;
                ensure!((1..=picks.len()).contains(&n), "--ai needs an active player");
                ai[n - 1] = true;
            }
        }
        // Survival's opponents are always the CPU.
        let survival = survival::Survival::from_args(args)?;
        ensure!(survival.is_none() || (!group && format.is_none()), "--survival is one fighter against one opponent at a time");
        ensure!(survival.is_none() || !args.iter().any(|s| s.starts_with("--net-") || matches!(s.as_str(), "--online" | "--signal" | "--host-room")), "--survival plays offline only");
        if survival.is_some() {
            ai[1] = true;
        }
        // CPU against CPU (every active seat the AI's): each game's CPU at its hardest difficulty
        let hardest = ai[..picks.len()].iter().all(|&a| a);

        let title_id = lineup.stage.title;
        let stage_name = lineup.stage.name.as_str();
        let tag = kumite_assets::Assets { root: ttt_root.clone() };
        let sound = if has(Title::Ttt) || title_id == Title::Ttt { tekken::sound::SoundData::load(&tag).ok() } else { None };
        renderer.set_settings(kumite_render::RenderSettings { smooth_textures: true, ..Default::default() });
        let mut vf_code = None;
        let mut vf_arena = None;
        let mut spawn = None;
        let mut cage_number = None;
        let mut soul_arena = None;
        let mut soul_ground = None;
        let (scene, mut track, title) = match title_id {
            Title::Sc2 => {
                let dir = assets(root, title_id);
                let stage = stage_name.parse::<usize>()?;
                ensure!(kumite_game::soulcalibur2::STAGES.contains(&stage), "unknown Soulcalibur II arena");
                let ground = kumite_game::soulcalibur2::arena::Arena::load(&dir, stage)?;
                let x = ground.start_x();
                spawn = Some([-x, x].map(|p| Vec3::X * p));
                soul_ground = Some(Arc::new(ground));
                soul_arena = Some(Box::new(sc2::view::Preview::load(&dir, &renderer, stage, true)?));
                (None, None, format!("Soulcalibur II · {stage}"))
            }
            Title::Tobal2 => {
                let scene = super::super::tobal2::frame::gpu::arena(&renderer, &assets(root, title_id), stage_name.parse()?)?;
                (Some(scene), None, format!("Tobal 2 · {stage_name}"))
            }
            Title::Doa2 => {
                let number = match stage_name {
                    "36" | "stage36" => 36,
                    "38" | "stage38" => 38,
                    "44" | "stage44" => 44,
                    _ => bail!("DOA2 crossover stages are doa2:stage36, doa2:stage38 and doa2:stage44"),
                };
                cage_number = Some(number);
                (None, doa2play::Sounds::load(&doa_root).and_then(|s| s.crossover_music()), format!("DOA2 Stage {number}"))
            }
            Title::Vf4 => {
                let manifest: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("packs/vf4/manifest.json"))?)?;
                let name = stage_name;
                let record = manifest["stages"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|s| s["code"].as_str().is_some_and(|c| norm(c) == norm(name)) || s["name"].as_str().is_some_and(|n| norm(n) == norm(name)))
                    .context("no such VF4 arena in the converted pack")?;
                let code = record["code"].as_str().context("VF4 stage code missing")?;

                vf_code = Some(code.to_owned());
                if group || !has(Title::Vf4) {
                    let stage_actor = manifest["fighters"][0]["dir"].as_str().context("missing VF4 arena data")?;
                    vf_arena = Some(Box::new(Virtua::load(&vf4_root, stage_actor, Some(code))?));
                }
                (None, None, record["name"].as_str().unwrap_or(code).to_owned())
            }
            Title::Ttt => {
                let stages: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&ttt_root.join("stages/index.json"))?)?;
                let stage = stages
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|s| s["name"].as_str().is_some_and(|n| norm(n) == norm(stage_name)) || s["id"].as_u64().is_some_and(|id| stage_name.parse::<u64>().ok() == Some(id)))
                    .context("no such TTT arena")?;
                let id = stage["id"].as_u64().context("TTT arena id missing")? as usize;
                let scene = load_scene(&renderer, &ttt_root, id);
                ensure!(!scene.sky.is_empty() || !scene.statics.is_empty(), "TTT arena did not load");

                let track = sound.as_ref().and_then(|s| s.arena_music(id)).cloned();
                (Some(scene), track, stage["name"].as_str().unwrap_or(stage_name).to_string())
            }
            Title::T4 => {
                let arenas = ttt::t4_arenas(&t4_root);
                let (stage, title) = arenas
                    .iter()
                    .find(|(id, n)| norm(n) == norm(stage_name) || stage_name.parse::<usize>().ok().is_some_and(|k| k == *id || k + 200 == *id))
                    .cloned()
                    .context("no such Tekken 4 arena in the converted pack")?;
                let scene = load_scene(&renderer, &t4_root, stage);
                ensure!(!scene.sky.is_empty() || !scene.statics.is_empty(), "Tekken 4 arena did not load");
                spawn = t4_spawn(&t4_root, stage)?;
                let track = ttt::t4_music(&t4_root, stage).map(|p| tekken::sound::Track::plain(&t4_root.join(p), true));

                (Some(scene), track, title)
            }
            _ => bail!("unsupported stage"),
        };
        let loader = Loader {
            root,
            renderer: &renderer,
            vf_stage: vf_code.as_deref(),
            floor: scene.as_ref().and_then(|s| s.floor.clone()),
            floor_y: vf_arena.as_ref().map_or(0., |v| v.setup.stage.floor_y),
            br3,
            cage: cage_number.is_some(),
            audio: !args.iter().any(|a| a == "--mute"),
            hardest,
        };
        let (f0, b0, n0) = loader.player(&lineup.players[0], ai[0]).context("loading player one")?;
        let (f1, b1, n1) = loader.player(&lineup.players[1], ai[1]).context("loading player two")?;
        let mut guests = Vec::new();
        let mut extra_fighters = Vec::new();
        for (i, pick) in picks.iter().enumerate().skip(2) {
            let (fighter, body, name) = loader.player(pick, ai[i]).with_context(|| format!("loading player {}", i + 1))?;
            guests.push((body, name));
            extra_fighters.push(fighter);
        }
        let names = [n0, n1];
        let bodies = [b0, b1];
        let mut game = Match::new([f0, f1], vf_arena, vf_code.is_some());
        game.floor = loader.floor;
        game.sc2_ground = soul_ground;
        if title_id == Title::Tobal2 {
            game.ring_half_width = Some(kumite_game::tobal2::fight::EDGE * kumite_game::tobal2::fight::guest::UNIT);
        }
        game.walls = scene.as_ref().and_then(|s| s.walls.clone());
        if let Some(p) = spawn {
            game.spawn = p;
        }
        let doa_stage = cage_number.map(|n| cage::Arena::load(&renderer, &doa_root, &mut game, n)).transpose()?;
        let vf_stage = if let (Some(code), Some(v)) = (&vf_code, game.vf()) {
            track = vf4front::music(&vf4_root, code, v.setup.fighters[0].char_id);
            Some(vf4front::Arena::load(&renderer, &vf4_root, code, &v.setup, false)?)
        } else {
            None
        };
        // (0: no time limit, the clock the other modes use for infinity)
        game.round_frames = match number(args, "--round-time", 60)? {
            0 => u32::MAX / 2,
            n => n.clamp(1, 600) * 60,
        };
        game.rounds = if survival.is_some() { 1 } else { number(args, "--rounds", 2)?.clamp(1, 9) };
        if let Some(s) = arg(args, "--positions") {
            let p = s.split(',').map(str::parse::<f32>).collect::<std::result::Result<Vec<_>, _>>()?;
            ensure!(p.len() == 4 && p.iter().all(|n| n.is_finite()), "--positions x1,z1,x2,z2 (metres)");
            game.spawn = [Vec3::new(p[0], game.spawn[0].y, p[1]), Vec3::new(p[2], game.spawn[1].y, p[3])];
        }
        let vf = game.vf().map(|v| &v.setup.stage);
        let mut positions = game.spawn;
        for p in &mut positions {
            if let Some(g) = &game.sc2_ground {
                p.y = g.height(*p).context("spawn outside Soulcalibur II arena")?;
            }
            if let Some(g) = &game.doa2_ground {
                p.y = g.height(p.x, p.z);
                ensure!(p.y.is_finite(), "invalid DOA2 ground");
            }
            if let Some(f) = &game.floor {
                p.y = f.under(*p * 1000.0, 0.0) / 1000.0;
            }
            if game.vf4_walls {
                ensure!(vf.context("VF4 stage missing")?.crossover_wall_position(Vec3::Y * p.y, *p, 0.35).distance(*p) < 0.001, "spawn lies outside the VF4 walls: {p:?}");
            }
            ensure!(game.walls.as_ref().is_none_or(|w| !w.blocked(*p * 1000.0)), "spawn lies outside the T4 walk grid: {p:?}");
        }
        game.spawn = positions;
        ensure!(game.spawn.iter().all(|&p| p.distance_squared(game.cage_position(p)) < 1e-8), "spawn lies outside the DOA2 boundary");
        let mut squad = None;
        let party = if let Some(format) = format {
            let mut extra = extra_fighters.into_iter();
            let (a, b) = (extra.next(), extra.next());
            let partners = if solo_left { [None, a] } else { [a, b] };
            let s = Squad::new(&mut game, partners, format, !args.iter().any(|a| a == "--no-intros"))?;
            squad = Some(Box::new(squad::Seats::new(s, std::mem::take(&mut guests), &names, solo_left)));
            None
        } else if group {
            Some(Box::new(Party::new(&mut game, extra_fighters, if teams { Rules::Teams } else { Rules::Free })?))
        } else {
            game.set_training(training);
            game.reset_round();
            if !training && !args.iter().any(|a| a == "--no-intros") {
                game.start_intros();
            }
            None
        };

        let ui = debug::EguiLayer::new(renderer.device(), renderer.overlay_format(), window);
        let calls = super::announcer::Announcers::load(root, args, [lineup.players[0].title, lineup.players[1].title], title_id)?;
        let mut own = overlay::Own::of(root, [&lineup.players[0], &lineup.players[1]], title_id, &game);
        // (DOA2's and VF4's halves need their packs; without one that part keeps the shared style)
        // (tag and group fights swap or add fighters: one shared style)
        let own_hud = if party.is_some() || squad.is_some() {
            own.styles = Default::default();
            own_hud::OwnHud::default()
        } else {
            own_hud::OwnHud::load(&ui.ctx, root, &mut own, [calls.pre_title, calls.post_title])
        };
        let (overlay, announcer) = overlay::Overlay::load(&ui.ctx, root, args, &names, br3, &own)?;
        if let Some(music) = arg(args, "--music") {
            ensure!(music == "t3:jin", "currently supported music override: t3:jin");
            track = announcer.as_ref().and_then(|a| a.music(16)).cloned();
            ensure!(track.is_some(), "T3 Jin Arena music missing from HUD asset pack");
        }
        let t3 = kumite_assets::Assets { root: assets(root, Title::T3) };
        let mut vfx = tekken::vfx::Vfx::new(&tag);
        let mut effect_root = ttt_root;
        let mut effect_sheets = HashMap::new();
        if has(Title::T3) {
            if vfx.data.is_none() {
                vfx = tekken::vfx::Vfx::new(&t3);
                effect_root = t3.root;
            } else if let Some(tag) = vfx.data.as_mut().filter(|data| data.objects_sheet == 0)
                && let Some(data) = tekken::vfx::EffectsData::load(&t3)
            {
                let file = "t3_atlas.png";
                tag.add_t3_objects(data, file);
                effect_sheets.insert(file.to_owned(), effect_atlas(&renderer, &t3.root.join("pictures/effects/atlas.png"), true));
            }
        }
        let effect_texture = effect_atlas(&renderer, &effect_root.join("pictures/effects/atlas.png"), true).unwrap_or_else(|| renderer.texture(1, 1, &[0; 4]));
        let mut sparring = kumite_game::crossover::sparring::Sparring::default();
        if let Some(i) = game.seat(Title::Ttt)
            && ai[i]
            && br3
            && let Fighter::Tekken(_, t) = &game.fighters[i]
        {
            sparring.enable_tag_followups(tekken::ai_data(&tag)?, t.copy_seed, hardest);
        }
        let script = |i: usize| -> Result<Vec<Pad>> {
            if i >= picks.len() {
                return Ok(vec![]);
            }
            let value = arg(args, &format!("--p{}", i + 1)).unwrap_or_default();
            let fighter = if let Some(p) = &party { p.fighter(&game, i) } else { &game.fighters[i] };
            if value.is_empty() {
                return Ok(vec![]);
            }
            if fighter.tekken_buttons() {
                tekken::parse_script(&value)
            } else {
                action_script(&value, fighter.title())
            }
        };
        let scripts = [script(0)?, script(1)?, script(2)?, script(3)?];
        let mut audio = if args.iter().any(|a| a == "--mute") {
            None
        } else if args.iter().any(|a| a == "--shot" || a == "--video") {
            #[cfg(not(target_arch = "wasm32"))]
            {
                Some(audio::Audio::capture())
            }
            #[cfg(target_arch = "wasm32")]
            {
                None
            }
        } else {
            audio::Audio::new()
        };
        if let Some(a) = &mut audio {
            if let Some(stage) = &soul_arena {
                if let Err(e) = sc2::music(&assets(root, Title::Sc2), sc2::battle_music(stage.id), a) {
                    log::warn!("Soulcalibur II music unavailable: {e:#}");
                }
            } else {
                a.music(track.as_ref());
            }
        }

        log::info!("crossover-v1: {} vs {} on {title}; spawn {:?}", names[0], names[1], game.spawn);
        let (se, sound_ids) = if !has(Title::Vf4) && vf_stage.is_none() {
            (Default::default(), Default::default())
        } else {
            let table = |name: &str| kumite_fs::read(&vf4_root.join(name)).with_context(|| format!("missing VF4 {name}, reconvert the VF4 pack"));
            (serde_json::from_slice(&table("audio/se.json")?)?, serde_json::from_slice(&table("gameplay/sounds.json")?)?)
        };
        let net = if group { None } else { network::Network::load(args, root, &lineup, &game, [ai[0], ai[1]])? };
        Ok(Self {
            net,
            scene,
            soul_arena,
            tag_sound: sound,
            effect_sheets,
            effect_root,
            game,
            bodies,
            party,
            squad,
            survival,
            guests,
            doa_stage,
            vf_stage,

            renderer,
            ui,
            names,
            streak: {
                let mut streak = [0; MAX];
                for (n, s) in streak.iter_mut().zip(arg(args, "--streak").unwrap_or_default().split(',')) {
                    *n = s.parse().unwrap_or(0)
                }
                streak
            },
            stage_name: title,
            ai,
            sparring,
            scripts,
            input_frame: 0,
            replay_start: None,
            audio,
            paused: false,
            skip: false,
            sound_state: Default::default(),
            announcer,
            calls,
            vf_root: vf4_root,
            se,
            sound_ids,
            overlay,
            own_hud,
            vfx,
            effect_texture,
            eye: Vec3::new(0.0, 1.5, 4.5),
            effect_frames: 0,
            feet: Default::default(),
            sway: Default::default(),
            grapple_camera_frames: [0; 2],
            preparation_frames: 0,
            sound_count: 0,
            voice_count: [0; MAX],
        })
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod stature;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "needs European BR3, Tag, DOA2 and HUD packs in OPENKUMITE_ASSETS and a GPU"]
fn yoshimitsu_skin_follows_both_bakuryu_drives_and_replay() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    // Keep the Tag inputs from the original reproduction. Changes to the
    // exhibition CPU should not decide which Beast Drives we exercise.
    let pad = include_str!("../../../tests/inputs/yoshimitsu-night-rig.txt");
    let args = ["--player", "br3:bakuryu", "--opponent", "ttt:yoshimitsu", "--stage", "doa2:stage44", "--ai", "1", "--p2", pad, "--rounds", "2"].map(String::from);
    let mut run = Runtime::load(&root, &args, Renderer::headless(320, 180)?, None)?;
    let mut drives = std::collections::BTreeSet::new();
    let mut replay_frames = 0;
    for frame in 0..8000 {
        run.step_all([Pad::default(); MAX])?;
        let game = &run.game;
        if game.phase == CrossPhase::Over {
            break;
        }
        if game.grappling() == Some(0) {
            ensure!(game.pose_override[1].is_some(), "missing partner pose on frame {frame}");
            let (_, b) = game.beast().context("missing BR3 attacker")?;
            drives.insert(b.motion());
        }
        let Some(pose) = game.pose_override[1].as_deref() else { continue };
        replay_frames += usize::from(game.phase == CrossPhase::Replay);
        let Fighter::Tekken(_, g) = &game.fighters[1] else { bail!("missing Tag fighter") };
        let body = &g.bodies[0];
        assert!(pose.iter().all(|m| m.is_finite()), "invalid pose on frame {frame}");
        // On this costume the weighted sleeves and trousers have the same
        // parents and offsets as the arm and leg slots they must follow.
        assert!(!body.twins.is_empty());
        for &(copy, joint) in &body.twins {
            assert!(pose[copy].abs_diff_eq(pose[joint], 1e-4), "{} detached on frame {frame}", body.character.nodes[copy].name);
        }
    }
    assert!(drives.contains(&399) && drives.contains(&391), "observed motions {drives:?}");
    assert!(replay_frames > 0);
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "needs T3, Tag, BR1, BR2, BR3 and VF4 in OPENKUMITE_ASSETS and a GPU"]
fn true_ogre_strikes_and_breath_against_other_games() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let renderer = Renderer::headless(320, 180)?;
    for (ogre, chop, fire) in [("t3:True Ogre", 2153, 2307), ("ttt:True Ogre", 1666, 1785)] {
        for opponent in ["br1:fox", "br2:yugo", "br3:jenny", "br3:bakuryu", "vf4:JDK"] {
            let br3 = opponent.starts_with("br3");
            let loader = Loader { root: &root, renderer: &renderer, vf_stage: None, floor: None, floor_y: 0., br3, cage: false, audio: false, hardest: false };
            let load = |id| -> Result<_> { Ok(loader.player(&Choice::parse(id)?, false)?.0) };
            let mut m = Match::new([load(ogre)?, load(opponent)?], None, false);
            let mut play = |distance: f32, breath: bool, release: bool| -> Result<()> {
                let at = Vec3::X * (distance * 0.5);
                m.spawn = [-at, at];
                m.rematch();
                m.phase = CrossPhase::Fight;
                let mut contacts = vec![];
                let mut checkpoint = None;
                for t in 0..112 {
                    let mut pads = [Pad::default(); 2];
                    if t == 0 {
                        pads[0] = Pad { right: !breath, buttons: if breath { 3 } else { 2 }, ..Pad::default() };
                    }
                    if release {
                        pads[1] = Pad { left: t >= 5, buttons: u8::from(t < 5), ..Pad::default() };
                    }
                    m.step_pads(pads);
                    if t == 61 && breath {
                        let Fighter::Tekken(_, g) = &m.fighters[0] else { unreachable!() };
                        ensure!(!g.fight.objects.list.is_empty(), "{ogre} no fire");
                        checkpoint = Some(m.checkpoint());
                    }
                    contacts.extend(m.hits.iter().filter(|h| h.attacker == 0).map(|h| (h.blocked, h.attack.damage)));
                }
                let blocked = br3 && !breath && !release;
                let miss = distance > 7.;
                let expected = if miss { vec![] } else { vec![(blocked, if breath { fire } else { chop })] };
                assert_eq!(contacts, expected, "{ogre} vs {opponent}, distance {distance}, release {release}");
                let health = m.views[1].health;
                assert_eq!(health == 10000, blocked || miss);
                if let Some(snapshot) = checkpoint {
                    m.rewind(&snapshot);
                    for _ in 62..112 {
                        m.step_pads([Pad::default(); 2]);
                    }
                    assert_eq!(m.views[1].health, health, "{ogre} vs {opponent} after rollback");
                }
                Ok(())
            };
            play(0.78, false, false)?;
            play(0.78, false, true)?;
            play(2.3, true, false)?;
            play(7.2, true, false)?;
        }
    }
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "needs all eight converted packs in OPENKUMITE_ASSETS and a GPU"]
fn all_games_throw_and_receive_in_both_seats() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let renderer = Renderer::headless(320, 180)?;
    let roster = [("t3:paul", 5), ("ttt:jin", 5), ("t4:hwoarang", 10), ("vf4:JDK", 3), ("doa2:kasumi", 3), ("br1:fox", 6), ("br2:yugo", 6), ("br3:jenny", 3)];
    let mut errors = vec![];
    for (n, &(a, pa)) in roster.iter().enumerate() {
        for &(b, pb) in &roster[n + 1..] {
            let loader = Loader { root: &root, renderer: &renderer, vf_stage: None, floor: None, floor_y: 0., br3: b.starts_with("br3"), cage: false, audio: false, hardest: false };
            let load = |id| -> Result<_> { Ok(loader.player(&Choice::parse(id)?, false)?.0) };
            let mut m = Match::new([load(a)?, load(b)?], None, false);
            m.spawn = [Vec3::new(-0.39, 0., 0.), Vec3::new(0.39, 0., 0.)];
            for attacker in 0..2 {
                let target = 1 - attacker;
                m.reset_round();
                m.phase = CrossPhase::Fight;
                m.throws = [0; 2];
                let mut first = None;
                let (mut frames, mut eyes, mut movement, mut turn) = (0, 0, 0f32, 0f32);
                let mut correction = None;
                for t in 0..440 {
                    let mut pads = [Pad::default(); 2];
                    if (6..9).contains(&t) {
                        pads[attacker].buttons = [pa, pb][attacker];
                    }
                    m.step_pads(pads);
                    if m.grappling() == Some(attacker) {
                        frames += 1;
                        let pose = m.pose_override[target].as_deref().context("missing partner skin")?;
                        ensure!(!pose.is_empty() && pose.iter().all(|p| p.is_finite()), "{a}/{b} corrupted pose");
                        let joints = m.presentation_joints(target);
                        if let Some(cam) = m.action_camera {
                            ensure!(cam.eye.is_finite() && cam.target.is_finite() && cam.eye.y > 0., "{a}/{b} camera");
                            let (p, eye) = *first.get_or_insert((joints, cam.eye));
                            movement = movement.max(joints[1].distance(p[1])).max(joints[2].distance(p[2]));
                            turn = turn.max(cam.eye.distance(eye));
                            eyes += 1;
                        }
                        if frames == 15 {
                            correction = Some(m.checkpoint());
                        }
                        if frames == 18
                            && let Some(s) = correction.take()
                        {
                            let expected = (m.action_camera, m.presentation_joints(target), m.views[target].health);
                            m.rewind(&s);
                            for _ in 0..3 {
                                m.step_pads([Pad::default(); 2]);
                            }
                            assert_eq!((m.action_camera, m.presentation_joints(target), m.views[target].health), expected, "rollback {a}/{b}");
                        }
                    }
                }
                let ok = m.throws[attacker] == 1
                    && m.views[target].health < 10000
                    && frames > 15
                    && eyes == frames
                    && movement > 0.1
                    && turn > 0.01
                    && m.grappling().is_none()
                    && m.action_camera.is_none()
                    && m.pose_override[target].is_none();
                if !ok {
                    errors.push(format!(
                        "{a}/{b} attacker {attacker} grabs {:?} health {} frames {frames} eyes {eyes} movement {movement} camera {turn} grip {:?}",
                        m.throws,
                        m.views[target].health,
                        m.grappling()
                    ));
                }
            }
        }
    }
    ensure!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "needs all eight converted packs in OPENKUMITE_ASSETS and a GPU"]
fn all_guest_legs_follow_a_ramp_without_changing_contacts() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let renderer = Renderer::headless(320, 180)?;
    let loader = Loader { root: &root, renderer: &renderer, vf_stage: None, floor: None, floor_y: 0., br3: false, cage: false, audio: false, hardest: false };
    let load = |id| -> Result<_> { Ok(loader.player(&Choice::parse(id)?, false)?.0) };
    let ramp = Arc::new(vec![Vec3::new(-4., -0.4, -4.), Vec3::new(4., 0.4, -4.), Vec3::new(0., 0., 4.)]);
    for (a, b) in [("t3:paul", "ttt:jin"), ("t4:hwoarang", "vf4:JDK"), ("doa2:kasumi", "br3:jenny"), ("br1:fox", "br2:yugo")] {
        let mut game = Match::new([load(a)?, load(b)?], None, false);
        if a == "t3:paul" {
            game.spawn = [Vec3::X * 1.26, Vec3::X * 2.74];
            game.reset_round();
            game.step_pads([Pad::default(); 2]);
            ensure!(game.views[0].forward.x > 0.9 && game.views[1].forward.x < -0.9, "off-centre round start facing");
            game.spawn = [Vec3::NEG_X * 0.8, Vec3::X * 0.8];
            game.reset_round();
        }
        game.phase = CrossPhase::Fight;
        for _ in 0..20 {
            game.step_pads([Pad::default(); 2]);
        }
        let mut feet = kumite_game::crossover::FootPlacement::default();
        let before = game.checksum(0);
        feet.update(&game, Some(&ramp));
        for (i, name) in [a, b].into_iter().enumerate() {
            let old = game.presentation_joints(i);
            let corrected = feet.joints(&game, i);
            ensure!(corrected.iter().all(|p| p.is_finite()), "{name} invalid ramp pose");
            let mut checked = 0;
            for j in [2, 3] {
                if old[j].y <= 0.25 && old[j].y <= old[2].y.min(old[3].y) + 0.025 {
                    let delta = corrected[j] - old[j];
                    ensure!((delta.y - 0.1 * old[j].x).abs() < 0.035, "{name} did not plant {j} {:?} -> {:?}", old[j], corrected[j]);
                    checked += 1;
                }
            }
            ensure!(checked > 0, "{name} no grounded feet at {:?}", &old[2..4]);
        }
        assert_eq!(game.checksum(0), before);
    }
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "needs local T3, BR1, BR2, DOA2, Tag packs and a GPU"]
fn group_knockouts_survive_native_recovery_until_rematch() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let args = ["--player", "t3:0:1", "--opponent", "br1:MIT:1", "--player3", "br2:YUG:1", "--player4", "doa2:kasumi:00", "--stage", "ttt:1", "--ai", "1,2,3,4", "--rounds", "1"].map(String::from);
    let mut run = Runtime::load(&root, &args, Renderer::headless(320, 180)?, None)?;
    let mut defeated = [false; MAX];
    for _ in 0..4200 {
        run.step_all([Pad::default(); MAX])?;
        let party = run.party.as_ref().context("missing party")?;
        for (i, ko) in defeated.iter_mut().enumerate() {
            let hp = party.health(&run.game, i);
            ensure!(!*ko || hp == 0, "defeated seat {} regained life", i + 1);
            *ko = hp == 0;
        }
        if run.game.phase == CrossPhase::Over {
            break;
        }
    }
    assert!(run.game.phase == CrossPhase::Over);
    assert!(defeated.contains(&true));
    assert_eq!(run.party.as_ref().context("missing party")?.out, defeated);
    run.restart();
    let party = run.party.as_ref().context("missing party")?;
    assert_eq!(party.out, [false; MAX]);
    assert_eq!(party.wins, [0; MAX]);
    assert!((0..MAX).all(|i| party.health(&run.game, i) > 0));
    Ok(())
}

#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
#[test]
#[ignore = "needs local BR3 and VF4 packs and a GPU"]
fn uranus_vs_dural_on_castle_has_music_and_audible_contacts() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let args = ["--player", "br3:URA:1", "--opponent", "vf4:DUR:1", "--stage", "vf4:CAS", "--ai", "1,2", "--shot", "capture"].map(String::from);
    let mut run = Runtime::load(&root, &args, Renderer::headless(320, 180)?, None)?;
    assert_eq!(run.names[0], "URANUS");
    let mut contacts = 0;
    let mut sounded = 0;
    for _ in 0..1400 {
        let before = run.sound_count;
        run.step_all([Pad::default(); MAX])?;
        if run.game.phase == CrossPhase::Fight && !run.game.displayed_hits().is_empty() {
            contacts += 1;
            sounded += usize::from(run.sound_count > before);
        }
    }
    ensure!(run.voice_count[0] > 0, "no BR3 fighter voice");
    ensure!(contacts > 0 && sounded == contacts, "{sounded} of {contacts} contact frames produced audio");
    let audio = run.audio.as_ref().context("missing audio")?;
    let events = &audio.capture.as_ref().context("missing audio capture")?.events;
    let peak = |samples: &[f32]| samples.iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
    let effects = video::mix(events, 1400, 0.);
    let mix = video::mix(events, 1400, audio.music_volume);
    let music = effects.iter().zip(&mix).map(|(a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
    println!("Uranus vs Dural: {sounded}/{contacts} contact frames with sound, peaks {} (effects) and {music} (music)", peak(&effects));
    ensure!(peak(&effects) > 0.01 && music > 0.01, "silent effects or music");
    Ok(())
}

#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
#[test]
#[ignore = "needs local BR3 and VF4 packs and a GPU"]
fn skip_one_scene_without_resetting_a_live_match() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let args = ["--player", "br3:URA:1", "--opponent", "vf4:DUR:1", "--stage", "vf4:CAS", "--rounds", "2", "--ai", "1,2", "--mute"].map(String::from);
    let mut r = Runtime::load(&root, &args, Renderer::headless(320, 180)?, None)?;
    let pads = [Pad::default(); MAX];
    for i in 0..2 {
        assert_eq!(r.game.intro_focus(), Some(i));
        assert!(r.request_skip());
        r.step_all(pads)?;
    }
    assert!(r.game.phase == CrossPhase::Ready);
    assert!(!r.request_skip());
    let (mut active, mut results) = (0, 0);
    for _ in 0..14000 {
        match r.game.phase {
            CrossPhase::Over => break,
            CrossPhase::Fight => {
                let tick = r.input_frame;
                assert!(!r.request_skip());
                assert_eq!(r.input_frame, tick);
                active += 1;
            }
            CrossPhase::Replay => {
                assert!(r.request_skip());
                r.step_all(pads)?;
                assert!(r.game.phase == CrossPhase::Result);
                continue;
            }
            CrossPhase::Result => {
                assert!(r.request_skip());
                results += 1;
            }
            CrossPhase::Intro => bail!("match restarted"),
            _ => {}
        }
        r.step_all(pads)?;
    }
    assert!(r.game.phase == CrossPhase::Over && r.game.wins.contains(&2));
    assert!(!r.request_skip());
    assert!(active > 0 && results >= 2);
    Ok(())
}

#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
#[test]
#[ignore = "needs local BR3, TTT and VF4 packs and a GPU"]
fn uranus_chain_and_devil_tail_on_castle() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let args = ["--player", "br3:URA:1", "--opponent", "ttt:DevilAngel:1", "--stage", "vf4:CAS", "--no-intros"].map(String::from);
    let mut run = Runtime::load(&root, &args, Renderer::headless(640, 360)?, None)?;
    let (mut motion, mut fx) = (0.0f32, 0);
    let mut actions = std::collections::BTreeSet::new();
    for _ in 0..480 {
        let mut pads = [Pad::default(); MAX];
        let t = run.input_frame;
        if t == 0 || (85..218).contains(&t) && t % 8 < 3 {
            pads[0].buttons = 6;
        }
        run.step_all(pads)?;
        if run.game.phase != CrossPhase::Fight {
            continue;
        }
        run.draw(None)?;
        let Fighter::Tekken(Title::Ttt, g) = &run.game.fighters[1] else { anyhow::bail!("missing Devil") };
        let ch = &g.bodies[0].character;
        assert_eq!(ch.cloth.len(), 5);
        let (mut pose, mut place) = g.pose(0);
        if let Some(world) = run.feet.pose(&run.game, 1) {
            pose = world.to_vec();
            place = glam::Mat4::IDENTITY;
        }
        let floor = run.game.ground_height(run.game.views[1].position, 1);
        ensure!(floor > 3.);
        let local = glam::Mat4::from_translation(Vec3::NEG_Y * floor) * place;
        let old = pose[102].w_axis;
        // A second draw at the same frame reads the cached chain.
        let mut held = run.sway[1].clone();
        held.apply(ch, run.game.frame, local, &mut pose, &[]);
        motion = motion.max(old.distance(pose[102].w_axis));
        let tail = pose[102];
        held.apply(ch, run.game.frame, local, &mut pose, &[]);
        assert!(tail.abs_diff_eq(pose[102], 1e-5));
        let Some((_, f)) = run.game.beast() else { anyhow::bail!("missing Uranus") };
        actions.insert(f.action());
        if f.attack_effects().iter().any(|e| e.id == 1041) {
            let Body::Beast(body) = &run.bodies[0] else { unreachable!() };
            let mut sheets = vec![];
            body.attacks.draw(&run.renderer, f, run.game.views[0].position, &mut sheets);
            let points: Vec<_> = sheets.iter().flat_map(|s| s.1.iter().chain(&s.2)).map(|p| Vec3::from(p.pos)).collect();
            ensure!(!points.is_empty() && points.iter().all(|p| p.is_finite() && p.distance(run.game.views[0].position) < 5.), "invalid effect vertices at frame {t}");
            if let Some(dir) = std::env::var_os("OK_PICKER_SHOTS") {
                write_png(&PathBuf::from(dir).join(format!("ura-{fx}.png")), &run.renderer.capture()?)?;
            }
            fx += 1;
        }
        if t >= 246 {
            break;
        }
    }
    eprintln!("Uranus actions {actions:?}, {fx} effect frames, Devil tail displacement {motion}");
    ensure!(motion > 0.04 && fx > 0);
    Ok(())
}
