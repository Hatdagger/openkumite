//! Native command-line experiment. Does not select a main game or write records.
mod br3;
mod cage;
use super::*;
use anyhow::{bail, ensure};
use glam::Vec3;
use kumite_game::crossover::{Match, Phase as CrossPhase};
use kumite_vf4::fight::Buttons;
use std::{collections::HashSet, path::PathBuf, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::WindowId,
};

fn arg(args: &[String], n: &str) -> Option<String> {
    args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned()
}
fn number(args: &[String], n: &str, default: u32) -> Result<u32> {
    arg(args, n).map(|s| s.parse().with_context(|| format!("{n}: expected a nonnegative integer"))).unwrap_or(Ok(default))
}
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The Tekken 4 fighter (id, name) `name` names: his whole name, else its first or last word ("law": Marshall Law).
fn t4_named<'a>(fighters: &'a [(usize, String)], name: &str) -> Option<&'a (usize, String)> {
    let want = norm(name);
    let end = |f: &&(usize, String)| [f.1.split_whitespace().next(), f.1.split_whitespace().last()].into_iter().flatten().any(|w| norm(w) == want);
    fighters.iter().find(|f| norm(&f.1) == want).or_else(|| fighters.iter().find(end))
}

/// The share of the arena's ambient a DOA2 part takes (VF4's fighters take a share by material).
const AMBIENT_SHARE: f32 = 0.5;

/// The second seat's Dead or Alive 2 costume as drawn (doa2play's Bout parts): its chains, cloths and face.
struct Doa2Body {
    ch: kumite_assets::Character,
    bodies: Vec<(bool, SkinnedModel, Vec<u32>)>,
    faces: (kumite_doa2::face::Targets, Vec<usize>),
    cloths: (kumite_doa2::cloth::Cloths, Vec<usize>),
    chains: kumite_doa2::chains::Chains,
    chains_on: bool,
    sounds: Option<doa2play::Sounds>,
}

impl Doa2Body {
    fn step(&mut self, x: &kumite_doa2::action::crossover::Cross) {
        let s = &x.f.sides[0];
        let inv: Vec<_> = s.sk.bones.iter().take(15).map(kumite_doa2::vmath::Mat::rigid_inverse).collect();
        if self.chains_on {
            self.chains.step(&s.sk.bones, &inv, x.ground());
        } else {
            self.chains.reset(&s.sk.bones, &inv, x.ground());
        }
        let body = kumite_doa2::cloth::Body { bones: &s.sk.bones, inv: &inv, held: self.cloths.0.held(&s.sk.bones) };
        self.cloths.0.frame(!self.chains_on, &body, x.ground(), s);
        self.chains_on = true;
    }

    /// The way side 0's hips face: across its thighs (`_L` the fighter's left; +x left, +z front at rest).
    fn facing(&self, x: &kumite_doa2::action::crossover::Cross) -> Option<Vec3> {
        let at = |name: &str| self.ch.nodes.iter().position(|n| n.name == name).and_then(|i| x.f.sides[0].sk.bones.get(i)).map(|m| Vec3::from_slice(&m.0[3][..3]));
        let left = (at("thigh_L")? - at("thigh_R")?).with_y(0.0);
        left.cross(Vec3::Y).try_normalize()
    }

    /// Its parts posed by side 0's bones (or the match's world pose for a paired action), face and cloths placed.
    fn draw(&self, r: &Renderer, x: &kumite_doa2::action::crossover::Cross, pose: Option<&[glam::Mat4]>, light: Option<&kumite_render::StageLight>) -> Vec<&SkinnedModel> {
        let s = &x.f.sides[0];
        let mut nodes: Vec<glam::Mat4> = (0..self.ch.nodes.len()).map(|b| s.sk.bones.get(b).map_or(glam::Mat4::IDENTITY, |m| glam::Mat4::from_cols_slice(&m.0.concat()))).collect();
        if let Some(pose) = pose {
            for (n, p) in nodes.iter_mut().zip(pose) {
                *n = *p;
            }
        } else {
            let inv: Vec<_> = s.sk.bones.iter().take(15).map(kumite_doa2::vmath::Mat::rigid_inverse).collect();
            for (j, m) in self.chains.joints(&s.sk.bones, &inv) {
                if let Some(n) = nodes.get_mut(j) {
                    *n = glam::Mat4::from_cols_slice(&m.0.concat());
                }
            }
        }
        let skin = self.ch.skin_matrices(&nodes, glam::Mat4::IDENTITY);
        // the arena's key and first other light as the fighter's own lights 0 and 1 (the arena is not a DOA2 stage)
        let own = light.map(|l| [(l.toward, l.key / AMBIENT_SHARE), l.more.map_or((l.toward, Vec3::ZERO), |m| (m[0].1, m[0].0 / AMBIENT_SHARE))]);
        for (_, m, _) in &self.bodies {
            r.update_bones(m, &skin);
            r.set_model_doa2_lights(m, own);
        }
        let hands = x.f.hands[0].map(|h| h.shown());
        let placed = if pose.is_none() { doa2front::cloth_places(&self.cloths.0, &self.ch, &skin) } else { Vec::new() };
        doa2front::face(r, &self.ch, &self.bodies, &self.faces, &x.f.faces[0], &hands, x.f.chests[0].out, (&placed, &self.cloths.1));
        // opaque parts first
        let mut parts: Vec<&(bool, SkinnedModel, Vec<u32>)> = self.bodies.iter().collect();
        parts.sort_by_key(|m| m.0);
        parts.into_iter().map(|m| &m.1).collect()
    }
}

struct Runtime {
    app: Box<App>,
    game: Match,
    vf: Option<vf4front::SoloBody>,
    br3: Option<br3::Body>,
    br3_cpu: Option<br3::cpu::Cpu>,
    doa2: Option<Doa2Body>,
    doa_stage: Option<cage::Arena>,
    vf_stage: Option<vf4front::Arena>,
    tekken: Option<SkinnedModel>,
    renderer: Renderer,
    ui: debug::EguiLayer,
    names: [String; 2],
    stage_name: String,
    ai: [bool; 2],
    sparring: kumite_game::crossover::sparring::Sparring,
    scripts: (Vec<Pad>, Vec<Buttons>),
    input_frame: usize,
    audio: Option<audio::Audio>,
    paused: bool,
    sound_state: kumite_game::sound::SoundState,
    announcer: kumite_game::sound::SoundData,
    vf_root: PathBuf,
    se: serde_json::Value,
    sound_ids: serde_json::Value,
    hud: hud::Hud,
    art: art::Art,
    hud_info: hud::HudInfo,
    vfx: kumite_game::vfx::Vfx,
    effect_texture: Arc<kumite_render::Texture>,
    eye: Vec3,
    effect_frames: u64,
    grapple_camera_frames: [u64; 2],
    preparation_frames: u64,
    sound_count: u64,
    voice_count: [u64; 2],
}

impl Runtime {
    fn load(root: &Path, args: &[String], mut renderer: Renderer) -> Result<Self> {
        ensure!(arg(args, "--rules").is_none_or(|s| s == "crossover-v1"), "only --rules crossover-v1 is supported");
        ensure!(!args.iter().any(|s| ["--online", "--host", "--join"].contains(&s.as_str())), "crossover-v1 is offline only");
        let ttt_root = root.join("packs/ttt/assets");
        let vf4_root = root.join("packs/vf4/assets");
        let t4_root = root.join("packs/t4/assets");
        let opponent = arg(args, "--opponent").unwrap_or_else(|| "vf4:AKI".into());
        let br3_choice = opponent.strip_prefix("br3:");
        let doa_root = root.join("packs/doa2/assets");
        let requested = arg(args, "--stage").unwrap_or_else(|| {
            if br3_choice.is_none() {
                "t4:statue".into()
            } else if cage::night_rig_available(&doa_root) {
                "doa2:stage44".into()
            } else if doa_root.join("models/stage/stage36.glb").is_file() {
                "doa2:stage36".into()
            } else {
                "ttt:yoshimitsu-a".into()
            }
        });
        let player = arg(args, "--player").unwrap_or_else(|| "ttt:paul".into());
        let t4_player = player.starts_with("t4:");
        let doa_player = player.strip_prefix("doa2:");
        ensure!(doa_player.is_none() || br3_choice.is_some(), "a DOA2 player requires --opponent br3:NAME");
        let mut ai = [false; 2];
        if let Some(list) = arg(args, "--ai") {
            for s in list.split(',') {
                match s {
                    "1" => ai[0] = true,
                    "2" => ai[1] = true,
                    _ => bail!("--ai expects 1, 2, or 1,2"),
                }
            }
        }
        let doa_seat = usize::from(doa_player.is_none());
        for (name, p) in [("TTT", &ttt_root), ("VF4", &vf4_root)] {
            ensure!(p.is_dir(), "missing {name} converted pack: {}", p.display());
        }
        let layers = if requested.starts_with("t4:") || t4_player {
            ensure!(t4_root.is_dir(), "missing Tekken 4 converted pack: {}", t4_root.display());
            vec![t4_root.clone()]
        } else {
            vec![]
        };
        kumite_fs::set_layers(&ttt_root, layers);
        save::set_read_only();
        let app_args = vec!["openkumite".into(), "--mute".into()];
        let mut app = new_app(ttt_root.clone(), app_args)?.context("could not initialize crossover assets")?;
        let name = player.strip_prefix("ttt:").or_else(|| player.strip_prefix("t4:")).or(doa_player).context("crossover P1 must be ttt:NAME, t4:NAME or doa2:NAME against BR3")?;
        // `t4:NAME`: Tekken 4's own fighter, played and drawn from its pack; Tag's namesake only sizes him (a fighter
        // Tag has not keeps Tekken 4's size, Tag's first fighter then holding the Tag seat his replaces, unseen)
        let t4_fighter = if t4_player {
            let m: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("packs/t4/manifest.json"))?)?;
            let fighters: Vec<(usize, String)> = m["fighters"].as_array().into_iter().flatten().filter_map(|f| Some((f["id"].as_u64()? as usize, f["name"].as_str()?.to_string()))).collect();
            let name = name.split(':').next().unwrap_or(name);
            Some(t4_named(&fighters, name).cloned().with_context(|| format!("no Tekken 4 fighter {name:?} (names: {})", fighters.iter().map(|f| f.1.as_str()).collect::<Vec<_>>().join(", ")))?)
        } else {
            None
        };
        let tag = match &t4_fighter {
            Some((_, full)) => [full.as_str()].into_iter().chain(full.split_whitespace()).find_map(|n| launch::fighter(&app.roster, n).ok()),
            None if doa_player.is_some() => None,
            None => Some(launch::fighter(&app.roster, name)?),
        };
        let (index, costume) = tag.unwrap_or((0, 0));
        let fighter = app.roster.characters.get(index).context("Tekken Tag's roster is empty")?;
        let model = *fighter.costumes.get(costume).context("fighter has no model")?;
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("packs/vf4/manifest.json"))?)?;
        // `doa2:NAME[:NN]`: a Dead or Alive 2 fighter (its costume NN, default 00).
        let doa2 = match doa_player.or_else(|| opponent.strip_prefix("doa2:")) {
            Some(spec) => {
                let (who, nn) = spec.split_once(':').unwrap_or((spec, "00"));
                let r = doa2play::ROSTER.iter().find(|r| norm(r.0) == norm(who) || norm(r.3) == norm(who)).with_context(|| format!("no DOA2 fighter {who}"))?;
                let nn: u8 = nn.parse().context("doa2:NAME:NN, NN a costume number")?;
                let doa2_root = root.join("packs/doa2/assets");
                ensure!(doa2_root.is_dir(), "missing Dead or Alive 2 converted pack: {}", doa2_root.display());
                Some((*r, nn, doa2_root))
            }
            None => None,
        };
        let vf_name = match doa2.is_some() || br3_choice.is_some() {
            true => manifest["fighters"].as_array().and_then(|f| f.first()).and_then(|f| f["dir"].as_str()).context("VF4 pack has no fighters")?.to_string(),
            false => opponent.strip_prefix("vf4:").context("crossover P2 must be vf4:CODE, doa2:NAME or br3:NAME")?.to_uppercase(),
        };
        let vf_display = manifest["fighters"].as_array().into_iter().flatten().find(|f| f["dir"] == vf_name).and_then(|f| f["name"].as_str()).unwrap_or(&vf_name).to_uppercase();
        let mut names = [t4_fighter.as_ref().map_or(&fighter.name, |f| &f.1).to_uppercase(), vf_display];
        if let Some(((.., display), _, _)) = &doa2 {
            names[doa_seat] = display.to_string();
        }
        renderer.set_settings(kumite_render::RenderSettings { smooth_textures: true, ..Default::default() });
        let mut doa_stage = None;
        let (mut game, scene, vf_stage, mut track, title) = if let Some(name) = requested.strip_prefix("doa2:") {
            let number = match name {
                "36" | "stage36" => 36,
                "38" | "stage38" => 38,
                "44" | "stage44" => 44,
                _ => bail!("DOA2 crossover stages are doa2:stage36, doa2:stage38 and doa2:stage44"),
            };
            let mut game = Match::load(&app.assets, model, &vf4_root, &vf_name)?;
            doa_stage = Some(cage::Arena::load(&renderer, &doa_root, &mut game, number)?);
            let track = doa2play::Sounds::load(&doa_root).and_then(|s| s.music(0));
            (game, None, None, track, format!("DOA2 Stage {number}"))
        } else if let Some(name) = requested.strip_prefix("vf4:") {
            let record = manifest["stages"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|s| s["code"].as_str().is_some_and(|c| norm(c) == norm(name)) || s["name"].as_str().is_some_and(|n| norm(n) == norm(name)))
                .context("no such VF4 arena in the converted pack")?;
            let code = record["code"].as_str().context("VF4 stage code missing")?;
            let game = Match::load_vf4_stage(&app.assets, model, &vf4_root, &vf_name, code)?;
            let arena = vf4front::Arena::load(&renderer, &vf4_root, code, &game.setup, false)?;
            let track = vf4front::music(&vf4_root, code, game.setup.fighters[0].char_id);
            (game, None, Some(arena), track, record["name"].as_str().unwrap_or(code).to_string())
        } else if let Some(stage_name) = requested.strip_prefix("ttt:") {
            let stages: serde_json::Value = serde_json::from_slice(&std::fs::read(ttt_root.join("stages/index.json"))?)?;
            let stage = stages
                .as_array()
                .into_iter()
                .flatten()
                .find(|s| s["name"].as_str().is_some_and(|n| norm(n) == norm(stage_name)) || s["id"].as_u64().is_some_and(|id| stage_name.parse::<u64>().ok() == Some(id)))
                .context("no such TTT arena")?;
            let id = stage["id"].as_u64().context("TTT arena id missing")? as usize;
            let scene = app.stage_scene(&renderer, id);
            ensure!(!scene.sky.is_empty() || !scene.statics.is_empty(), "TTT arena did not load");
            let mut game = Match::load(&app.assets, model, &vf4_root, &vf_name)?;
            game.floor = scene.floor.clone();
            game.walls = scene.walls.clone();
            let track = app.sound.as_ref().and_then(|s| s.arena_music(id)).cloned();
            (game, Some(scene), None, track, stage["name"].as_str().unwrap_or(stage_name).to_string())
        } else {
            let stage_name = requested.strip_prefix("t4:").context("crossover stage must be ttt:NAME, t4:NAME, vf4:NAME/CODE or doa2:stage36/38/44")?;
            let arenas = ttt::t4_arenas(&ttt_root);
            let (stage, title) = arenas
                .iter()
                .find(|(id, n)| norm(n) == norm(stage_name) || stage_name.parse::<usize>().ok().is_some_and(|k| k == *id || k + 200 == *id))
                .cloned()
                .context("no such Tekken 4 arena in the converted pack")?;
            let scene = app.stage_scene(&renderer, stage);
            ensure!(!scene.sky.is_empty() || !scene.statics.is_empty(), "Tekken 4 arena did not load");
            let mut game = Match::load(&app.assets, model, &vf4_root, &vf_name)?;
            game.walls = scene.walls.clone();
            game.floor = scene.floor.clone();
            let entry = ttt::t4_entry(&ttt_root, stage).context("missing arena metadata")?;
            if let Some(p) = ttt::t4_area(&ttt_root, stage, entry["start"].as_u64().unwrap_or(0) as usize) {
                game.spawn = [Vec3::new(p[0], 0.0, p[1]) / 1000.0, Vec3::new(p[2], 0.0, p[3]) / 1000.0];
            }
            let track = ttt::t4_music(&ttt_root, stage).map(|p| kumite_game::sound::Track::plain(&ttt_root.join(p), true));
            (game, Some(scene), None, track, title)
        };
        if let Some((id, _)) = t4_fighter {
            game.t4 = Some(kumite_game::t4::T4Fight::load(&t4_root, [id, id], [1, 1], game.floor.clone(), Arc::new(vec![]))?);
            game.t4_own_size = tag.is_none();
        }
        game.round_frames = number(args, "--round-time", 60)?.clamp(1, 600) * 60;
        game.rounds = number(args, "--rounds", 2)?.clamp(1, 9);
        if let Some(s) = arg(args, "--positions") {
            let p = s.split(',').map(str::parse::<f32>).collect::<std::result::Result<Vec<_>, _>>()?;
            ensure!(p.len() == 4 && p.iter().all(|n| n.is_finite()), "--positions x1,z1,x2,z2 (metres)");
            game.spawn = [Vec3::new(p[0], game.spawn[0].y, p[1]), Vec3::new(p[2], game.spawn[1].y, p[3])];
        }
        for p in &mut game.spawn {
            if let Some(g) = &game.doa2_ground {
                p.y = g.height(p.x, p.z);
                ensure!(p.y.is_finite(), "invalid DOA2 ground");
            }
            if let Some(f) = &game.floor {
                p.y = f.under(*p * 1000.0, 0.0) / 1000.0;
            }
            if game.vf4_walls {
                ensure!(game.setup.stage.crossover_wall_position(Vec3::Y * p.y, *p, 0.35).distance(*p) < 0.001, "spawn lies outside the VF4 walls: {p:?}");
            }
            ensure!(game.walls.as_ref().is_none_or(|w| !w.blocked(*p * 1000.0)), "spawn lies outside the T4 walk grid: {p:?}");
        }
        ensure!(game.spawn.iter().all(|&p| p.distance_squared(game.cage_position(p)) < 1e-8), "spawn lies outside the DOA2 boundary");
        let br3 = if let Some(choice) = br3_choice {
            let (body, fighter) = br3::Body::load(&renderer, &root.join("packs/br3"), choice, doa_stage.is_some(), !args.iter().any(|a| a == "--mute"))?;
            names[1].clone_from(&body.name);
            game.br3 = Some(fighter);
            Some(body)
        } else {
            None
        };
        let doa2 = match doa2 {
            Some(((fighter, prefix, chr, _), nn, doa2_root)) => {
                let folder = format!("{prefix}{nn:02}");
                let setup = kumite_doa2::setup(&doa2_root, [&folder, &folder], "stage05").or_else(|_| -> Result<_> {
                    // (any stage: only the costume is read)
                    let m = kumite_doa2::manifest(&doa2_root)?;
                    let st = m["stages"][0].as_str().context("DOA2 pack has no stages")?.to_string();
                    kumite_doa2::setup(&doa2_root, [&folder, &folder], &st)
                })?;
                use kumite_doa2::action::crossover::Cross;
                let load = if br3.is_some() { Cross::load_for_br3 } else { Cross::load };
                game.doa2 = Some(load(&doa2_root, fighter, chr, nn, game.spawn[doa_seat].y, ai[doa_seat])?);
                let ch = kumite_assets::Character::load(&setup.fighters[0])?;
                let mut bodies = doa2front::body(&renderer, &ch);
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
                game.doa2_character = Some(ch.clone());
                let sounds = if args.iter().any(|a| a == "--mute") { None } else { doa2play::Sounds::load(&doa2_root) };
                Some(Doa2Body { ch, bodies, faces, cloths, chains, chains_on: false, sounds })
            }
            None => None,
        };
        game.reset_round();
        if !args.iter().any(|a| a == "--no-intros") {
            game.start_intros();
        }
        let tekken = doa_player
            .is_none()
            .then(|| skinned_character(&renderer, game.t4.as_ref().map_or(&game.tekken.bodies[0].character, |t| &*t.characters[0]), if t4_player { usize::MAX } else { model }, t4_player));
        let vf = if br3.is_none() && doa2.is_none() { Some(vf4front::SoloBody::load(&renderer, &game.setup)?) } else { None };
        let ui = debug::EguiLayer::new(renderer.device(), renderer.overlay_format(), None);
        let hud_root = if let Some(p) = arg(args, "--hud-assets") {
            PathBuf::from(p)
        } else {
            [ttt_root.join("t3"), root.join("packs/t3/assets"), root.join("t3"), root.to_path_buf()]
                .into_iter()
                .find(|p| p.join("gamedata/screens.json").is_file())
                .context("Tekken 3 HUD artwork missing: use --hud-assets PATH to converted T3 assets (or the TTT pack's t3 extras)")?
        };
        // HUD media may come from T3 format 7: only the unchanged sound/music tables are read, never its simulation data.
        let announcer = kumite_game::sound::SoundData::load(&kumite_assets::Assets { root: hud_root.clone() }).context("Tekken 3 announcer audio missing from HUD assets")?;
        if let Some(music) = arg(args, "--music") {
            ensure!(music == "t3:jin", "currently supported music override: t3:jin");
            track = announcer.music(16).cloned();
            ensure!(track.is_some(), "T3 Jin Arena music missing from HUD asset pack");
        }
        let art = art::Art::load(&ui.ctx, &hud_root);
        let mut data = hud::HudData::load(&art.screens, &serde_json::Value::Null);
        ensure!(data.bar_w() > 0 && !art.fonts.is_empty(), "--hud-assets must contain the converted Tekken 3 HUD and fonts");
        let hud_info = hud::HudInfo { models: [usize::MAX - 1, usize::MAX], names: names.clone(), humans: [true, true], ..Default::default() };
        for i in 0..2 {
            data.extra_names.insert(hud_info.models[i], names[i].clone());
        }
        let mut hud = hud::Hud::new(data);
        if game.br3.is_some() {
            hud.beast = Some(hud::beast::Gauge::load(&ui.ctx, &root.join("packs/br3"))?);
        }
        hud.reset(&hud_info);
        let vfx = kumite_game::vfx::Vfx::new(&app.assets);
        ensure!(vfx.data.as_ref().is_some_and(|d| !d.bursts.is_empty()), "TTT effect paths missing from converted pack");
        let effect_texture = effect_atlas(&renderer, &ttt_root.join("pictures/effects/atlas.png"), true).context("TTT effect atlas missing")?;
        let mut sparring = kumite_game::crossover::sparring::Sparring::default();
        if ai[0] && br3.is_some() && !t4_player && doa_player.is_none() {
            sparring.enable_tag_followups(app.ai.clone(), game.tekken.copy_seed);
        }
        let br3_cpu = br3.as_ref().filter(|_| ai[1]).map(|body| br3::cpu::Cpu::load(&root.join("packs/br3"), &body.code)).transpose()?;
        if let Some(t4) = game.t4.as_mut().filter(|_| ai[0]) {
            // Tekken 4's own CPU plays its seat, at VS BATTLE's level with the default GAME DIFFICULTY (t4front's cpu_level)
            t4.set_cpu([true, false], kumite_sim::t4::cpu::Level { mode: 2, difficulty: 1, stage: 7 });
        }
        let p1 = if doa_player.is_some() {
            vf_script(&arg(args, "--p1").unwrap_or_default())?
                .into_iter()
                .map(|b| Pad { left: b.left, right: b.right, up: b.up, down: b.down, buttons: u8::from(b.g) | (u8::from(b.p) << 1) | (u8::from(b.k) << 2), ..Default::default() })
                .collect()
        } else {
            arg(args, "--p1").map(|s| kumite_game::parse_script(&s)).transpose()?.unwrap_or_default()
        };
        let p2 = arg(args, "--p2").map(|s| vf_script(&s)).transpose()?.unwrap_or_default();
        let mut audio = if args.iter().any(|a| a == "--mute") {
            None
        } else if args.iter().any(|a| a == "--shot" || a == "--video") {
            Some(audio::Audio::capture())
        } else {
            audio::Audio::new()
        };
        if let Some(a) = &mut audio {
            a.music(track.as_ref());
        }
        app.scene = scene;
        log::info!("crossover-v1: {} vs {} on {title}; spawn {:?}", names[0], names[1], game.spawn);
        let (se, sound_ids) = if br3.is_some() && !vf4_root.join("audio/se.json").is_file() {
            (Default::default(), Default::default())
        } else {
            let table = |name: &str| std::fs::read(vf4_root.join(name)).with_context(|| format!("missing VF4 {name}, reconvert the VF4 pack"));
            (serde_json::from_slice(&table("audio/se.json")?)?, serde_json::from_slice(&table("gameplay/sounds.json")?)?)
        };
        Ok(Self {
            app,
            game,
            vf,
            br3,
            br3_cpu,
            doa2,
            doa_stage,
            vf_stage,
            tekken,
            renderer,
            ui,
            names,
            stage_name: title,
            ai,
            sparring,
            scripts: (p1, p2),
            input_frame: 0,
            audio,
            paused: false,
            sound_state: Default::default(),
            announcer,
            vf_root: vf4_root,
            se,
            sound_ids,
            hud,
            art,
            hud_info,
            vfx,
            effect_texture,
            eye: Vec3::new(0.0, 1.5, 4.5),
            effect_frames: 0,
            grapple_camera_frames: [0; 2],
            preparation_frames: 0,
            sound_count: 0,
            voice_count: [0; 2],
        })
    }

    fn pause(&mut self, paused: bool) {
        self.paused = paused;
        if let Some(a) = &self.audio {
            a.pause(paused);
        }
    }

    fn step(&mut self, mut pads: (Pad, Buttons)) {
        if self.paused {
            return;
        }
        let frame = self.input_frame;
        if self.game.phase == CrossPhase::Fight && !self.game.changing_form() {
            self.input_frame += 1;
        }
        if let Some(t4) = &mut self.game.t4 {
            t4.fight.cpu_control = self.ai[0] && self.scripts.0.get(frame).is_none() && self.game.phase == CrossPhase::Fight;
        }
        let doa = self.game.doa2_seat();
        let scripted = [self.scripts.0.get(frame).is_some(), self.scripts.1.get(frame).is_some()];
        if let (Some(i), Some(d)) = (doa, &mut self.game.doa2) {
            // Temporarily give a scripted fighter the pad. The native CPU resumes at the end.
            d.f.sides[0].b0 = u8::from(!self.ai[i] || scripted[i] || self.game.phase != CrossPhase::Fight);
        }
        let automated = self.sparring.step_enabled(&self.game, [self.ai[0] && doa != Some(0) && !scripted[0], self.ai[1] && doa != Some(1) && self.br3_cpu.is_none() && !scripted[1]]);
        if self.ai[0] {
            pads.0 = automated.0;
        }
        if let (Some(cpu), Some(fighter)) = (&mut self.br3_cpu, &self.game.br3) {
            pads.1 = cpu.step(&self.game, fighter, self.scripts.1.get(frame).is_some());
        } else if self.ai[1] {
            pads.1 = automated.1;
        }
        if let Some(p) = self.scripts.0.get(frame).or_else(|| if self.ai[0] { None } else { self.scripts.0.last() }) {
            pads.0 = *p;
        }
        if let Some(p) = self.scripts.1.get(frame).or_else(|| if self.ai[1] { None } else { self.scripts.1.last() }) {
            pads.1 = *p;
        }
        let before = (self.game.virtua.f[0].mot.name.clone(), self.game.virtua.f[0].mot.f);
        let phase = self.game.phase;
        self.preparation_frames += u64::from(phase == CrossPhase::Ready);
        let vf_was = (self.game.views[1].air, self.game.views[1].down);
        let changing = self.game.changing_form();
        let gauge = self.game.br3.as_ref().map(|b| b.energy());
        self.game.step(pads);
        if let (Some(body), Some(x)) = (&mut self.doa2, &self.game.doa2) {
            if !changing {
                body.step(x);
            }
        } else if let Some(vf) = &mut self.vf {
            vf.step(&self.game.setup, &self.game.virtua, self.game.pose_override[1].as_deref());
        }
        // (no TTT landing dust for a DOA2 fighter: its sprites show as grey panels around her on the floor)
        let vf_landed = self.game.br3.is_none() && self.game.doa2.is_none() && ((vf_was.0 && !self.game.views[1].air) || (!vf_was.1 && self.game.views[1].down));
        self.hud.crossover_step(&self.game);
        self.effects(vf_landed);
        if !changing {
            self.sounds(phase, before, gauge);
        }
        if let Some(stage) = &mut self.vf_stage {
            stage.step(&self.game.setup, &self.game.virtua);
        } else if let Some(stage) = &mut self.doa_stage {
            stage.step(&self.game);
        } else {
            self.app.step_arena(false);
        }
    }

    fn sounds(&mut self, phase: CrossPhase, before: (String, f32), gauge: Option<i32>) {
        let Some(audio) = &mut self.audio else {
            return;
        };
        if let Some(c) = &mut audio.capture {
            c.step = self.game.frame.saturating_sub(1);
        }
        let g = &self.game;
        if g.phase == CrossPhase::Replay {
            return;
        }
        if matches!(g.phase, CrossPhase::Intro | CrossPhase::Result) {
            if let (Some(b), Some(sounds)) = (g.br3.as_ref().filter(|b| b.presenting()), self.br3.as_ref().and_then(|body| body.sounds.as_ref())) {
                if let Some(line) = b.voice().and_then(|entry| sounds.voices.get(&entry)).filter(|line| !line.is_empty()) {
                    audio.pcm(line);
                    self.voice_count[1] += 1;
                    self.sound_count += 1;
                }
                if b.change_frame() == Some(0) {
                    audio.pcm(&sounds.release);
                    self.sound_count += 1;
                }
            }
        }
        if phase == CrossPhase::Fight && g.phase == CrossPhase::Fight {
            if let (Some(previous), Some(b), Some(sounds)) = (gauge, &g.br3, self.br3.as_ref().and_then(|body| body.sounds.as_ref())) {
                use kumite_game::crossover::br3::{FULL, READY};
                if b.change_frame() == Some(0) {
                    audio.pcm(if b.beast() { &sounds.change } else { &sounds.revert });
                    self.sound_count += 1;
                }
                if [READY, FULL].iter().any(|&mark| previous < mark && b.energy() >= mark) {
                    audio.pcm(&sounds.ready);
                    self.sound_count += 1;
                }
            }
        }
        let events = Self::hit_events(g);
        if g.phase != CrossPhase::Over {
            if let Some(t4) = &g.t4 {
                for sound in &t4.sounds {
                    audio.sound(sound);
                    self.voice_count[0] += u64::from(sound.voice == Some(41));
                    self.sound_count += 1;
                }
            } else if let Some(data) = self.app.sound.as_ref().filter(|_| g.doa2_seat() == Some(0)) {
                for h in &events {
                    // DOA2 foot, thigh and shin bones, or BR3's two foot slots.
                    let kick = if h.attacker == 0 { matches!(h.limb, 3 | 6 | 7 | 9 | 12 | 13) } else { matches!(h.limb, 17 | 20) };
                    if let Some(sound) = data.crossover_impact(h, kick, self.sound_state.arena) {
                        audio.sound(&sound);
                        self.sound_count += 1;
                    }
                }
            } else if let Some(data) = &self.app.sound {
                for sound in data.crossover(&g.tekken, &events, &mut self.sound_state) {
                    audio.sound(&sound);
                    self.sound_count += 1;
                }
            }
        }
        let mut wanted = vec![];
        if phase != CrossPhase::Result && g.phase == CrossPhase::Result && g.winner.is_none() {
            if let Some(sound) = self.announcer.announce(kumite_game::bout::Announcement::Draw, [true; 2]) {
                audio.sound(&sound);
                self.sound_count += 1;
            }
        }

        if phase == CrossPhase::Ready && g.phase == CrossPhase::Fight {
            if let Some(sound) = self.announcer.announce(kumite_game::bout::Announcement::Fight, [true; 2]) {
                audio.sound(&sound);
                self.sound_count += 1;
            }
        }
        if phase == CrossPhase::Fight && g.phase == CrossPhase::Ko && g.ring_out.is_some() {
            wanted.push(("SE_SYSTEM", 1, 17));
        }
        if phase == CrossPhase::Fight && g.phase == CrossPhase::Ko && g.ring_out.is_none() {
            if let Some(sound) = self.announcer.announce(g.announcement(), [true; 2]) {
                audio.sound(&sound);
                self.sound_count += 1;
            }
        }
        let focus = g.intro_focus().or_else(|| g.result_focus());
        if let (Some(i), Some(x), Some(s)) = (g.doa2_seat().filter(|&i| focus.is_none_or(|f| f == i)), &g.doa2, self.doa2.as_ref().and_then(|b| b.sounds.as_ref())) {
            // the sounds the DOA2 side's move scripts asked for this frame (0x29CA40, at most 4)
            let d = &x.f.sides[0];
            for sound in d.sc.sounds.iter().take(d.sc.sn as usize).flat_map(|&id| s.of(id, [d.chr; 2])) {
                audio.sound(&sound);
                self.voice_count[i] += 1;
                self.sound_count += 1;
            }
        }
        let m = &g.virtua.f[0].mot;
        let from = if m.name == before.0 { before.1 } else { -1.0 };
        if let Some(info) = g.setup.info(0, &m.name).filter(|_| g.br3.is_none() && g.doa2.is_none()) {
            for e in info.timeline.iter().filter(|e| e.kind == "sound2" && e.frame as f32 > from && e.frame as f32 <= m.f) {
                if let Some(voice) = vf4front::character_voice(&self.vf_root, &self.sound_ids, &self.se, g.setup.fighters[0].char_id, 1, e.id) {
                    audio.sound(&voice);
                    self.voice_count[1] += 1;
                    self.sound_count += 1;
                }
            }
            for e in info.timeline.iter().filter(|e| e.kind == "sound" && e.id >= 0 && e.frame as f32 > from && e.frame as f32 <= m.f) {
                let id = e.id as usize;
                let entry = if id < 3201 { &self.sound_ids["ids"][id] } else { &self.sound_ids["added"][id - 3201] };
                if let (Some(set), Some(seq)) = (entry[0].as_i64(), entry[1].as_i64()) {
                    if (0..0x7ffd).contains(&set) {
                        wanted.push(("SE_FD", set, seq));
                    }
                }
            }
        }
        for (bank, set, seq) in wanted {
            if let Some(path) = self.se["banks"][bank]["sequences"][format!("{set}_{seq}")].as_str() {
                audio.sfx(&self.vf_root.join(path), 1.0, 1.0);
                self.sound_count += 1;
            }
        }
    }

    fn hit_events(g: &Match) -> Vec<kumite_sim::HitEvent> {
        g.displayed_hits()
            .iter()
            .map(|h| {
                let delta = h.attack.volumes.iter().map(|s| s.to - s.from).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or(Vec3::ZERO);
                let strike = if delta.length_squared() > 0.000001 { delta } else { g.views[h.attacker].forward * 0.1 };
                kumite_sim::HitEvent {
                    attacker: h.attacker,
                    victim: 1 - h.attacker,
                    anim: h.attack.name.clone(),
                    zone: 0,
                    damage: if h.counter { h.attack.native_damage * 120 / 100 } else { h.attack.native_damage },
                    base_damage: h.attack.native_damage,
                    mask: 0,
                    blocked: h.blocked,
                    counter: h.counter,
                    clean: false,
                    strike: strike * 1000.0,
                    limb: h.attack.limb,
                    ki: false,
                    point: h.point * 1000.0,
                    health: g.views[1 - h.attacker].health,
                    throw: false,
                }
            })
            .collect()
    }

    fn effects(&mut self, vf_landed: bool) {
        let g = &self.game;
        if (g.phase == CrossPhase::Ready && g.phase_frame <= 1) || (matches!(g.phase, CrossPhase::Intro | CrossPhase::Replay | CrossPhase::Result) && g.phase_frame == 0) {
            self.vfx.clear();
        }
        // The KO replay displays two ticks per recorded sample. Keep the
        // burst on the in-between frame without spawning or advancing it twice.
        if g.phase == CrossPhase::Replay && g.phase_frame > 1 && g.phase_frame % 2 == 1 {
            return;
        }
        let events = Self::hit_events(g);
        let (pose, place) = g.tekken.pose(0);
        let character = &g.tekken.bodies[0].character;
        let actors = if g.doa2_seat() != Some(0) && g.t4.is_none() && !g.changing_form() && (g.phase == CrossPhase::Fight || g.phase == CrossPhase::Ko) {
            vec![(&g.tekken.fight.fighters[0], 0, 1)]
        } else {
            vec![]
        };
        self.vfx.step_actors(
            &events,
            &[g.tekken.bodies[0].model_record, usize::MAX],
            &actors,
            self.eye,
            &|i, n| if i == 0 { pose.get(n).map(|p| place.transform_point3(p.w_axis.truncate())) } else { None },
            &|i, name| if i == 0 { character.nodes.iter().position(|n| n.name == name) } else { None },
            false,
        );
        if vf_landed {
            self.vfx.burst_at(3, g.views[1].position, None, false, 0.0);
        }
        if !self.vfx.sprites().is_empty() || g.br3.as_ref().and_then(|b| b.change_frame()).is_some() {
            self.effect_frames += 1;
        }
    }

    fn draw(&mut self) -> Result<()> {
        if let Some(seat) = self.game.grappling().filter(|_| self.game.action_camera.is_some() && self.game.phase == CrossPhase::Fight) {
            self.grapple_camera_frames[seat] += 1;
        }
        let r = &mut self.renderer;
        let game = &self.game;
        let mut scene = self.app.scene.as_mut();
        let pair = game.views.each_ref().map(|v| v.position);
        let mid = (pair[0] + pair[1]) * 0.5;
        let distance = pair[0].distance(pair[1]);
        let target = mid + Vec3::Y * 0.9;
        let mut cam = Camera::new(target + Vec3::Y * 0.65 + game.screen_right.cross(Vec3::Y) * (4.2 + (distance - 1.6).max(0.0) * 0.85).min(12.0), target, 40f32.to_radians());
        if let Some(scene) = scene.as_deref_mut() {
            stage_view(&mut cam, scene, pair, false);
            // The mixed controller can circle into views outside T4's native camera
            // paths. Keep foreground architecture out of both fighters' sightlines;
            // the renderer retains the floor and scenery behind the fighters.
            cam.cutaway = Some((pair, 0.35));
            cam.cutaway_all = true;
            scene_lighting(&mut cam, scene);
        } else if let Some(stage) = &self.vf_stage {
            stage.camera(&mut cam, pair, game.setup.stage.floor_y);
        }
        if let Some(shot) = &game.action_camera {
            let shot = shot.blend_from(cam.eye, cam.target, cam.fov_y);
            cam.eye = shot.eye;
            cam.target = shot.target;
            cam.roll = shot.roll;
            cam.fov_y = shot.fov;
        }
        let intro = game.intro_focus();
        let celebrating = intro.or_else(|| game.result_focus());
        if let Some(view) = &game.result_camera {
            let (eye, forward, fov) = kumite_game::view_camera(view);
            cam.eye = eye;
            cam.target = eye + forward;
            cam.fov_y = fov;
        } else if let Some(winner) = celebrating {
            if let Some(x) = game.doa2.as_ref().filter(|_| game.doa2_seat() == Some(winner)) {
                if intro.is_some() {
                    let at = pair[winner] + Vec3::Y * 0.9;
                    let front = self.doa2.as_ref().and_then(|b| b.facing(x)).unwrap_or(game.views[winner].forward);
                    cam.eye = at + front * 3.3 + Vec3::Y * 0.2 + front.cross(Vec3::Y) * 0.5;
                    cam.target = at;
                } else {
                    (cam.eye, cam.target, cam.fov_y) = x.camera();
                }
            } else if let Some(t4) = game.t4.as_ref().filter(|_| winner == 0) {
                let (eye, target, fov) = t4.crossover_shot_view().map_or_else(|| t4.crossover_camera(), |(e, t, f)| (e, t, Some(f)));
                cam.eye = eye;
                cam.target = target;
                if let Some(f) = fov {
                    cam.fov_y = f;
                }
            } else if winner == 0 && intro.is_some() && game.doa2_cage.is_some() {
                // The Tag team shot looks back at the fighter. In the cage
                // orbit on the facing side and leave room for the landing.
                let u = (game.phase_frame as f32 / 90.).clamp(0., 1.);
                let t = u * u * (3. - 2. * u);
                let (x, z) = (1.18 - t).sin_cos();
                let base = game.solo_origin();
                cam.target = base + Vec3::Y * (0.96 + 0.56 * (1. - u * 3.).max(0.));
                cam.eye = cam.target + Vec3::new(x, 0., z) * (5.5 - 2.15 * t) + Vec3::Y * 0.18;
            } else if winner == 0 {
                let (eye, forward, fov) = kumite_game::view_camera(&game.tekken.camera.view);
                cam.eye = eye;
                cam.target = eye + forward;
                cam.fov_y = fov;
            } else if let (Some(f), Some(body)) = (&game.br3, &self.br3) {
                body.shots.frame(&mut cam, f, pair[1], game.views[1].forward, r.aspect());
            } else {
                let f = &game.virtua.f[0];
                if let Some((eye, target, roll, fov)) = game.setup.info(0, &f.mot.name).and_then(|m| {
                    let cameras = &game.setup.cameras;
                    let args = (game.setup.fighters[0].char_id, m.id, (f.mot.f - 1.0).max(0.0), game.setup.model_transform(0, f), f.mot.mirror);
                    if intro.is_some() {
                        cameras.intro(args.0, args.1, args.2, args.3, args.4)
                    } else {
                        cameras.winner(args.0, args.1, args.2, args.3, args.4)
                    }
                }) {
                    cam.eye = eye;
                    cam.target = target;
                    cam.roll = roll;
                    cam.fov_y = fov.to_radians();
                }
            }
        }
        if let Some(winner) = celebrating {
            // The source director assumes its own floor. Raised foreign arenas
            // must not put a Tekken winner shot below the platform.
            let floor = game.doa2_ground.as_ref().map_or(game.spawn[winner].y, |g| g.height(pair[winner].x, pair[winner].z));
            if cam.eye.y < floor + 0.25 {
                cam.eye.y = floor + 0.6;
                cam.target = pair[winner] + Vec3::Y;
            }
        }
        let pitch = self.vfx.shake_pitch() as f32 * std::f32::consts::TAU / 4096.0;
        cam.target = cam.eye + glam::Quat::from_axis_angle(game.screen_right, pitch) * (cam.target - cam.eye);
        cam.hit_light = self.vfx.hit_light().map(|(c, k, p)| (c.map(|v| v * k), p));
        let tekken = self.tekken.as_ref().map(|model| {
            let (mut pose, mut place) = game.t4.as_ref().map_or_else(|| game.tekken.pose(0), |t| t.crossover_pose(0));
            if let Some(world) = &game.pose_override[0] {
                pose.clone_from(world);
                place = glam::Mat4::IDENTITY;
            } else if let Some(scene) = scene.as_ref().filter(|s| game.t4.is_none() && !s.ground.is_empty()) {
                place = kumite_game::feet::plant(&game.tekken.bodies[0], &mut pose, place, scene.ground.as_chunks::<3>().0, game.tekken.shown_floor(0));
            }
            let character = game.t4.as_ref().map_or(&game.tekken.bodies[0].character, |t| &*t.characters[0]);
            let skin = character.skin_matrices(&pose, place);
            r.update_bones(model, &skin);
            (model, character, pose, place, skin)
        });
        if let Some(arena) = &self.doa_stage {
            if celebrating.is_none() {
                // A Tag hit reaction also uses an override, but only a
                // paired action should change how the camera frames a lift.
                let partner = if game.br3.is_some() { game.pose_override[1].as_deref() } else { game.pose_override.iter().find_map(Option::as_deref) };
                let height = self.br3.as_ref().map_or(0., |b| b.height);
                cage::frame_duel(&mut cam, r.aspect(), pair, height, partner);
                if game.doa2_seat() == Some(0) {
                    // Kasumi can vault over her partner while her root stays at deck level.
                    // Cover both bodies, including their recorded poses in a KO replay.
                    let points = game.views.iter().flat_map(|v| v.hurt.iter().map(|s| s.to));
                    cage::frame_fighter(&mut cam, points, false);
                }
            }
            if let Some((_, character, pose, place, skin)) = tekken.as_ref().filter(|_| game.br3.is_some() && intro.is_none() && celebrating != Some(1) && game.pose_override[1].is_none()) {
                if celebrating == Some(0) {
                    // Costumes can extend well above the head joint, particularly
                    // Paul's hair. Frame the same mesh we submit to the renderer.
                    let points =
                        character.vertices.iter().map(|v| v.joints.iter().zip(v.weights).filter(|(_, w)| *w > 0.).map(|(&j, w)| skin[usize::from(j)].transform_point3(v.pos.into()) * w).sum());
                    cage::frame_fighter(&mut cam, points, true);
                } else {
                    let points = pose.iter().map(|m| place.transform_point3(m.w_axis.truncate()));
                    cage::frame_fighter(&mut cam, points, false);
                }
            }
            arena.camera(&mut cam, pair, celebrating.map_or(mid, |i| pair[i]) + Vec3::Y);
        }
        self.eye = cam.eye;
        if let Some(scene) = scene.as_deref_mut() {
            scene.eye = cam.eye;
            scene.view_proj = cam.projection(r.aspect()) * cam.view();
            scene.fighters = pair.map(|p| p + Vec3::Y).to_vec();
            scene.update_ghosts(&pair);
            scene.place_people(r, Vec3::ZERO, None, None);
            scene.animate(r);
        }
        let mut models = vec![];
        if celebrating != Some(1) {
            if let Some((model, ..)) = tekken {
                models.push(model);
            } else if let (Some(body), Some(x)) = (&self.doa2, &game.doa2) {
                models.extend(body.draw(r, x, game.pose_override[0].as_deref(), cam.light.as_ref()));
            }
        }
        let paired = game.pose_override[1].as_deref();
        let opponent = if let (Some(body), Some(f)) = (&self.br3, &game.br3) {
            body.draw(r, f, paired)
        } else if let (Some(body), Some(x)) = (&self.doa2, &game.doa2) {
            body.draw(r, x, paired, cam.light.as_ref())
        } else {
            self.vf.as_ref().context("missing opponent body")?.draw(r, &game.setup, &game.virtua, paired)?
        };
        if celebrating != Some(0) || game.result_paired() {
            models.extend(opponent);
        }
        if let Some(scene) = &scene {
            models.extend(scene.people.iter().filter(|p| p.walker.now().is_some() && !p.hidden.get()).filter_map(|p| p.body().map(|b| &b.2)));
        }
        let size = r.size();
        let hud = &self.hud;
        let art = &self.art;
        let info = &self.hud_info;
        let paused = self.paused;
        let mut ui = self.ui.run(None, size, |ctx| hud.crossover_draw(ctx, art, game, info, paused));
        let (mut alpha, mut add, mut soft, mut sheets) = (vec![], vec![], vec![], vec![]);
        let sprites = self.vfx.sprites();
        let atlas = sprites.iter().filter(|s| s.sheet == 0).copied().collect::<Vec<_>>();
        effect_quads(&atlas, self.vfx.atlas(), &cam, &mut alpha, &mut add, &mut soft);
        if let Some(data) = &self.vfx.data {
            for (i, (file, cols, rows)) in data.sheets.iter().enumerate() {
                let group = sprites.iter().filter(|s| s.sheet == i + 1).copied().collect::<Vec<_>>();
                if group.is_empty() {
                    continue;
                }
                let texture = self.app.effect_sheets.entry(file.clone()).or_insert_with(|| effect_atlas(r, &self.app.assets.root.join("pictures/effects").join(file), true));
                if let Some(texture) = texture {
                    let (mut a, mut b, mut half) = (vec![], vec![], vec![]);
                    effect_quads(&group, (*cols, *rows), &cam, &mut half, &mut b, &mut a);
                    a.extend(half);
                    sheets.push((texture.clone(), a, b, vec![]));
                }
            }
        }
        if paired.is_none() && (matches!(game.phase, CrossPhase::Fight | CrossPhase::Ko | CrossPhase::Replay) || game.result_focus() == Some(1)) {
            if let (Some(body), Some(f)) = (&self.br3, &game.br3) {
                body.change.draw(f, game.views[1].position, &mut cam, &mut sheets);
            }
        }
        let particles =
            kumite_render::Particles { texture: &self.effect_texture, alpha: &alpha, additive: &add, flat_alpha: &[], flat_add: &[], soft_alpha: &soft, soft_add: &[], sheets: &sheets, under: &[] };
        let (sky, statics) = if let Some(stage) = &mut self.doa_stage {
            (vec![], stage.meshes(r, &cam, self.names.each_ref().map(String::as_str), game.replay_age()))
        } else if let Some(stage) = &mut self.vf_stage {
            (vec![], stage.meshes(r, &game.setup, &game.virtua))
        } else {
            let scene = scene.as_ref().context("crossover stage missing")?;
            (scene.sky.iter().collect::<Vec<_>>(), scene.statics.iter().collect::<Vec<_>>())
        };
        r.render_with(&cam, &sky, &statics, &models, Some(&particles), &[], Some(&mut ui))?;
        Ok(())
    }

    fn report(&self, args: &[String]) -> Result<()> {
        let g = &self.game;
        let mut decisions = self.sparring.decisions();
        if let Some(cpu) = &self.br3_cpu {
            decisions[1] = cpu.decisions;
        }
        let mut report = serde_json::json!({"rules":"crossover-v1","t4_body_scale":g.t4.as_ref().map(|t|t.crossover_scale()),"cpu_decisions":decisions,"fighters":self.names,"stage":self.stage_name,"frame":g.frame,"phase":format!("{:?}",g.phase),"health":g.views.each_ref().map(|v|v.health),"wins":g.wins,"hits":g.hit_count,"attacks_observed":g.attacks_seen,"air_frames":g.air_frames,"down_frames":g.down_frames,"blocks":g.blocked_count,"walls":g.wall_contacts,"sounds":self.sound_count,"voice_events":self.voice_count,"ring_outs":g.ring_outs,"throws":g.throws,"effect_frames":self.effect_frames,"grapple_camera_frames":self.grapple_camera_frames,"preparation_frames":self.preparation_frames,"hud":"tekken3","camera_eye":self.eye.to_array(),"positions":g.views.each_ref().map(|v|v.position.to_array()),"motions":[g.t4.as_ref().map_or_else(||g.tekken.fight.fighters[0].animation(&g.tekken.fight.data).0.to_string(),|t|format!("t4_{:04x}",t.lists[0].motion_of(t.fight.p[0].mv))),if let Some(b)=&g.br3 {format!("br3_{}{:03}",if b.beast(){"beast_"}else{""},b.motion())} else {g.doa2.as_ref().map_or_else(||g.virtua.f[0].mot.name.clone(),|d|format!("doa2_{:03x}",d.f.sides[0].action))}]});
        if let (Some(i), Some(d)) = (g.doa2_seat(), &g.doa2) {
            report["motions"][i] = format!("doa2_{:03x}", d.f.sides[0].action).into();
            report["doa2"] = serde_json::json!({"seat":i+1,"native_cpu":self.ai[i]});
        }
        if let Some(stage) = &self.doa_stage {
            report["doa2_stage"] = stage.report();
        }
        if let Some(b) = &g.br3 {
            report["br3"] = serde_json::json!({
                "native_cpu": self.br3_cpu.is_some(), "motion_frame": b.motion_frame(), "energy": b.energy(), "ready": b.can_transform(),
                "beast": b.beast(), "hyper": b.hyper(), "spent": b.spent()
            });
        }
        log::info!("crossover result: {report}");
        if let Some(p) = arg(args, "--report") {
            std::fs::write(p, serde_json::to_vec_pretty(&report)?)?;
        }
        Ok(())
    }
}

fn vf_script(s: &str) -> Result<Vec<Buttons>> {
    let mut out = vec![];
    for token in s.split(',').filter(|s| !s.is_empty()) {
        let (keys, n) = token.split_once('*').unwrap_or((token, "1"));
        let n = n.parse::<usize>()?;
        ensure!(n <= 36000 && out.len() + n <= 216000, "fighter script too long");
        let mut p = Buttons::default();
        for key in keys.split('+') {
            match key {
                "n" => {}
                "l" => p.left = true,
                "r" => p.right = true,
                "u" => p.up = true,
                "d" => p.down = true,
                "g" => p.g = true,
                "p" => p.p = true,
                "k" => p.k = true,
                _ => bail!("unknown fighter script input {key}"),
            }
        }
        out.extend(std::iter::repeat_n(p, n));
    }
    Ok(out)
}

pub fn run(root: PathBuf, args: Vec<String>) -> Result<()> {
    let size = arg(&args, "--size").or_else(|| arg(&args, "--resolution")).unwrap_or_else(|| "960x720".into());
    let (w, h) = size.split_once('x').context("--size WIDTHxHEIGHT")?;
    let (w, h) = (w.parse::<u32>()?, h.parse::<u32>()?);
    ensure!((160..=7680).contains(&w) && (120..=4320).contains(&h), "invalid render size");
    if let Some(path) = arg(&args, "--video") {
        let mut run = Runtime::load(&root, &args, Renderer::headless(w, h)?)?;
        let mut writer = video::Writer::new(Path::new(&path), w, h)?;
        // `--frames` at most: the recording ends with the match (no still tail after its result)
        let (most, mut frames) = (number(&args, "--frames", 1800)?, 0);
        while frames < most && run.game.phase != CrossPhase::Over {
            run.step((Pad::default(), Buttons::default()));
            run.draw()?;
            writer.frame(run.renderer.capture()?.rgba)?;
            frames += 1;
        }
        let samples = run.audio.as_ref().and_then(|a| a.capture.as_ref().map(|c| video::mix(&c.events, u64::from(frames), a.music_volume))).unwrap_or_default();
        writer.finish(&samples)?;
        if let Some(shot) = arg(&args, "--shot") {
            write_png(Path::new(&shot), &run.renderer.capture()?)?;
        }
        run.report(&args)?;
        return Ok(());
    }
    if let Some(shot) = arg(&args, "--shot") {
        let mut run = Runtime::load(&root, &args, Renderer::headless(w, h)?)?;
        for _ in 0..number(&args, "--frames", 300)? {
            run.step((Pad::default(), Buttons::default()));
        }
        run.draw()?;
        write_png(Path::new(&shot), &run.renderer.capture()?)?;
        run.report(&args)?;
        return Ok(());
    }
    let mut play = Play { root, args, size: (w, h), run: None, window: None, keys: HashSet::new(), last: Instant::now(), lag: 0.0, error: None };
    EventLoop::new()?.run_app(&mut play)?;
    if let Some(e) = play.error {
        return Err(e);
    }
    Ok(())
}

struct Play {
    root: PathBuf,
    args: Vec<String>,
    size: (u32, u32),
    run: Option<Runtime>,
    window: Option<Arc<Window>>,
    keys: HashSet<KeyCode>,
    last: Instant,
    lag: f64,
    error: Option<anyhow::Error>,
}
impl Play {
    fn fail(&mut self, el: &ActiveEventLoop, e: anyhow::Error) {
        log::error!("crossover: {e:#}");
        self.error = Some(e);
        el.exit();
    }
}
impl ApplicationHandler for Play {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let start = (|| -> Result<_> {
            let w = Arc::new(el.create_window(Window::default_attributes().with_title("OpenKumite · Crossover").with_inner_size(winit::dpi::PhysicalSize::new(self.size.0, self.size.1)))?);
            let r = Renderer::new(w.clone(), self.size.0, self.size.1)?;
            let run = Runtime::load(&self.root, &self.args, r)?;
            w.set_title(&format!("OpenKumite · {} vs {} · {}", run.names[0], run.names[1], run.stage_name));
            Ok((w, run))
        })();
        match start {
            Ok((w, r)) => {
                self.window = Some(w);
                self.run = Some(r);
                self.last = Instant::now();
            }
            Err(e) => self.fail(el, e),
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                if let Some(r) = &mut self.run {
                    r.pause(true);
                }
            }
            WindowEvent::Resized(s) => {
                if let Some(r) = &mut self.run {
                    r.renderer.resize(s.width.max(1), s.height.max(1));
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(k) = event.physical_key {
                    if event.state == ElementState::Pressed {
                        self.keys.insert(k);
                        if !event.repeat {
                            match k {
                                KeyCode::Escape => el.exit(),
                                KeyCode::Space => {
                                    if let Some(r) = &mut self.run {
                                        r.pause(!r.paused);
                                    }
                                }
                                KeyCode::Enter => {
                                    if let Some(r) = &mut self.run {
                                        r.pause(false);
                                        r.game.rematch();
                                        if let Some(stage) = &mut r.doa_stage {
                                            stage.restart();
                                        }
                                        r.game.start_intros();
                                        r.input_frame = 0;
                                    }
                                }
                                _ => {}
                            }
                        }
                    } else {
                        self.keys.remove(&k);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let elapsed = self.last.elapsed().as_secs_f64().min(0.25);
                self.last = Instant::now();
                self.lag += elapsed;
                let on = |k| self.keys.contains(&k);
                let Some(run) = &mut self.run else {
                    return;
                };
                let beast = run.game.br3.is_some() && on(KeyCode::KeyH);
                let pads = (
                    Pad {
                        up: on(KeyCode::KeyW),
                        down: on(KeyCode::KeyS),
                        left: on(KeyCode::KeyA),
                        right: on(KeyCode::KeyD),
                        buttons: u8::from(on(KeyCode::KeyU)) | u8::from(on(KeyCode::KeyI)) << 1 | u8::from(on(KeyCode::KeyO)) << 2 | u8::from(on(KeyCode::KeyP)) << 3,
                        ..Default::default()
                    },
                    Buttons {
                        up: on(KeyCode::ArrowUp),
                        down: on(KeyCode::ArrowDown),
                        left: on(KeyCode::ArrowLeft),
                        right: on(KeyCode::ArrowRight),
                        g: on(KeyCode::KeyJ),
                        p: beast || on(KeyCode::KeyK),
                        k: beast || on(KeyCode::KeyL),
                    },
                );
                while self.lag >= 1.0 / 60.0 {
                    run.step(pads);
                    self.lag -= 1.0 / 60.0;
                }
                if let Err(e) = run.draw() {
                    self.fail(el, e);
                    return;
                }
                let quit = number(&self.args, "--quit-after", 0).unwrap_or(0);
                if quit > 0 && run.game.frame >= u64::from(quit) {
                    if let Err(e) = run.report(&self.args) {
                        self.fail(el, e);
                    }
                    el.exit();
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        el.set_control_flow(ControlFlow::Poll);
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    /// #594: a Tekken 4 fighter by his whole name, first or last word; the whole name first; none for another game's.
    #[test]
    fn t4_fighters_by_name() {
        let fighters: Vec<(usize, String)> =
            ["Paul Phoenix", "Marshall Law", "Heihachi Mishima", "Kazuya Mishima", "Craig Marduk", "Combot"].iter().enumerate().map(|(i, n)| (i, n.to_string())).collect();
        let id = |name| super::t4_named(&fighters, name).map(|f| f.0);
        assert_eq!([id("law"), id("Marshall"), id("marshall law"), id("marduk"), id("craig"), id("combot"), id("mishima")], [Some(1), Some(1), Some(1), Some(4), Some(4), Some(5), Some(2)]);
        assert_eq!([id("akira"), id(""), id("ph")], [None, None, None]);
    }
}
