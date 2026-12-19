//! Optional presentation pack. A match works with only its fighters and arena.
use super::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect};
pub(super) enum Overlay {
    Classic(Box<(hud::Hud, art::Art, hud::HudInfo)>),
    Standard(Option<hud::beast::Gauge>, hud::CrossStyles),
}

/// What each fighter brings of its own game's HUD.
#[derive(Clone, Debug, Default)]
pub(super) struct Own {
    pub styles: hud::CrossStyles,
    /// A Tekken 3 fighter's model record and costume (its name picture).
    pub plates: [Option<(usize, usize)>; 2],
    /// A DOA2 fighter's character (its portrait and name pictures).
    pub doa2_chr: [Option<u8>; 2],
    /// A VF4 fighter's character id (its face and name).
    pub vf4_char: [Option<usize>; 2],
    /// A Bloody Roar 2 fighter's data (with its HUD pages) is loaded.
    pub br2_vram: bool,
}

impl Own {
    pub fn of(root: &Path, picks: [&Choice; 2], arena: Title, game: &Match) -> Self {
        let plates = picks.map(|c| {
            (c.title == Title::T3).then(|| {
                let roster = Roster::load(&super::load::assets(root, Title::T3).join("gamedata"));
                let (i, costume) = launch::fighter(&roster, &c.name).ok()?;
                Some((*roster.characters.get(i)?.costumes.get(costume)?, costume))
            })?
        });
        let doa2_chr = picks.map(|c| {
            let who = c.name.split(':').next().unwrap_or_default();
            (c.title == Title::Doa2).then(|| doa2play::ROSTER.iter().find(|r| norm(r.0) == norm(who) || norm(r.3) == norm(who)).map(|r| r.2))?
        });
        let vf4_char = [0, 1].map(|i| if let Fighter::Virtua(v) = &game.fighters[i] { v.setup.fighters.first().map(|f| f.char_id) } else { None });
        let br2_vram = game.fighters.iter().any(|f| matches!(f, Fighter::Psx(b) if b.title == Title::Br2));
        Self { styles: hud::CrossStyles::of(picks.map(|c| c.title), arena), plates, doa2_chr, vf4_char, br2_vram }
    }
}

impl Overlay {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Classic(c) if c.0.beast.is_some() => "br3",
            Self::Standard(Some(_), _) => "br3",
            Self::Classic(_) => "tekken3",
            Self::Standard(..) => "openkumite",
        }
    }
    pub fn load(ctx: &egui::Context, root: &Path, args: &[String], names: &[String; 2], beast: bool, own: &Own) -> Result<(Self, Option<tekken::sound::SoundData>)> {
        // A missing or incomplete optional presentation pack must not prevent
        // a match between fighters from other games.
        let bars = hud::beast::Gauge::load(ctx, &root.join("packs/br3"));
        let gauge = if beast { Some(bars?) } else { bars.ok() };
        let classic = |media: &Path| -> Result<_> {
            let announcer = tekken::sound::SoundData::load(&kumite_assets::Assets { root: media.to_owned() }).context("Tekken 3 announcer audio missing from HUD assets")?;
            let art = art::Art::load(ctx, media);
            let data = hud::HudData::load(&art.screens, &serde_json::Value::Null);
            ensure!(data.bar_w() > 0 && !art.fonts.is_empty(), "--hud-assets must contain Tekken 3 HUD and fonts");
            Ok((art, data, announcer))
        };
        // Tag may contain just Tekken 3 screen art. Keep each candidate's
        // audio and art together, and let a complete standalone pack win.
        let media = if let Some(p) = arg(args, "--hud-assets") {
            Some(classic(Path::new(&p))?)
        } else {
            [root.join("packs/ttt/assets/t3"), root.join("packs/t3/assets"), root.join("t3"), root.to_owned()]
                .into_iter()
                .filter(|p| kumite_fs::exists(&p.join("gamedata/screens.json")))
                .find_map(|p| classic(&p).ok())
        };
        let Some((art, mut data, announcer)) = media else { return Ok((Self::Standard(gauge, own.styles), None)) };
        let mut info = hud::HudInfo { models: [usize::MAX - 1, usize::MAX], names: names.clone(), humans: [true, true], ..Default::default() };
        // A Tekken 3 fighter shows its own name picture in its costume's
        // colours. Everyone else is typeset in the HUD font.
        for (i, plate) in own.plates.iter().enumerate() {
            if let Some((model, costume)) = *plate {
                (info.models[i], info.costumes[i]) = (model, costume);
            }
        }
        for (model, name) in info.models.into_iter().zip(names) {
            data.extra_names.entry(model).or_insert_with(|| name.clone());
        }
        let mut hud = hud::Hud::new(data);
        hud.beast = gauge;
        hud.cross = own.styles;
        hud.reset(&info);
        Ok((Self::Classic(Box::new((hud, art, info))), Some(announcer)))
    }
    /// A tag or team battle changed a seat's fighter: name its plate after the new one.
    pub fn rename(&mut self, seat: usize, name: &str) {
        if let Self::Classic(c) = self {
            let (hud, _, info) = &mut **c;
            info.names[seat] = name.to_owned();
            hud.data.extra_names.insert(info.models[seat], name.to_owned());
        }
    }
    pub fn step(&mut self, g: &Match) {
        match self {
            Self::Classic(c) => c.0.crossover_step(g),
            Self::Standard(Some(gauge), _) => gauge.step(g),
            Self::Standard(None, _) => {}
        }
    }
    pub fn draw(&self, ctx: &egui::Context, g: &Match, names: &[String; 2], paused: bool) {
        if matches!(g.phase, CrossPhase::Fight | CrossPhase::Ready | CrossPhase::Ko) {
            let area = crate::hud::play_area(ctx);
            let scale = (area.width() / 640.).min(area.height() / 360.);
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("psx_gauge")));
            let styles = match self {
                Self::Classic(c) => c.0.cross,
                Self::Standard(_, s) => *s,
            };
            for (i, fighter) in g.fighters.iter().enumerate() {
                let Fighter::Psx(b) = fighter else { continue };
                // (Bloody Roar 2's own half draws its gauge)
                if styles.sides[i] == Some(hud::CrossStyle::Br2) {
                    continue;
                }
                let sign = if i == 0 { 1. } else { -1. };
                let y = if crate::hud::touch_controls() { area.top() + 91. * scale } else { area.bottom() - 32. * scale };
                let edge = pos2(if i == 0 { area.left() } else { area.right() } + sign * 32. * scale, y);
                let rect = |part: f32| Rect::from_two_pos(edge, edge + vec2(sign * 146. * part, 8.) * scale);
                p.rect_filled(rect(1.).expand(scale), 1., Color32::from_black_alpha(210));
                let charge = (f32::from(b.gauge()) / 15360.).clamp(0., 1.);
                let color = if b.form() == 1 {
                    Color32::from_rgb(252, 147, 46)
                } else if charge >= 0.5 {
                    Color32::from_rgb(255, 214, 41)
                } else {
                    Color32::from_rgb(32, 188, 226)
                };
                p.rect_filled(rect(charge), 1., color);
                let mark = edge + vec2(sign * 73., 0.) * scale;
                p.line_segment([mark, mark + vec2(0., 8.) * scale], (scale, Color32::BLACK));
                p.text(edge - vec2(0., 2.) * scale, if i == 0 { Align2::LEFT_BOTTOM } else { Align2::RIGHT_BOTTOM }, "BEAST", FontId::proportional(11. * scale), Color32::WHITE);
            }
        }
        if g.training() {
            training_banner(ctx, paused);
        }
        let (gauge, styles) = match self {
            Self::Classic(c) => return c.0.crossover_draw(ctx, &c.1, g, &c.2, paused),
            Self::Standard(gauge, styles) => (gauge, styles),
        };
        let own = |s| hud::CrossStyles::external(s);
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("cross_hud")));
        let area = crate::hud::play_area(ctx);
        let scale = (area.width() / 640.).min(area.height() / 360.);
        let mid = area.center().x;
        let y = area.top() + 20. * scale;
        let white = Color32::WHITE;
        let label = |at, align, text: &str, size: f32| {
            let font = FontId::proportional(size * scale);
            p.text(at + vec2(scale, scale), align, text, font.clone(), Color32::BLACK);
            p.text(at, align, text, font, white);
        };
        if !matches!(g.phase, CrossPhase::Intro | CrossPhase::Result | CrossPhase::Over | CrossPhase::Replay) {
            if let Some(gauge) = gauge {
                for (i, name) in names.iter().enumerate().filter(|(i, _)| !own(styles.sides[*i])) {
                    gauge.draw_side(&p, g, i, name);
                }
                if !own(styles.centre) {
                    gauge.draw_centre(&p, g);
                }
            } else {
                for (i, name) in names.iter().enumerate().filter(|(i, _)| !own(styles.sides[*i])) {
                    let sign = if i == 0 { -1. } else { 1. };
                    let edge = pos2(mid + sign * 30. * scale, y);
                    let width = (area.width() * 0.5 - 56. * scale).max(0.);
                    let rect = |t: f32| Rect::from_two_pos(edge, edge + vec2(width * t * sign, 13. * scale));
                    p.rect_filled(rect(1.), 2., Color32::from_black_alpha(210));
                    let hp = g.views[i].health.clamp(0, 10000) as f32 / 10000.;
                    p.rect_filled(rect(hp).shrink(scale), 1., if hp < 0.25 { Color32::from_rgb(255, 80, 62) } else { Color32::from_rgb(39, 215, 173) });
                    label(edge + vec2(sign * width, 16. * scale), if i == 0 { Align2::LEFT_TOP } else { Align2::RIGHT_TOP }, name, 13.);
                    for w in 0..if g.training() { 0 } else { g.rounds } {
                        let pos = edge + vec2(sign * (5. + 11. * w as f32), 22.) * scale;
                        p.circle_filled(pos, 3.8 * scale, if w < g.wins[i] { Color32::GOLD } else { Color32::from_black_alpha(170) });
                    }
                }
                if !g.training() && !own(styles.centre) {
                    let clock = if g.clock > 100 * 60 { "--".into() } else { g.clock.div_ceil(60).to_string() };
                    label(pos2(mid, y + 6. * scale), Align2::CENTER_CENTER, &clock, 24.);
                }
            }
        }
        let [own_calls, own_results] = styles.calls.map(|c| c.is_some());
        let call = if paused {
            "PAUSE".into()
        } else {
            match g.phase {
                CrossPhase::Ready | CrossPhase::Fight if own_calls => String::new(),
                CrossPhase::Ko if own_results => String::new(),
                CrossPhase::Result | CrossPhase::Over if own_results && g.winner.is_none() => String::new(),
                CrossPhase::Ready => "READY".into(),
                CrossPhase::Fight if g.phase_frame < 25 && !g.training() => "FIGHT".into(),
                CrossPhase::Ko if g.clock == 0 => "TIME UP".into(),
                CrossPhase::Ko if g.ring_out.is_some() => "RING OUT".into(),
                CrossPhase::Ko => "K.O.".into(),
                CrossPhase::Replay => "REPLAY".into(),
                CrossPhase::Result | CrossPhase::Over => g.winner.map_or_else(|| "DRAW".into(), |i| format!("{} WINS", names[i])),
                _ => String::new(),
            }
        };
        if !call.is_empty() {
            label(area.center() - vec2(0., 75. * scale), Align2::CENTER_CENTER, &call, 25.);
        }
    }
}

/// Win streaks from earlier matches this session, in each player's lower corner: P1 and P3 left, P2 and P4 right.
pub(super) fn streaks(ctx: &egui::Context, streak: &[u32; MAX], count: usize) {
    if streak.iter().take(count).all(|&n| n == 0) {
        return;
    }
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("cross_streak")));
    let area = crate::hud::play_area(ctx);
    let scale = (area.width() / 640.).min(area.height() / 360.);
    for (i, &n) in streak.iter().enumerate().take(count) {
        if n == 0 {
            continue;
        }
        let right = i % 2 == 1;
        let y = area.bottom() - (10. + 16. * (i / 2) as f32) * scale;
        let at = pos2(if right { area.right() - 12. * scale } else { area.left() + 12. * scale }, y);
        let align = if right { Align2::RIGHT_BOTTOM } else { Align2::LEFT_BOTTOM };
        let text = format!("{n} {}", if n == 1 { "WIN" } else { "WINS" });
        let font = FontId::proportional(14. * scale);
        p.text(at + vec2(scale, scale), align, &text, font.clone(), Color32::BLACK);
        p.text(at, align, &text, font, Color32::from_rgb(255, 214, 41));
    }
}

/// Training's label and its keys, under the bars whichever HUD draws them.
fn training_banner(ctx: &egui::Context, paused: bool) {
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("cross_training")));
    let area = crate::hud::play_area(ctx);
    let scale = (area.width() / 640.).min(area.height() / 360.);
    let at = pos2(area.center().x, area.top() + 52. * scale);
    let text = |at, text: &str, size: f32, colour| {
        let font = FontId::proportional(size * scale);
        p.text(at + vec2(scale, scale), Align2::CENTER_CENTER, text, font.clone(), Color32::BLACK);
        p.text(at, Align2::CENTER_CENTER, text, font, colour);
    };
    text(at, "TRAINING", 14., Color32::from_rgb(255, 214, 41));
    let keys = if crate::hud::touch_controls() {
        "SELECT: reset positions · START: pause"
    } else if paused {
        "Start: resume · Esc: leave"
    } else {
        "Select or R: reset positions · Start: pause · Esc: leave"
    };
    text(at + vec2(0., 15. * scale), keys, 10., Color32::WHITE);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn incomplete_tag_hud_is_optional_unless_requested() -> Result<()> {
    use std::fs;
    let root = std::env::temp_dir().join(format!("ok_cross_hud_{}", std::process::id()));
    let tag = root.join("packs/ttt/assets");
    let nested = tag.join("t3");
    fs::create_dir_all(nested.join("gamedata"))?;
    fs::write(nested.join("gamedata/screens.json"), b"{}")?;
    fs::create_dir_all(tag.join("gamedata"))?;
    fs::write(tag.join("gamedata/sound.json"), br#"{"dialect":"ttt"}"#)?;
    let ctx = egui::Context::default();
    let names = ["Yoshimitsu".into(), "Kasumi".into()];
    let (hud, audio) = Overlay::load(&ctx, &root, &[], &names, false, &Own::default())?;
    assert!(matches!(hud, Overlay::Standard(None, _)) && audio.is_none());
    let args = ["--hud-assets".into(), nested.to_string_lossy().into_owned()];
    let err = Overlay::load(&ctx, &root, &args, &names, false, &Own::default()).err().context("explicit incomplete HUD path must fail")?;
    assert!(format!("{err:#}").contains("sound.json"));
    fs::write(nested.join("gamedata/sound.json"), b"invalid")?;
    assert!(matches!(Overlay::load(&ctx, &root, &[], &names, false, &Own::default())?, (Overlay::Standard(None, _), None)));
    fs::remove_dir_all(root)?;
    Ok(())
}
