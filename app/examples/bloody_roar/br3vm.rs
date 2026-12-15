#![allow(clippy::needless_range_loop, clippy::too_many_arguments, clippy::type_complexity, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! `br3vm` (engine addition): the PS2 game's ported program run headless from its install, for following the port's
//! progress: a script started as the game starts it, N frames of the task ring, then what was met that is not
//! ported yet (script instructions by count, task updates) and the live tasks.
//!
//! `br3vm DATA [SCRIPT] [FRAMES]` (DATA: the install, `okconv-br3 runtime` output; SCRIPT default
//! `isshiki/title/title`, FRAMES default 300). `OKB_BR3PAD` / `OKB_BR3PAD2`: pad scripts for pads 1 and 2 (`menu::pad_script`); `OKB_BR3PEEK`: memory to
//! show after the run (`addr,addr:16`, hexadecimal). `OKB_BR3MEMCARD`: the memory card's directory (default the install's `memcard/`). `OKB_BR3SOUND`: the sound driver's commands printed by frame and
//! played by the engine's driver without an output (with `OKB_SOUNDLOG=FILE`, the voices it keys on; with
//! `OKB_BR3WAV=FILE`, the mixed sound written there, 16-bit stereo at 48 kHz; `OKB_BR3DRY`: the SPU2's reverb kept
//! off, to compare). `OKB_BR3SCREENS`: the frames the front end's screen changes.

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn main() {}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn main() {
    desktop::main();
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod desktop {
    use openkumite::games::bloody_roar::fight::br3::{GameFiles, Machine};
    use std::path::PathBuf;

    struct Install(PathBuf);

    impl GameFiles for Install {
        fn read(&self, name: &str) -> Option<Vec<u8>> {
            // the game's names are lower case; the archive's files are upper case
            std::fs::read(self.0.join("game/image00").join(name.to_ascii_uppercase())).ok()
        }
        fn movie(&self, name: &str) -> Option<Vec<u8>> {
            std::fs::read(self.0.join("movies").join(format!("{}.PSS", name.to_ascii_uppercase()))).ok()
        }

        // the memory card: the install's `memcard/` (or OKB_BR3MEMCARD), as the app's
        fn card(&self) -> Option<Box<dyn openkumite::games::bloody_roar::fight::br3::memcard::CardStore>> {
            Some(Box::new(openkumite::games::bloody_roar::Br3CardDir::for_install(&self.0)))
        }
    }

    pub(super) fn main() {
        openkumite::games::bloody_roar::platform::support::init(&std::env::var("OKB_BR3LOG").unwrap_or_else(|_| "info".into()));
        let args: Vec<String> = std::env::args().collect();
        let Some(dir) = args.get(1).map(PathBuf::from) else {
            eprintln!("br3vm DATA [SCRIPT] [FRAMES]");
            std::process::exit(2);
        };
        let script = args.get(2).cloned().unwrap_or_else(|| "isshiki/title/title".into());
        let frames: u32 = args.get(3).and_then(|f| f.parse().ok()).unwrap_or(300);
        let program = openkumite::games::bloody_roar::assets::br3::read_program(&dir).unwrap_or_else(|e| {
            eprintln!("{}: {e}", dir.display());
            std::process::exit(1)
        });
        let mut m = Machine::new(&program, Box::new(Install(dir))).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1)
        });
        if let Some(w) = std::env::var("OKB_BR3WATCH").ok().and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok()) {
            openkumite::games::bloody_roar::fight::br3::ram::WATCH.store(w, std::sync::atomic::Ordering::Relaxed);
        }
        if let Ok(v) = std::env::var("OKB_BR3NANWATCH") {
            let r: Vec<u32> = v.split(',').filter_map(|x| u32::from_str_radix(x.trim_start_matches("0x"), 16).ok()).collect();
            if r.len() == 2 {
                openkumite::games::bloody_roar::fight::br3::ram::NAN_WATCH_LO.store(r[0], std::sync::atomic::Ordering::Relaxed);
                openkumite::games::bloody_roar::fight::br3::ram::NAN_WATCH_HI.store(r[1], std::sync::atomic::Ordering::Relaxed);
            }
        }
        // OKB_BR3LOCKED=1: the original's progression (the secrets only as a save has them; the app's --locked)
        if std::env::var("OKB_BR3LOCKED").is_ok() {
            m.secrets_lock();
        }
        m.trace = std::env::var("OKB_BR3TRACE").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        // OKB_BR3DEMO=FILE: a demo (`fight::br3::demo`) played instead of SCRIPT: its start, its pads and helpers
        let mut demo_run = std::env::var("OKB_BR3DEMO").ok().map(|f| {
            let text = std::fs::read_to_string(&f).unwrap_or_else(|e| panic!("{f}: {e}"));
            let demo = openkumite::games::bloody_roar::fight::br3::demo::Demo::parse(&text).unwrap_or_else(|e| panic!("{f}: {e}"));
            openkumite::games::bloody_roar::fight::br3::demo::DemoRun::start(demo, &mut m)
        });
        let t = if demo_run.is_some() {
            1
        } else {
            match script.as_str() {
                "isshiki/title/title" => m.title_start(),
                // the game's start with its movies (the logos, the opening) before the title
                "boot" => m.boot_start(),
                "isshiki/select/select" => m.select_start(),
                // OKB_BR3FIGHT="p1,p2,stage[,costume1,costume2]": a fight straight away (the game's character numbers, the stage's)
                // OKB_BR3MULTI="team|ffa,c1,c2,c3[,c4]": a 4-fighter fight instead (2 VS 2: fighters 1 + 3 against 2 + 4; FREE
                // FOR ALL with 3 or 4), the stage OKB_BR3FIGHT's third number (default 1), all computers unless
                // OKB_BR3HUMAN="slot,..." (0..3: pad k plays slot k)
                "fight" if std::env::var("OKB_BR3MULTI").is_ok() => {
                    use openkumite::games::bloody_roar::fight::br3::multi::{MultiFight, MultiMode};
                    let spec = std::env::var("OKB_BR3MULTI").unwrap_or_default();
                    let mut parts = spec.split(',');
                    let mode = if parts.next() == Some("team") { MultiMode::Team2v2 } else { MultiMode::FreeForAll };
                    let mut fighters = [None; 4];
                    for (k, c) in parts.filter_map(|x| x.parse::<u32>().ok()).take(4).enumerate() {
                        fighters[k] = Some((c, 0u8));
                    }
                    let stage = std::env::var("OKB_BR3FIGHT").ok().and_then(|v| v.split(',').nth(2).and_then(|x| x.parse().ok())).unwrap_or(1);
                    let mut human = [false; 4];
                    for k in std::env::var("OKB_BR3HUMAN").unwrap_or_default().split(',').filter_map(|x| x.parse::<usize>().ok()) {
                        if k < 4 {
                            human[k] = true;
                        }
                    }
                    m.multi_fight_start(MultiFight { mode, fighters, human, stage })
                }
                "fight" => {
                    let v: Vec<u32> = std::env::var("OKB_BR3FIGHT").unwrap_or_else(|_| "12,1,1".into()).split(',').filter_map(|x| x.parse().ok()).collect();
                    let choice = openkumite::games::bloody_roar::fight::br3::title::FightChoice {
                        fighters: [(v.first().copied().unwrap_or(12), v.get(3).copied().unwrap_or(0) as u8), (v.get(1).copied().unwrap_or(1), v.get(4).copied().unwrap_or(0) as u8)],
                        stage: v.get(2).copied().unwrap_or(1),
                    };
                    let t = m.fight_start(choice);
                    // OKB_BR3EXTRA="c3,c4": computer fighters in the table's slots 2 and 3 as well (the 4-fighter modes)
                    if let Ok(v) = std::env::var("OKB_BR3EXTRA") {
                        for (k, c) in v.split(',').filter_map(|x| x.parse::<u32>().ok()).enumerate() {
                            let r = m.battle_add_fighter(2 + k as u32, c, 0);
                            println!("extra fighter {} (character {c}): task {r:#x}", 2 + k);
                        }
                    }
                    t
                }
                _ => m.run_script(&script, 0x19, 0),
            }
        };
        println!("{script}: task {t:#x}");
        let pad = std::env::var("OKB_BR3PAD").map(|t| openkumite::games::bloody_roar::fight::br3::menu::pad_script(&t)).unwrap_or_default();
        let pad2 = std::env::var("OKB_BR3PAD2").map(|t| openkumite::games::bloody_roar::fight::br3::menu::pad_script(&t)).unwrap_or_default();
        // OKB_BR3PAD3 / OKB_BR3PAD4: pads 3 and 4 (connected only when given; the 4-fighter fights' humans in slots 2 / 3)
        let pad3 = std::env::var("OKB_BR3PAD3").map(|t| openkumite::games::bloody_roar::fight::br3::menu::pad_script(&t)).ok();
        let pad4 = std::env::var("OKB_BR3PAD4").map(|t| openkumite::games::bloody_roar::fight::br3::menu::pad_script(&t)).ok();
        // OKB_BR3TRACEAT=frame,count: the instruction trace from that frame on
        let trace_at: Option<(u32, u32)> = std::env::var("OKB_BR3TRACEAT").ok().and_then(|v| {
            let p: Vec<u32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
            (p.len() == 2).then(|| (p[0], p[1]))
        });
        let sound = std::env::var("OKB_BR3SOUND").is_ok();
        let mut audio = openkumite::games::bloody_roar::audio::Audio::offline(48000.0);
        let mut driver = openkumite::games::bloody_roar::audio::br3::Br3Sound::new(PathBuf::from(&args[1]).join("audio/music"));
        let wav_path = std::env::var("OKB_BR3WAV").ok();
        let mut wav: Vec<f32> = Vec::new();
        // OKB_BR3DRY=1: the SPU2's reverb kept off (to compare)
        let dry = std::env::var("OKB_BR3DRY").is_ok();
        // OKB_BR3POKE="addr=value,addr:16=value,...": memory set before every frame (hexadecimal; a debug switch the game
        // would otherwise reset, e.g. the collision display's flags 1f4b80:16)
        let pokes: Vec<(u32, bool, u32)> = std::env::var("OKB_BR3POKE")
            .map(|v| {
                v.split(',')
                    .filter_map(|p| {
                        let (a, val) = p.split_once('=')?;
                        let (a, half) = a.strip_suffix(":16").map(|a| (a, true)).unwrap_or((a, false));
                        Some((u32::from_str_radix(a.trim_start_matches("0x"), 16).ok()?, half, u32::from_str_radix(val.trim_start_matches("0x"), 16).ok()?))
                    })
                    .collect()
            })
            .unwrap_or_default();
        // OKB_BR3HP=1: the fighters' damage taken (+0x240 of the fighters' objects, 0x1f54f8) printed when it changes
        let hp_log = std::env::var("OKB_BR3HP").is_ok();
        // OKB_BR3POKEFROM=frame: the pokes only from that frame on (once the screen's memory is laid out)
        let poke_from: u32 = std::env::var("OKB_BR3POKEFROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let god: Option<u32> = std::env::var("OKB_BR3GOD").ok().and_then(|v| v.parse().ok());
        // OKB_BR3DAMAGE="k=v": fighter k's damage taken (+0x240) kept at v at least (a quick KO, to test a fight's end)
        let damage: Option<(u32, u32)> = std::env::var("OKB_BR3DAMAGE").ok().and_then(|v| {
            let (k, d) = v.split_once('=')?;
            Some((k.parse().ok()?, d.parse().ok()?))
        });
        let mut hp_last = [u32::MAX; 4];
        let screens_log = std::env::var("OKB_BR3SCREENS").is_ok();
        // OKB_BR3FIGHTERS=N: every N frames each fighter slot's object: its flags (+0), side (+4), pad (+0xc), round
        // lost (+0x14), record (+0x18), target (+0x24; the script's copy, its VM's word 0xf), damage (+0x240 / +0x244),
        // health (+0x254), position (+0x180 x, z)
        let fighters_every: u32 = std::env::var("OKB_BR3FIGHTERS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        for f in 0..frames {
            if fighters_every != 0 && f % fighters_every == 0 {
                for k in 0..4u32 {
                    let o = m.ram.r32(0x001f_54f8 + 4 * k);
                    if o == 0 || o >= 0x0200_0000 {
                        continue;
                    }
                    let h = |x: u32| m.ram.r16(o + x) as i16;
                    let w = |x: u32| m.ram.r32(o + x);
                    let vm = m.ram.r32(m.ram.r32(o + 0x1c) + 0x18);
                    println!(
                        "{f}: slot {k} {o:#x} flags {:#x} side {} pad {} lost {} rec {:#x} target {:#x} (script's {:#x}) damage {} / {} health {} at {:.0} {:.0}",
                        w(0),
                        h(4),
                        h(0xc),
                        h(0x14),
                        w(0x18),
                        w(0x24),
                        m.ram.r32(vm + 0x3c),
                        w(0x240) as i32,
                        w(0x244) as i32,
                        w(0x254) as i32,
                        m.ram.rf32(o + 0x180),
                        m.ram.rf32(o + 0x188)
                    );
                }
            }
            if hp_log {
                for (k, last) in hp_last.iter_mut().enumerate() {
                    let o = m.ram.r32(0x001f_54f8 + 4 * k as u32);
                    let v = if o != 0 && o < 0x0200_0000 { m.ram.r32(o + 0x240) } else { 0 };
                    if v != *last {
                        println!("{f}: fighter {k} damage {v}");
                        *last = v;
                    }
                }
            }
            if let Some((k, d)) = damage {
                let o = m.ram.r32(0x001f_54f8 + 4 * k);
                if o != 0 && o < 0x0200_0000 && m.ram.r32(o + 0x254) != 0 && m.ram.r32(o + 0x240) < d {
                    m.ram.w32(o + 0x240, d);
                }
            }
            // OKB_BR3GOD=k: fighter k's damage taken (+0x240 / +0x244 / +0x248, pending +0x258) kept at 0 (to reach a mode's end in a test)
            if let Some(k) = god {
                let o = m.ram.r32(0x001f_54f8 + 4 * k);
                if o != 0 && o < 0x0200_0000 && m.ram.r32(o + 0x254) != 0 {
                    for f in [0x240, 0x244, 0x248, 0x258] {
                        m.ram.w32(o + f, 0);
                    }
                }
            }
            for &(a, half, v) in pokes.iter().filter(|_| f >= poke_from) {
                if half {
                    m.ram.w16(a, v as u16);
                } else {
                    m.ram.w32(a, v);
                }
            }
            if trace_at.is_some_and(|(at, _)| at == f) {
                m.trace = trace_at.map(|t| t.1).unwrap_or(0);
            }
            let screen = m.screen;
            if let Some(run) = demo_run.as_mut() {
                // the demo's frame: its helpers, the game's frame, its pads
                run.step(&mut m);
            } else {
                m.front_frame();
            }
            // OKB_BR3SCREENS=1: the frames the front end's screen changes
            if screens_log && m.screen != screen {
                println!("{f}: screen {:?}", m.screen);
            }
            if sound {
                for c in &m.sound_cmds {
                    match c {
                        openkumite::games::bloody_roar::fight::br3::sound::SoundCmd::LoadBank { slot, cfg, wfp } => {
                            println!("{f}: LoadBank slot {slot}: {} + {} bytes", cfg.len(), wfp.len())
                        }
                        c => println!("{f}: {c:?}"),
                    }
                }
                driver.apply(&mut audio, m.sound_cmds.drain(..));
                if dry {
                    audio.spu_effect(0, false, [0; 2]);
                    audio.spu_effect(1, false, [0; 2]);
                }
                let out = audio.render_offline(800);
                if wav_path.is_some() {
                    wav.extend_from_slice(&out);
                }
            } else {
                m.sound_cmds.clear();
            }
            if demo_run.is_some() {
                continue;
            }
            m.pads_update([
                Some(openkumite::games::bloody_roar::fight::br3::menu::pad_script_at(&pad, f as u64)),
                Some(openkumite::games::bloody_roar::fight::br3::menu::pad_script_at(&pad2, f as u64)),
                pad3.as_ref().map(|p| openkumite::games::bloody_roar::fight::br3::menu::pad_script_at(p, f as u64)),
                pad4.as_ref().map(|p| openkumite::games::bloody_roar::fight::br3::menu::pad_script_at(p, f as u64)),
            ]);
        }
        if let Some(p) = &wav_path
            && let Err(e) = std::fs::write(p, wav_bytes(&wav))
        {
            eprintln!("OKB_BR3WAV: {p}: {e}");
        }
        // the last frame's draws, in the GS's screen coordinates (the display's offset taken off) as the GS dumps list them
        println!("frame {frames}: {} draws ({} shaded), {} models", m.draws.len(), m.draws.iter().filter(|d| d.shade.is_some()).count(), m.draws3d.len());
        // OKB_BR3PALETTE=1: each drawn model's largest per-part matrix palette (the app's GPU holds MAX_JOINTS a part)
        if std::env::var("OKB_BR3PALETTE").is_ok() {
            for d in &m.draws3d {
                let tris = m.model_triangles(d.model);
                let mut per: std::collections::HashMap<u32, std::collections::HashSet<u16>> = Default::default();
                for t in &tris {
                    per.entry(t.part).or_default().extend(t.mat.iter().copied());
                }
                let worst = per.values().map(|v| v.len()).max().unwrap_or(0);
                println!("palette: model {:#x} {} matrices, largest part palette {worst}", d.model, d.matrices.len());
            }
        }
        if std::env::var("OKB_BR3DBG3D").is_ok() {
            // the model objects' list (0x1f6ce0: [count, head 1, next, prev]; a node [object, next, prev] at object + 4)
            let head = 0x001f_6ce4u32;
            let mut node = m.ram.r32(head + 4);
            let mut guard = 0;
            while node != head && node != 0 && guard < 200 {
                let o = m.ram.r32(node);
                let set = m.ram.r32(o + 0x10);
                let model = m.ram.r32(set + 0x1c);
                let mats = m.ram.r32(o + 0x1c);
                let t: Vec<f32> = (0..4).map(|k| m.ram.rf32(mats + 0x30 + 4 * k)).collect();
                println!(
                    "  object {o:#x} flags {:#x} {} set flags {:#x} model {model:#x} tris {} mats {mats:#x} first matrix's place {t:?}",
                    m.ram.r32(o),
                    m.ram.cstr(set + 0x4c),
                    m.ram.r32(set),
                    if model != 0 { m.model_triangles(model).len() } else { 0 }
                );
                if model != 0 && std::env::var("OKB_BR3TRISTATS").is_ok() {
                    let tris = m.model_triangles(model);
                    let black = tris.iter().filter(|t| t.rgba.iter().all(|c| c[0] == 0 && c[1] == 0 && c[2] == 0)).count();
                    let untex = tris.iter().filter(|t| t.tex.is_none()).count();
                    let nimg = tris.iter().filter(|t| t.tex.is_some_and(|(tbp, _)| m.set_image_at(set, tbp).is_none())).count();
                    let mut hist = std::collections::BTreeMap::new();
                    for t in &tris {
                        *hist.entry(t.tex.and_then(|(tbp, _)| m.set_image_at(set, tbp))).or_insert(0) += 1;
                    }
                    println!("    images used: {hist:?}");
                    let outside = tris.iter().filter(|t| t.uv.iter().any(|uv| uv[0] < -0.01 || uv[0] > 1.01 || uv[1] < -0.01 || uv[1] > 1.01)).count();
                    println!("    tris {}: black colour {black}, untextured {untex}, texture not in the set {nimg}, uv outside 0..1 {outside}", tris.len());
                }
                node = m.ram.r32(node + 4);
                guard += 1;
            }
            for d in &m.draws3d {
                let tris = m.model_triangles(d.model);
                let hidden = d.hidden.iter().filter(|h| **h).count();
                println!(
                    "  model {:#x} set {:#x}: {} tris, {} matrices, {} parts hidden of {}, prim {:#x} alpha {:#x}",
                    d.model,
                    d.set,
                    tris.len(),
                    d.matrices.len(),
                    hidden,
                    d.hidden.len(),
                    d.prim,
                    d.alpha
                );
                println!("    vp {:?}", d.view_projection);
                for t in tris.iter().take(2) {
                    let mat = d.matrices.get(t.mat[0] as usize).copied().unwrap_or_default();
                    let p = t.pos[0];
                    let wp: [f32; 4] = std::array::from_fn(|k| p[0] * mat[0][k] + p[1] * mat[1][k] + p[2] * mat[2][k] + mat[3][k]);
                    let vp = &d.view_projection;
                    let cl: [f32; 4] = std::array::from_fn(|k| wp[0] * vp[0][k] + wp[1] * vp[1][k] + wp[2] * vp[2][k] + wp[3] * vp[3][k]);
                    println!("    local {:?} mat#{} world {:?} clip {:?} -> {:.1},{:.1}", p, t.mat[0], wp, cl, cl[0] / cl[3], cl[1] / cl[3]);
                }
            }
        }
        for (i, d) in m.draws.iter().enumerate() {
            let (x0, y0) = (d.xy[0][0] - 0x6c0 as f32, d.xy[0][1] - if d.halved { 0x790 } else { 0x720 } as f32);
            let (x1, y1) = (d.xy[3][0] - 0x6c0 as f32, d.xy[3][1] - if d.halved { 0x790 } else { 0x720 } as f32);
            let tex = d.tex.map(|t| format!("tex {:#x}#{}", t.table, t.image)).unwrap_or_default();
            println!("  d{i:03} rect {x0:.1},{y0:.1}..{x1:.1},{y1:.1} uv {:.1},{:.1}..{:.1},{:.1} {tex} rgba {:?} z {:#x}", d.uv[0][0], d.uv[0][1], d.uv[3][0], d.uv[3][1], d.rgba, d.z);
        }
        // OKB_BR3PNG=FILE: the last frame drawn in software (640 × 448, the field's lines doubled), for comparing screens
        // a movie showing: its picture is the frame (decoded up to it)
        if let (Ok(path), Some((name, bytes, index))) = (std::env::var("OKB_BR3PNG"), m.movie_picture()) {
            println!("movie {name} picture {index}");
            if let Ok(mut mv) = openkumite::games::bloody_roar::formats::pss::Movie::open(bytes.clone()) {
                let (w, h) = mv.size();
                let mut px = None;
                for _ in 0..=index {
                    px = mv.next_frame().or(px);
                }
                if let Some(img) = px.and_then(|p| image::RgbaImage::from_raw(w, h, p)) {
                    let _ = img.save(&path);
                }
            }
            return;
        }
        if let Ok(path) = std::env::var("OKB_BR3PNG") {
            render_png(&m, &path);
        }
        // OKB_BR3TEXDUMP=DIR: every loaded set's images as PNG files (DIR/<table>_<image>.png)
        if let Ok(dir) = std::env::var("OKB_BR3TEXDUMP") {
            for (table, bytes) in &m.ti_copies {
                for i in 0..256 {
                    let Some(im) = openkumite::games::bloody_roar::formats::br3_ti::decode(bytes, i) else { break };
                    if let Some(img) = image::RgbaImage::from_raw(im.width, im.height, im.rgba) {
                        let _ = img.save(format!("{dir}/{table:x}_{i}.png"));
                    }
                }
            }
        }
        // OKB_BR3DUMP=FILE: the whole memory after the run
        if let Ok(path) = std::env::var("OKB_BR3DUMP") {
            let _ = std::fs::write(&path, m.ram.slice(0, 32 << 20));
        }
        // OKB_BR3PEEK="addr,addr:16,..": words (or halves) of the game's memory after the run
        if let Ok(list) = std::env::var("OKB_BR3PEEK") {
            for item in list.split(',').filter(|i| !i.is_empty()) {
                let (a, half) = item.split_once(':').map(|(a, w)| (a, w == "16")).unwrap_or((item, false));
                let Ok(at) = u32::from_str_radix(a.trim_start_matches("0x"), 16) else { continue };
                if half {
                    println!("  peek {at:#x}: {:#x}", m.ram.r16(at));
                } else {
                    println!("  peek {at:#x}: {:#x}", m.ram.r32(at));
                }
            }
        }
        // the live tasks: data address, update, the first words of their data
        let head = 0x001f_4e90u32;
        let mut node = m.ram.r32(head);
        while node != head {
            let update = m.ram.r32(node + 8);
            if update != 0 {
                println!("  task {:#x} update {update:#x} data {:#x} {:#x}", node + 0x10, m.ram.r32(node + 0x10), m.ram.r32(node + 0x14));
            }
            node = m.ram.r32(node);
        }
        println!("after {frames} frames, not ported (op.sub: times; ff.xx: task updates):");
        for ((op, sub), n) in &m.unported {
            println!("  {op:02x}.{sub:02x} {n}");
        }
        println!("program functions called, not ported (address: times):");
        for (a, n) in &m.unported_calls {
            println!("  {a:#x} {n}");
        }
    }

    /// The frame's draws composited in software as the GS does for the front end's 2D: texture × colour (0x80 = 1.0),
    /// blended (source − destination) × alpha + destination, nearest texels; each draw as two triangles.
    fn render_png(m: &Machine, path: &str) {
        use openkumite::games::bloody_roar::formats::br3_ti;
        use std::collections::HashMap;
        let (w, h) = (640usize, 448usize);
        let c = m.clear_colour();
        let mut fb: Vec<[f32; 3]> = vec![[c[0] as f32, c[1] as f32, c[2] as f32]; w * h];
        let mut cache: HashMap<(u32, u32), Option<br3_ti::TiImage>> = HashMap::new();
        render_models(m, &mut fb, &mut cache, w, h);
        // the GS's depth test (greater or equal wins): back to front, equal depths in the frame's order
        let mut order: Vec<&openkumite::games::bloody_roar::fight::br3::draw::Draw2d> = m.draws.iter().collect();
        order.sort_by_key(|d| d.z);
        for d in order {
            let tex =
                d.tex.and_then(|t| cache.entry((t.table, t.image)).or_insert_with(|| m.ti_copies.get(&t.table).and_then(|b| br3_ti::decode(b, t.image as usize))).as_ref().map(|_| (t.table, t.image)));
            let img = tex.and_then(|k| cache.get(&k)?.as_ref());
            let yoff = if d.halved { 0x790 as f32 } else { 0x720 as f32 };
            let p: Vec<[f32; 2]> = d.xy.iter().map(|q| [q[0] - 0x6c0 as f32, (q[1] - yoff) * 2.0]).collect();
            for tri in [[0usize, 1, 2], [1, 3, 2]] {
                let [a, b, cc] = tri.map(|i| p[i]);
                let [ua, ub, uc] = tri.map(|i| d.uv[i]);
                let area = (b[0] - a[0]) * (cc[1] - a[1]) - (cc[0] - a[0]) * (b[1] - a[1]);
                if area.abs() < 1e-6 {
                    continue;
                }
                let x0 = a[0].min(b[0]).min(cc[0]).floor().max(0.0) as usize;
                let x1 = (a[0].max(b[0]).max(cc[0]).ceil() as isize).clamp(0, w as isize) as usize;
                let y0 = a[1].min(b[1]).min(cc[1]).floor().max(0.0) as usize;
                let y1 = (a[1].max(b[1]).max(cc[1]).ceil() as isize).clamp(0, h as isize) as usize;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let l1 = ((b[0] - px) * (cc[1] - py) - (cc[0] - px) * (b[1] - py)) / area;
                        let l2 = ((cc[0] - px) * (a[1] - py) - (a[0] - px) * (cc[1] - py)) / area;
                        let l3 = 1.0 - l1 - l2;
                        if l1 < -1e-4 || l2 < -1e-4 || l3 < -1e-4 {
                            continue;
                        }
                        // a Gouraud primitive's corners blended, else its one colour
                        let mut col = match d.shade {
                            Some(sh) => {
                                let [ca, cb, cc2] = tri.map(|i| sh[i]);
                                std::array::from_fn(|k| l1 * ca[k] as f32 + l2 * cb[k] as f32 + l3 * cc2[k] as f32)
                            }
                            None => [d.rgba[0] as f32, d.rgba[1] as f32, d.rgba[2] as f32, d.rgba[3] as f32],
                        };
                        if let Some(im) = img {
                            let u = (l1 * ua[0] + l2 * ub[0] + l3 * uc[0]).floor() as i64;
                            let v = (l1 * ua[1] + l2 * ub[1] + l3 * uc[1]).floor() as i64;
                            let (u, v) = (u.rem_euclid(im.width as i64) as usize, v.rem_euclid(im.height as i64) as usize);
                            let t = &im.rgba[(v * im.width as usize + u) * 4..][..4];
                            for k in 0..3 {
                                col[k] = (col[k] * t[k] as f32 / 128.0).min(255.0);
                            }
                            let ta = t[3] as f32 * 128.0 / 255.0;
                            col[3] = if d.tex_alpha { col[3] * ta / 128.0 } else { col[3] };
                        }
                        let alpha = (col[3] / 128.0).min(1.0);
                        let dst = &mut fb[y * w + x];
                        for k in 0..3 {
                            dst[k] = ((col[k] - dst[k]) * alpha + dst[k]).clamp(0.0, 255.0);
                        }
                    }
                }
            }
        }
        let bytes: Vec<u8> = fb.iter().flat_map(|p| [p[0] as u8, p[1] as u8, p[2] as u8]).collect();
        match image::RgbImage::from_raw(w as u32, h as u32, bytes) {
            Some(img) => {
                if let Err(e) = img.save(path) {
                    eprintln!("{path}: {e}");
                }
            }
            None => eprintln!("{path}: no image"),
        }
    }

    /// The frame's models drawn in software before the 2D (`render_png`): each corner by its matrix, then the camera's
    /// view × projection (GS pixels, the field's halved lines), a depth buffer where the greater depth wins (the GS's
    /// test), textured and coloured as the GS modulates.
    fn render_models(m: &Machine, fb: &mut [[f32; 3]], cache: &mut std::collections::HashMap<(u32, u32), Option<openkumite::games::bloody_roar::formats::br3_ti::TiImage>>, w: usize, h: usize) {
        use openkumite::games::bloody_roar::formats::br3_ti;
        let mut depth = vec![f32::MIN; w * h];
        let dbg = std::env::var("OKB_BR3DBG3D").is_ok();
        // OKB_BR3SKINMARK: the triangles using a skin entry's matrix drawn red
        let mark = std::env::var("OKB_BR3SKINMARK").is_ok();
        let cull: f32 = std::env::var("OKB_BR3CULL").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        // OKB_BR3PROBE=x,y: the triangles drawn at that pixel
        let probe: Option<(usize, usize)> = std::env::var("OKB_BR3PROBE").ok().and_then(|v| {
            let p: Vec<usize> = v.split(',').filter_map(|x| x.parse().ok()).collect();
            (p.len() == 2).then(|| (p[0], p[1]))
        });
        let mut tris_of: std::collections::HashMap<u32, Vec<openkumite::games::bloody_roar::fight::br3::model::Tri3>> = Default::default();
        let no_light = std::env::var("OKB_BR3NOLIGHT").is_ok();
        for d in &m.draws3d {
            let tris = tris_of.entry(d.model).or_insert_with(|| m.model_triangles(d.model));
            let table = m.ram.r32(d.set + 0x2c);
            let (mut on, mut npx, mut notex, mut clipped) = (0, 0, 0, 0);
            for t in tris.iter() {
                if d.part.is_some_and(|p| p != t.part) || d.hidden.get(t.part as usize).copied().unwrap_or(false) {
                    continue;
                }
                let mut sc = [[0f32; 3]; 3];
                let mut ok = true;
                for c in 0..3 {
                    let Some(mat) = d.matrices.get(t.mat[c] as usize) else {
                        ok = false;
                        break;
                    };
                    let p = t.pos[c];
                    let wp: [f32; 4] = std::array::from_fn(|k| p[0] * mat[0][k] + p[1] * mat[1][k] + p[2] * mat[2][k] + mat[3][k]);
                    let vp = &d.view_projection;
                    let cl: [f32; 4] = std::array::from_fn(|k| wp[0] * vp[0][k] + wp[1] * vp[1][k] + wp[2] * vp[2][k] + wp[3] * vp[3][k]);
                    if cl[3] <= 1.0 {
                        ok = false;
                        clipped += 1;
                        break;
                    }
                    sc[c] = [cl[0] / cl[3] - 0x6c0 as f32, (cl[1] / cl[3] - 0x790 as f32) * 2.0, cl[2] / cl[3]];
                }
                if !ok {
                    continue;
                }
                // the boned models' vertex colours lit as the game's VU1 code lights them (`Draw3d::light_at`, the normal
                // turned by its bone); OKB_BR3NOLIGHT=1 keeps the colours as stored
                let lit: [[f32; 4]; 3] = std::array::from_fn(|c| {
                    let col = t.rgba[c].map(|x| x as f32);
                    let n = t.nrm[c];
                    if no_light || n == [0.0; 3] {
                        return col;
                    }
                    let mat = d.matrices[t.mat[c] as usize];
                    let wn: [f32; 3] = std::array::from_fn(|k| n[0] * mat[0][k] + n[1] * mat[1][k] + n[2] * mat[2][k]);
                    let l = d.light_at(wn);
                    let max = openkumite::games::bloody_roar::fight::br3::draw::LIGHT_MAX;
                    [(col[0] * l[0]).min(max), (col[1] * l[1]).min(max), (col[2] * l[2]).min(max), col[3]]
                });
                on += 1;
                if dbg && on == 1 {
                    println!("    first tri on screen at {:?}", sc);
                }
                if t.tex.is_some() && t.tex.and_then(|(tbp, _)| m.set_image_at(d.set, tbp)).is_none() {
                    notex += 1;
                }
                let img = t.tex.and_then(|(tbp, _)| {
                    let i = m.set_image_at(d.set, tbp)?;
                    cache.entry((table, i)).or_insert_with(|| m.ti_copies.get(&table).and_then(|b| br3_ti::decode(b, i as usize))).as_ref()
                });
                let [a, b, c] = sc;
                let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
                if area.abs() < 1e-6 {
                    continue;
                }
                // OKB_BR3CULL=1 / -1: triangles of that winding on screen dropped (a test of the VU1's culling)
                if cull != 0.0 && area * cull > 0.0 {
                    continue;
                }
                let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
                let x1 = (a[0].max(b[0]).max(c[0]).ceil() as isize).clamp(0, w as isize) as usize;
                let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
                let y1 = (a[1].max(b[1]).max(c[1]).ceil() as isize).clamp(0, h as isize) as usize;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let l1 = ((b[0] - px) * (c[1] - py) - (c[0] - px) * (b[1] - py)) / area;
                        let l2 = ((c[0] - px) * (a[1] - py) - (a[0] - px) * (c[1] - py)) / area;
                        let l3 = 1.0 - l1 - l2;
                        if l1 < -1e-4 || l2 < -1e-4 || l3 < -1e-4 {
                            continue;
                        }
                        let z = l1 * a[2] + l2 * b[2] + l3 * c[2];
                        let k = y * w + x;
                        if z < depth[k] {
                            continue;
                        }
                        let mut col: [f32; 4] = std::array::from_fn(|q| l1 * lit[0][q] + l2 * lit[1][q] + l3 * lit[2][q]);
                        if let Some(im) = img {
                            let u = l1 * t.uv[0][0] + l2 * t.uv[1][0] + l3 * t.uv[2][0];
                            let v = l1 * t.uv[0][1] + l2 * t.uv[1][1] + l3 * t.uv[2][1];
                            let tx = ((u * im.width as f32).floor() as i64).rem_euclid(im.width as i64) as usize;
                            let ty = ((v * im.height as f32).floor() as i64).rem_euclid(im.height as i64) as usize;
                            let tp = &im.rgba[(ty * im.width as usize + tx) * 4..][..4];
                            // the texture's alpha only with TCC (TEX0 bit 34); else the vertex's
                            if t.tex.is_some_and(|(_, tcc)| tcc) && tp[3] == 0 {
                                continue;
                            }
                            for q in 0..3 {
                                col[q] = (col[q] * tp[q] as f32 / 128.0).min(255.0);
                            }
                            if t.tex.is_some_and(|(_, tcc)| tcc) {
                                col[3] = col[3] * tp[3] as f32 / 128.0;
                            }
                        }
                        if mark {
                            let nb = m.ram.r32(d.model + 0x1c).max(m.ram.r32(d.model + 0xc)) as u16;
                            if t.mat.iter().any(|&x| x >= nb) {
                                col = [255.0, 0.0, 0.0, 128.0];
                            }
                        }
                        if probe == Some((x, y)) {
                            let im = t.tex.and_then(|(tbp, _)| m.set_image_at(d.set, tbp));
                            println!(
                                "    probe {x},{y}: tex0 {:#x} cbp {:#x} csa {} psm {:#x} model {:#x} part {} mats {:?} tex {:?} image {im:?} uv {:?} rgba {:?} col {col:?}",
                                t.tex0,
                                (t.tex0 >> 37) & 0x3fff,
                                (t.tex0 >> 56) & 0x1f,
                                (t.tex0 >> 20) & 0x3f,
                                d.model,
                                t.part,
                                t.mat,
                                t.tex,
                                t.uv,
                                t.rgba
                            );
                        }
                        use openkumite::games::bloody_roar::fight::br3::draw::GsBlend;
                        let alpha_of = |f: Option<u8>| f.map_or(col[3], |f| f as f32) / 128.0;
                        match d.gs_blend() {
                            GsBlend::Alpha(f) => {
                                // (Cs - Cd) x FIX + Cd
                                let a = alpha_of(f);
                                fb[k] = std::array::from_fn(|q| ((col[q] - fb[k][q]) * a + fb[k][q]).clamp(0.0, 255.0));
                                depth[k] = z;
                                npx += 1;
                                continue;
                            }
                            GsBlend::Add(f) => {
                                // Cs x C + Cd (no depth write)
                                let a = alpha_of(f);
                                fb[k] = std::array::from_fn(|q| (fb[k][q] + col[q] * a).min(255.0));
                                npx += 1;
                                continue;
                            }
                            GsBlend::Sub(f) => {
                                // (0 - Cs) x C + Cd (no depth write)
                                let a = alpha_of(f);
                                fb[k] = std::array::from_fn(|q| (fb[k][q] - col[q] * a).max(0.0));
                                npx += 1;
                                continue;
                            }
                            GsBlend::Opaque => {}
                        }
                        depth[k] = z;
                        npx += 1;
                        fb[k] = [col[0].min(255.0), col[1].min(255.0), col[2].min(255.0)];
                    }
                }
            }
            if dbg {
                println!("  drawn {:#x}: {} tris projected, {} behind, {} untextured lookups, {} pixels", d.model, on, clipped, notex, npx);
            }
        }
    }

    /// Interleaved stereo samples (-1..1) as a 16-bit 48 kHz WAV file.
    fn wav_bytes(s: &[f32]) -> Vec<u8> {
        let data = (s.len() * 2) as u32;
        let mut b = Vec::with_capacity(44 + data as usize);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        for v in [16u32, 0x0002_0001, 48000, 48000 * 4, 0x0010_0004] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data.to_le_bytes());
        for x in s {
            b.extend_from_slice(&((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
        b
    }
}
