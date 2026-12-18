use super::{data, portrait, Game, Mode, Screen, Series, STAGES};
use anyhow::{Context, Result};
use egui::{pos2, vec2, Align2, Color32 as C, ColorImage, FontId, Painter, Rect, TextureHandle, TextureOptions};
use kumite_game::soulcalibur2::{data::Level, Fight, Impact, LIFE};
use ok_soulcalibur2_converter::{archive::sections, portrait_slot, texture};
use std::{collections::BTreeMap, path::Path};

#[derive(Default)]
pub struct Art {
    images: BTreeMap<usize, TextureHandle>,
    rendered: BTreeMap<usize, TextureHandle>,
    battle: Option<Vec<TextureHandle>>,
}
impl Art {
    fn battle(&mut self, root: &Path, ctx: &egui::Context) -> Result<&[TextureHandle]> {
        if self.battle.is_none() {
            let bytes = data::record(root, 2, 5)?;
            let parts = sections(&bytes);
            let bank = texture::textures(parts.get(3).context("battle interface")?)?;
            let mut images = Vec::new();
            for i in 0..12 {
                let t = bank.iter().find(|t| t.index == i).context("missing battle texture")?;
                let image = ColorImage::from_rgba_unmultiplied([t.w as usize, t.h as usize], &t.decode());
                images.push(ctx.load_texture(format!("sc2/battle/{i}"), image, TextureOptions::LINEAR));
            }
            self.battle = Some(images);
        }
        self.battle.as_deref().context("missing battle art")
    }
    fn face(&mut self, root: &Path, ctx: &egui::Context, index: usize) -> Result<(egui::TextureId, Rect)> {
        let uv = |bottom| Rect::from_min_max(pos2(0., 0.), pos2(1., bottom));
        if let Some(slot) = portrait_slot(index) {
            return Ok((self.image(root, ctx, slot)?, uv(0.75)));
        }
        if let std::collections::btree_map::Entry::Vacant(entry) = self.rendered.entry(index) {
            let bytes = data::record(root, 4, ok_soulcalibur2_converter::fighter_slot(index))?;
            let pixels = portrait::portrait(&bytes)?;
            let image = ColorImage::from_rgba_unmultiplied([portrait::W, portrait::H], &pixels);
            entry.insert(ctx.load_texture(format!("sc2/model/{index}"), image, TextureOptions::LINEAR));
        }
        Ok((self.rendered[&index].id(), uv(1.)))
    }

    fn image(&mut self, root: &Path, ctx: &egui::Context, slot: usize) -> Result<egui::TextureId> {
        if let std::collections::btree_map::Entry::Vacant(entry) = self.images.entry(slot) {
            let b = data::record(root, 2, slot)?;
            let data = sections(&b);
            let bank = texture::textures(data.first().context("interface data")?)?;
            let t = bank.first().context("interface texture")?;
            let image = ColorImage::from_rgba_unmultiplied([t.w as usize, t.h as usize], &t.decode());
            entry.insert(ctx.load_texture(format!("sc2/{slot}"), image, TextureOptions::LINEAR));
        }
        Ok(self.images[&slot].id())
    }
}
const GOLD: C = C::from_rgb(255, 216, 134);
const EDGE: C = C::from_rgb(167, 117, 56);
const INK: C = C::from_rgb(13, 17, 31);
const TEAM: [C; 2] = [C::from_rgb(125, 209, 255), C::from_rgb(255, 124, 95)];
fn text(p: &Painter, center: egui::Pos2, size: f32, msg: &str, color: C) {
    let font = FontId::proportional(size);
    p.text(center + vec2(1.5, 1.5), Align2::CENTER_CENTER, msg, font.clone(), C::from_black_alpha(color.a()));
    p.text(center, Align2::CENTER_CENTER, msg, font, color);
}
// Printed names in the US battle sheet. Each row is 20 texels tall.
// Entries are indexed by roster slot, independently of the active weapon style.
const NAMES: [(usize, usize, usize); 24] = [
    (2, 0, 101),
    (120, 5, 226),
    (2, 1, 52),
    (66, 1, 115),
    (2, 3, 68),
    (120, 6, 205),
    (120, 0, 155),
    (180, 0, 234),
    (120, 2, 215),
    (120, 3, 230),
    (2, 4, 109),
    (2, 5, 97),
    (2, 7, 108),
    (2, 8, 87),
    (2, 9, 64),
    (2, 10, 108),
    (120, 7, 191),
    (120, 4, 212),
    (2, 11, 89),
    (2, 6, 84),
    (2, 2, 106),
    (120, 1, 206),
    (120, 11, 226),
    (120, 8, 209),
];
fn clock(t: u32) -> String {
    format!("{:02}:{:02}.{:02}", t / 3600, t / 60 % 60, t % 60 * 100 / 60)
}
fn battle(p: &Painter, screen: Rect, fight: &Fight, art: &[TextureHandle], run: &Series) {
    let mode = run.mode;
    let s = (screen.width() / 640.).min(screen.height() / 448.);
    let center = screen.center().x;
    let half = (screen.width() * 0.5 / s).min(448.);
    let at = |x: f32, y: f32| pos2(center + x * s, screen.top() + y * s);
    let image = |index: usize, src: [f32; 4], dst: [f32; 4], mirror: bool| {
        let t = &art[index];
        let [w, h] = t.resolution().map(|v| v as f32);
        let [x, y, right, bottom] = src;
        let (l, r) = if mirror { (right - 0.5, x + 0.5) } else { (x + 0.5, right - 0.5) };
        let uv = Rect::from_min_max(pos2(l / w, (y + 0.5) / h), pos2(r / w, (bottom - 0.5) / h));
        p.image(t.id(), Rect::from_min_max(at(dst[0], dst[1]), at(dst[2], dst[3])), uv, C::WHITE);
    };
    for (id, actor) in fight.actors.iter().enumerate() {
        let right = id == 1;
        let side = |a: f32, b: f32, top: f32, bottom: f32| if right { [a, top, b, bottom] } else { [-b, top, -a, bottom] };
        // Stretch only the straight run between the two silver fittings.
        let outside = half - 11.;
        image(0, [0., 0., 100., 42.], side(outside - 100., outside, 27., 69.), right);
        image(0, [100., 0., 220., 42.], side(98., outside - 100., 27., 69.), right);
        image(0, [220., 0., 264., 42.], side(54., 98., 27., 69.), right);
        let ratio = (actor.life as f32 / fight.mission.as_ref().map_or(LIFE, |m| m.max_life[id]) as f32).clamp(0., 1.);
        if ratio > 0. {
            image(if ratio <= 0.25 { 3 } else { 2 }, [1., 0., 14., 16.], side(57., 57. + (outside - 68.) * ratio, 30., 47.), right);
        }
        let (a, row, b) = NAMES[actor.slot];
        let y = (20 * row) as f32;
        image(11, [a as f32, y, b as f32, y + 20.], side(outside - 15. - (b - a) as f32, outside - 15., 51., 71.), false);
        for j in 0..fight.target_wins {
            let x = 56. + 22. * j as f32;
            image(4, [0., 0., 27., 20.], side(x - 13., x + 14., 49., 69.), right);
            if j < fight.wins[id] {
                image(5, [0., 0., 16., 16.], side(x - 8., x + 8., 52., 68.), right);
            }
        }
    }
    image(1, [0., 0., 136., 62.], [-68., 9., 68., 71.], false);
    text(p, at(0., 39.), 39. * s, &format!("{:02}", fight.time_limit().saturating_sub(fight.time).div_ceil(60)), C::from_rgb(215, 230, 255));
    let inset = if crate::hud::touch_controls() { (half * 0.46).min(201.) } else { 140. };
    text(p, at(half - inset, 14.), 17. * s, mode.label(), C::WHITE);
    let desc = match mode {
        Mode::Arcade if run.cleared == 6 => "DESTINED BATTLE".into(),
        Mode::Arcade if run.cleared == 7 => "FINAL BATTLE".into(),
        Mode::TimeAttack | Mode::Arcade => format!("STAGE  {}    {}", run.cleared + 1, clock(run.elapsed)),
        Mode::Survival => format!("WINS  {:02}", run.cleared + u32::from(fight.result == Some(0))),
        Mode::Team => format!("STAGE  {}    {}  vs  {}", run.cleared + 1, run.remaining(0), run.remaining(1)),
        Mode::VersusTeam => format!("TEAM   {}  vs  {}", run.remaining(0), run.remaining(1)),
        _ => format!("ROUND  {}", fight.round),
    };
    text(p, at(inset - half, 14.), 17. * s, &desc, C::WHITE);
}
fn practice(p: &Painter, screen: Rect, fight: &Fight, training: &super::practice::Training, marks: [Option<glam::Vec2>; 2]) {
    let s = (screen.width() / 640.).min(screen.height() / 448.);
    let half = (screen.width() * 0.5 / s).min(448.);
    let at = |x: f32, y: f32| pos2(screen.center().x + x * s, screen.top() + y * s);
    let left = 43. - half;
    let panel = Rect::from_min_max(at(left, 24.), at(left + 215., 87.));
    p.rect_filled(panel, 1., C::from_black_alpha(166));
    p.rect_stroke(panel, 1., egui::Stroke::new(1.6 * s, C::from_gray(215)), egui::StrokeKind::Inside);
    let cyan = C::from_rgb(65, 239, 240);
    let label = |x: f32, y: f32, size: f32, msg: &str, col| {
        let pos = at(x, y);
        let font = FontId::proportional(size * s);
        p.text(pos + vec2(s, s), Align2::LEFT_CENTER, msg, font.clone(), C::BLACK);
        p.text(pos, Align2::LEFT_CENTER, msg, font, col);
    };
    label(left + 6., 37., 17., "ATTACK DATA", C::YELLOW);
    // Practice currently applies the full damage in the attack table.
    label(left + 6., 56., 16., "DAMAGE :", cyan);
    label(left + 96., 56., 16., &format!("{}   ({}%)", fight.last_damage, fight.last_percent), C::WHITE);
    label(left + 6., 74., 16., "TOTAL :", cyan);
    label(left + 96., 74., 16., &fight.combo_damage.to_string(), C::WHITE);
    label(half - 193., 14., 18., "P R A C T I C E", C::WHITE);
    label(half - 292., 37., 17., "FREE STYLE", GOLD);
    label(half - 292., 58., 17., training.name(), C::WHITE);
    if training.hits > 1 {
        label(left + 6., 104., 18., &format!("{} HITS", training.hits), GOLD);
    }
    for (i, key) in training.history.iter().enumerate() {
        label(left + 6., 128. + 19. * i as f32, 15., key, if i == 0 { GOLD } else { C::WHITE });
    }
    if let kumite_game::soulcalibur2::Action::Strike(id) = fight.actors[0].action {
        let a = &fight.actors[0].style.strikes[id];
        label(half - 292., 80., 15., &format!("FRAME {} / {}    ACTIVE {}–{}", fight.actors[0].frame, a.duration, a.start, a.end), cyan);
    }

    for (hit, point) in fight.impacts.iter().zip(marks) {
        let (Some(hit), Some(point)) = (hit, point) else { continue };
        if hit.guarded {
            continue;
        }
        let pos = screen.min + vec2(point.x * screen.width(), point.y * screen.height());
        let alpha = ((Impact::TICKS - hit.age) as f32 / 7.).min(1.);
        let word = match hit.level {
            Level::High => Some(("HIGH", C::from_rgb(131, 38, 224))),
            Level::Mid => Some(("MID", C::from_rgb(255, 204, 8))),
            Level::Low => Some(("LOW", C::from_rgb(36, 148, 243))),
            Level::Unknown => None,
        };
        if let Some((msg, color)) = word {
            for j in 1..=12 {
                let d = j as f32;
                let bounds = Rect::from_center_size(pos, vec2(37. + d * 5., 10. + d * 2.2) * s);
                p.rect_filled(bounds, 10. * s, color.gamma_multiply(alpha * 0.15));
            }
            text(p, pos, 18. * s, msg, C::WHITE.gamma_multiply(alpha));
        }
        let sign = if hit.toward_attacker.dot(fight.actors[0].position - fight.actors[1].position) > 0. { 1. } else { -1. };
        let x = (pos.x + sign * (64. + 2. * hit.age as f32) * s).clamp(screen.left() + 18. * s, screen.right() - 18. * s);
        let y = pos.y - (27. + hit.age as f32 * 1.8) * s;
        let col = if hit.age < 16 { C::YELLOW } else { C::WHITE };
        text(p, pos2(x, y), 25. * s, &hit.damage.to_string(), col.gamma_multiply(alpha));
    }
}

pub fn paint(game: &mut Game, ctx: &egui::Context) -> Result<()> {
    if let Some(player) = &mut game.cinema {
        player.paint(ctx);
        return Ok(());
    }
    let touch = crate::hud::touch_controls();
    let screen = if game.fight.is_some() && game.cut.is_none() { crate::hud::play_area(ctx) } else { ctx.content_rect() };
    let w = screen.width().min(screen.height() * 1.9);
    let s = (w / 1280.).min(screen.height() / 720.);
    let p = ctx.layer_painter(egui::LayerId::background());
    let center = screen.center();
    let at = |x: f32, y: f32| center + vec2(x - 640., y - 360.) * s;
    let rect = |x, y, w, h| Rect::from_center_size(at(x, y), vec2(w, h) * s);
    let label = |x, y, sz, m: &str, col| text(&p, at(x, y), sz * s, m, col);
    let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    if let Some((_, progress)) = game.replay.current() {
        label(640., 58., 28., "REPLAY", GOLD);
        p.rect_filled(rect(640., 656., 380., 3.), 0., EDGE);
        p.rect_filled(rect(450. + 190. * progress, 656., 380. * progress, 3.), 0., GOLD);
        label(640., 683., 18., if game.paused { "PAUSED" } else { "START    SKIP" }, C::WHITE);
        return Ok(());
    }
    if let Some(fight) = &game.fight {
        if let Some(cut) = game.cut {
            use super::Shot;
            let progress = cut.tick as f32 / cut.duration(fight) as f32;
            let title = match cut.shot {
                Shot::Arena if game.mode == Mode::Arcade && game.series.cleared == 6 => "DESTINED BATTLE",
                Shot::Arena if game.mode == Mode::Arcade && game.series.cleared == 7 => "FINAL BATTLE",
                Shot::Arena => game.mode.label(),
                Shot::Entrance(i) => &game.names[game.picks[i]],
                Shot::Victory(i) => &format!("{}    WINS", game.names[game.picks[i]]),
            };
            if let Some(line) = super::voices::Bank::subtitle(&game.voices, cut, fight) {
                let width = (line.chars().count() as f32 * 16. + 112.).clamp(480., 1230.);
                p.rect_filled(rect(640., 590., width, 49.), 3., C::from_black_alpha(160));
                label(640., 590., 28.0_f32.min(1740. / line.len().max(1) as f32), line, C::WHITE);
            } else {
                p.rect_filled(rect(640., 665., 1280., 110.), 0., C::from_black_alpha(146));
                label(640., 659., 40., title, GOLD);
            }
            if cut.shot == Shot::Arena {
                let t = (progress * 5.).clamp(0., 1.);
                let dx = (1. - t).powi(3) * 440.;
                let exit = ((progress - 0.78) * 5.).clamp(0., 1.).powi(2) * 390.;
                for (i, &slot) in game.picks.iter().enumerate() {
                    let sign = if i == 0 { -1. } else { 1. };
                    let x = 640. + sign * (417. + dx + exit);
                    let (id, crop) = game.art.face(&game.root, ctx, slot)?;
                    let panel = rect(x, 316., 270., 202.);
                    p.rect_filled(panel.expand(3. * s), 2., EDGE);
                    p.image(id, panel, crop, C::WHITE);
                    p.rect_filled(rect(x, 445., 276., 52.), 1., C::from_black_alpha(218));
                    label(x, 444., 29., &game.names[slot], TEAM[i]);
                }
                let alpha = (t * (1. - exit / 390.) * 255.) as u8;
                if alpha > 0 {
                    p.rect_filled(rect(640., 347., 110., 77.), 5., C::from_black_alpha(alpha / 2));
                    label(640., 343., 54., "VS", C::from_rgba_unmultiplied(255, 216, 134, alpha));
                }
            }
            let hold = cut.holding(fight);
            if let Shot::Victory(i) = cut.shot {
                let score = match game.mode {
                    Mode::TimeAttack => clock(game.series.elapsed),
                    Mode::Survival => format!("{}  WINS", game.series.cleared),
                    Mode::Team | Mode::VersusTeam => format!("TEAM {} WINS", i + 1),
                    _ => String::new(),
                };
                label(640., 60., 25., &score, C::WHITE);
                if game.new_record {
                    label(640., 96., 21., "NEW RECORD", GOLD);
                }
            }
            label(640., 698., 18., if hold { "START   CONTINUE" } else { "START   SKIP" }, C::WHITE);
            let edge = if matches!(cut.shot, Shot::Victory(_)) { progress } else { progress.min(1. - progress) };
            let fade = (1. - (edge * 16.).clamp(0., 1.)) * 150.;
            p.rect_filled(screen, 0., C::from_black_alpha(fade as u8));
            if game.paused {
                label(640., 340., 56., "PAUSE", GOLD);
            }
            return Ok(());
        }
        if fight.training {
            if !game.paused {
                practice(&p, screen, fight, &game.training, game.scene.as_ref().map(|scene| scene.effects.marks).unwrap_or_default());
            }
        } else {
            let art = game.art.battle(&game.root, ctx)?;
            battle(&p, screen, fight, art, &game.series);
            if let Some(m) = &fight.mission {
                let hint = if m.id == 0 {
                    format!("TRAINING      {}", ["A", "B", "K", "G", "A+G", "B+G", "CLEAR"][m.exercise.min(6)])
                } else if m.wall_goal() || m.air_goal() {
                    format!("{} COMBO HITS    {}", if m.wall_goal() { "WALL" } else { "AIR" }, m.goal_hits)
                } else if m.id % 58 == 3 {
                    format!("{} / 20 HITS", m.hits)
                } else if m.id == 91 {
                    "STAY ON YOUR FEET".into()
                } else if m.id % 58 == 10 {
                    format!("BOMB    P{}", m.bomb + 1)
                } else {
                    format!("BATTLE  {} / {}", game.campaign.wave + 1, game.campaign.encounter().battles.len())
                };
                label(640., 131., 22., &hint, GOLD);
            }
        }
        if game.paused && fight.training {
            use kumite_game::soulcalibur2::practice::CATEGORIES;
            let t = &game.training;
            let guide = &fight.actors[0].style.guide;
            let inactive = C::from_rgb(24, 39, 64);
            p.rect_filled(rect(640., 360., 980., 614.), 8., C::from_rgba_unmultiplied(5, 11, 28, 245));
            label(420., 99., 31., "COMMAND LIST", GOLD);
            label(866., 99., 22., &format!("B    Opponent    {}", t.name()), C::WHITE);
            for (i, name) in CATEGORIES.into_iter().chain(["Frames"]).enumerate() {
                let x = 224. + i as f32 * 104.;
                let active = t.tab == i;
                let enabled = guide.get(i).is_none_or(|rows| !rows.is_empty());
                p.rect_filled(rect(x, 157., 101., 42.), 3., if active { C::from_rgb(17, 85, 87) } else { inactive });
                label(
                    x,
                    157.,
                    21.,
                    name,
                    if active {
                        GOLD
                    } else if enabled {
                        C::WHITE
                    } else {
                        C::GRAY
                    },
                );
            }
            if let Some(entries) = guide.get(t.tab) {
                let first = t.cursor / 5 * 5;
                for (i, entry) in entries.iter().enumerate().skip(first).take(5) {
                    let y = 226. + (i - first) as f32 * 74.;
                    let selected = i == t.cursor;
                    p.rect_filled(rect(640., y, 934., 70.), 4., if selected { C::from_rgb(16, 78, 82) } else { inactive });
                    label(213., y, 23., &(i + 1).to_string(), if selected { GOLD } else { C::WHITE });
                    let line = |offset, value: &str, color| {
                        let font = FontId::proportional(23. * s);
                        let width = p.layout_no_wrap(value.to_owned(), font.clone(), color).size().x;
                        let size = font.size * (840. * s / width).min(1.);
                        p.text(at(255., y + offset), Align2::LEFT_CENTER, value, FontId::proportional(size), color);
                    };
                    line(-15., &entry.name, if selected { GOLD } else { C::WHITE });
                    line(15., &entry.command, TEAM[0]);
                }
                label(406., 578., 20., &format!("Up / Down     {} of {}", t.cursor + 1, entries.len()), GOLD);
                label(860., 578., 20., "6 forward     2 down     + together     - hold", C::WHITE);
                if entries.get(t.cursor).is_some_and(|e| !e.inputs.is_empty()) {
                    label(892., 628., 20., "K    Play inputs", GOLD);
                }
            } else {
                let rows = super::practice::ROWS;
                for (x, heading) in [(430., "INPUT"), (650., "ACTIVE"), (807., "LENGTH"), (952., "DAMAGE")] {
                    label(x, 207., 20., heading, GOLD);
                }
                for (i, action) in t.moves.iter().skip(t.cursor * rows).take(rows).enumerate() {
                    let y = 246. + i as f32 * 36.;
                    if i % 2 == 0 {
                        p.rect_filled(rect(640., y, 784., 34.), 0., inactive);
                    }
                    label(430., y, 20., &action.input, C::WHITE);
                    label(650., y, 20., &format!("{}–{}", action.first, action.last), C::WHITE);
                    label(807., y, 20., &action.duration.to_string(), C::WHITE);
                    label(952., y, 20., &action.damage.to_string(), C::WHITE);
                }
                label(640., 578., 20., &format!("Up / Down     Page {} / {}", t.cursor + 1, t.moves.len().div_ceil(rows)), GOLD);
            }
            label(496., 628., 20., "Left / Right    Category       A    Reset       Start    Resume", C::WHITE);
        } else if game.paused {
            label(640., 340., 56., "PAUSE", GOLD)
        } else if let Some(winner) = fight.result {
            let msg = if winner == 2 {
                "DRAW"
            } else if fight.ring_out[1 - winner] {
                "RING OUT"
            } else if fight.time >= fight.time_limit() {
                "TIME UP"
            } else {
                "K.O."
            };
            label(640., 324., 74., msg, GOLD);
            if fight.match_over() {
                let stage_done = winner == 0 && game.series.cleared == 7;
                let msg = match game.mode {
                    Mode::TimeAttack if stage_done => format!("CLEAR     {}", clock(game.series.elapsed)),
                    Mode::Survival if winner == 1 => format!("SURVIVAL     {} WINS", game.series.cleared),
                    Mode::Team | Mode::VersusTeam if game.series.remaining(1 - winner) == 1 => format!("TEAM {} WINS", winner + 1),
                    Mode::Team | Mode::VersusTeam => "NEXT FIGHTER".into(),
                    _ => format!("{} WINS", game.names[game.picks[winner]]),
                };
                label(640., 410., 33., &msg, C::WHITE);
                if game.new_record {
                    label(640., 458., 24., "NEW RECORD", GOLD);
                }
                label(640., 545., 24., "Press Start to continue", C::WHITE);
            }
        }
        return Ok(());
    }
    if game.screen != Screen::Arena {
        p.rect_filled(screen, 0., INK);
        let background = match game.screen {
            Screen::Title => 12,
            Screen::Mode => 21,
            _ => 20,
        };
        let image = game.art.image(&game.root, ctx, background)?;
        let area = if game.screen == Screen::Title { rect(640., 360., 960., 720.) } else { screen };
        p.image(image, area, uv, C::WHITE);
    }
    match game.screen {
        Screen::Title => {
            label(640., 655., 21., if game.reel == 0 { "‹   CONSOLE OPENING   ›" } else { "‹   ARCADE OPENING   ›" }, GOLD);
            label(640., 684., 17., "GUARD    PLAY MOVIE", C::WHITE);
            if game.tick % 90 < 74 {
                label(640., 475., 32., "PRESS START", GOLD)
            }
        }
        Screen::Mode => {
            label(640., 72., 38., "MODE SELECT", GOLD);
            for (i, mode) in Mode::ALL.into_iter().enumerate() {
                let y = 135. + i as f32 * 54.;
                let selected = mode == game.mode;
                let frame = rect(640., y, 495., 51.);
                p.rect_filled(frame, 2., if selected { GOLD } else { EDGE });
                p.rect_filled(frame.shrink(2. * s), 1., if selected { C::from_rgb(31, 76, 135) } else { C::from_black_alpha(192) });
                label(640., y, 27., mode.label(), if selected { GOLD } else { C::WHITE });
            }
            let hint = match game.mode {
                Mode::Arcade => "Single player  ·  Eight opponents",
                Mode::Versus => "Two players  ·  Local match",
                Mode::Practice => "Practice  ·  Unlimited time",
                Mode::Watch => "Watch two CPU opponents",
                Mode::WeaponMaster => "Choose a fighter, clear missions and collect weapons",
                Mode::TimeAttack => "Clear eight stages as quickly as possible",
                Mode::Survival => "Defeat consecutive opponents with one life bar",
                Mode::Team => "Build a team of two or three and face eight CPU teams",
                Mode::VersusTeam => "Two players  ·  Choose up to eight fighters per side",
            };
            label(640., 612., 22., hint, C::WHITE);
            if !matches!(game.mode, Mode::Practice | Mode::Versus | Mode::VersusTeam) {
                let level = if game.cpu_level == 0 { "AUTO".to_string() } else { game.cpu_level.to_string() };
                label(640., 644., 20., &format!("‹    CPU LEVEL    {level}    ›"), GOLD);
            }
            if game.mode == Mode::Survival {
                let best = game.records.survival.first().map_or(0, |v| v.1);
                label(640., 671., 19., &format!("BEST    {best} WINS"), GOLD);
            }
        }
        Screen::Master => {
            use kumite_game::soulcalibur2::master::{chapter, number, offer, PLACES};
            let c = &game.campaign;
            let hero = game.picks[0];
            let profile = &c.profile;
            let id = c.index;
            let n = chapter(id);
            let gold = profile.gold;
            let items = &c.book.weapons[hero];
            p.rect_filled(rect(640., 360., 1056., 650.), 4., C::from_black_alpha(197));
            label(640., 85., 38., if c.shop { "WEAPON SHOP" } else { "WEAPON MASTER" }, GOLD);
            label(640., 138., 23., &format!("{}       LV {}       {} EXP       {} GOLD", game.names[hero], profile.level(), profile.xp, gold), C::WHITE);
            if c.shop {
                for (i, item) in items.iter().enumerate() {
                    let x = 403. + 474. * (i / 6) as f32;
                    let y = 211. + 56. * (i % 6) as f32;
                    let status = if i == profile.weapon(hero) {
                        "EQUIPPED".into()
                    } else if profile.owned(hero, i) {
                        "OWNED".into()
                    } else if let Some(price) = offer(id, hero, i) {
                        format!("{price} G")
                    } else {
                        "NOT SOLD HERE".into()
                    };
                    let selected = c.item == i;
                    p.rect_filled(rect(x, y, 458., 53.), 2., if selected { C::from_rgb(38, 75, 132) } else { EDGE });
                    label(x, y - 11., if item.len() > 34 { 14. } else { 18. }, item, if selected { GOLD } else { C::WHITE });
                    label(x, y + 11., 15., &status, GOLD);
                }
                label(640., 636., 20., "START    BUY / EQUIP           BACK    RETURN", C::WHITE);
            } else if let (Some(run), Some(dungeon)) = (&c.run, &c.book.missions[id].dungeon) {
                use kumite_game::soulcalibur2::master::WIDTH;
                let point = |i: usize| (308. + (i % WIDTH) as f32 * 47., 193. + (i / WIDTH) as f32 * 38.);
                for (i, room) in dungeon.rooms.iter().enumerate() {
                    if room.is_none() {
                        continue;
                    }
                    let (x, y) = point(i);
                    if dungeon.neighbor(i, 1, 0).is_some() {
                        p.rect_filled(rect(x + 23.5, y, 47., 4.), 0., EDGE);
                    }
                    if dungeon.neighbor(i, 0, 1).is_some() {
                        p.rect_filled(rect(x, y + 19., 4., 38.), 0., EDGE);
                    }
                }
                for (i, room) in dungeon.rooms.iter().enumerate() {
                    if room.is_none() {
                        continue;
                    }
                    let (x, y) = point(i);
                    let cleared = run.visited & (1 << i) != 0;
                    let (color, mark) = if run.position == i {
                        (TEAM[0], "P1")
                    } else if dungeon.boss == i {
                        (TEAM[1], "B")
                    } else if cleared {
                        (C::from_rgb(33, 107, 89), "·")
                    } else {
                        (EDGE, "?")
                    };
                    if run.cursor == i {
                        p.rect_filled(rect(x, y, 41., 35.), 3., GOLD);
                    }
                    p.rect_filled(rect(x, y, 35., 29.), 2., color);
                    label(x, y, 16., mark, C::WHITE);
                }
                label(851., 214., 26., &c.book.map[16 + id % PLACES], GOLD);
                label(851., 266., 21., &format!("LIFE  {}%       ROOMS  {}", 100 * c.life / LIFE, run.visited.count_ones() - 1), C::WHITE);
                label(851., 301., 20., &format!("{} EXP      {} GOLD", run.xp, run.gold), C::WHITE);
                label(851., 377., 20., "B   BOSS        ?   UNEXPLORED", GOLD);
                if run.position != run.cursor {
                    let b = c.encounter().battles[0];
                    let slot = b.opponent(hero, id * 7 + run.cursor);
                    label(851., 452., 28., &game.names[slot], C::WHITE);
                    label(851., 488., 19., &format!("{} BATTLES", c.encounter().battles.len()), GOLD);
                } else {
                    label(851., 452., 19., "CHOOSE AN ADJACENT ROOM", C::WHITE);
                }
                label(640., 636., 20., "D-PAD    MOVE         START    FIGHT         BACK    LEAVE DUNGEON", C::WHITE);
            } else {
                let prefix = if id >= PLACES { "EXTRA MISSION" } else { "MISSION" };
                label(640., 199., 26., &format!("{}    ·    {}", c.book.map[n], c.book.titles[n]), GOLD);
                label(640., 246., 18., &format!("{prefix}   {}     ·     {}", number(id), if profile.done(id) { "CLEARED" } else { "AVAILABLE" }), C::WHITE);
                label(640., 295., 34., &format!("‹    {}    ›", c.book.map[16 + id % PLACES]), GOLD);
                let galley = p.layout(c.book.objectives[id].clone(), FontId::proportional(23. * s), C::WHITE, 827. * s);
                p.galley(at(640., 386.) - galley.size() * 0.5, galley, C::WHITE);
                if let Some(name) = items.get(profile.weapon(hero)) {
                    label(640., 484., 20., &format!("EQUIPPED    {name}"), GOLD);
                }
                let completed = (0..2 * PLACES).filter(|&i| profile.done(i)).count();
                label(640., 528., 20., &format!("{completed} / {}   MISSIONS COMPLETE", 2 * PLACES), C::WHITE);
                let hint =
                    if c.book.missions[id].dungeon.is_some() { "START    ENTER DUNGEON         A    SHOP         BACK    FIGHTER" } else { "START    FIGHT         A    SHOP         BACK    FIGHTER" };
                label(640., 636., 20., hint, C::WHITE);
            }
            label(640., 580., 20., &c.message, GOLD);
        }
        Screen::TeamSize => {
            label(640., 110., 42., game.mode.label(), GOLD);
            p.rect_filled(rect(640., 340., 550., 254.), 3., C::from_black_alpha(200));
            label(640., 272., 27., "FIGHTERS PER TEAM", C::WHITE);
            label(640., 365., 68., &format!("‹     {}     ›", game.team_size), GOLD);
            label(640., 570., 23., "Select team size and press Start", C::WHITE);
        }
        Screen::Roster => {
            label(640., 62., 36., if game.mode.team() { "TEAM SELECT" } else { "CHARACTER SELECT" }, GOLD);
            if game.mode == Mode::TimeAttack
                && let Some((time, _)) = game.records.time_attack.get(game.picks[0])
                && *time != u32::MAX
            {
                label(1048., if touch { 231. } else { 367. }, 23., &format!("BEST    {}", clock(*time)), GOLD);
            }
            for (cell, &i) in super::roster::GRID.iter().enumerate() {
                let x = 470.5 + (cell % 4) as f32 * 113.;
                let y = 136. + (cell / 4) as f32 * 81.;
                let frame = rect(x, y, 108., 78.);
                p.rect_filled(frame, 2., EDGE);
                p.rect_filled(frame.shrink(2. * s), 1., INK);
                if !game.available(i) {
                    label(x, y, 26., "?", EDGE);
                    continue;
                }
                let (img, crop) = game.art.face(&game.root, ctx, i)?;
                p.image(img, frame.shrink(3. * s), crop, C::WHITE);
                for (seat, &color) in TEAM.iter().enumerate() {
                    if game.picks[seat] == i && (seat == 0 || !game.mode.single()) {
                        let dx = if seat == 0 { -35. } else { 35. };
                        p.rect_stroke(frame.shrink(seat as f32 * 4. * s), 1., egui::Stroke::new(4. * s, color), egui::StrokeKind::Inside);
                        p.rect_filled(rect(x + dx, y - 24., 32., 22.), 1., INK);
                        label(x + dx, y - 24., 17., if seat == 0 { "1P" } else { "2P" }, color);
                    }
                }
            }
            for (i, &slot) in game.picks.iter().enumerate() {
                let x = if i == 0 { 232. } else { 1048. };
                if i == 1 && game.mode.single() {
                    label(x, if touch { 181. } else { 318. }, 32., game.mode.label(), GOLD);
                    continue;
                }
                let (img, crop) = game.art.face(&game.root, ctx, slot)?;
                let panel = if touch { rect(x, 149., 180., 135.) } else { rect(x, 304., 284., 214.) };
                p.rect_filled(panel.expand(3. * s), 2., TEAM[i]);
                p.rect_filled(panel, 2., INK);
                p.image(img, panel, crop, C::WHITE);
                label(x, if touch { 247. } else { 449. }, 30., &game.names[slot], GOLD);
                let status = if game.ready[i] { "READY".to_owned() } else { format!("COSTUME   {}", game.outfits[i] + 1) };
                label(x, if touch { 280. } else { 486. }, 19., &status, C::WHITE);
            }
            if game.mode.team() {
                let both = game.mode.versus();
                for i in 0..=usize::from(both) {
                    let x = match (both, touch) {
                        (false, _) => 640.,
                        (true, true) => 518. + 244. * i as f32,
                        (true, false) => 331. + 618. * i as f32,
                    };
                    let team = &game.series.teams[i];
                    let chosen = team.iter().any(|c| c.fighter == game.picks[i]);
                    let status = if game.ready[i] {
                        "READY"
                    } else if chosen {
                        "ALREADY ON TEAM"
                    } else {
                        &game.names[game.picks[i]]
                    };
                    let compact = touch && both;
                    let caption = if compact {
                        let prompt = if chosen || game.ready[i] { status } else { "" };
                        format!("{}P  {}/{}  {}", i + 1, team.len(), game.team_size, prompt)
                    } else {
                        format!("{}P    {} / {}   ·   {}", i + 1, team.len(), game.team_size, status)
                    };
                    label(x, 603., if compact { 16. } else { 22. }, &caption, TEAM[i]);
                    let space = if both { 223. } else { 450. };
                    let scale = if touch { (space / (68. * game.team_size as f32)).min(1.) } else { 1. };
                    for j in 0..game.team_size {
                        let dst = rect(x + (j as f32 - (game.team_size - 1) as f32 * 0.5) * 68. * scale, 643., 64. * scale, 46. * scale);
                        p.rect_filled(dst, 2., TEAM[i]);
                        p.rect_filled(dst.shrink(1.5 * s), 2., INK);
                        if let Some(member) = team.get(j) {
                            let (img, crop) = game.art.face(&game.root, ctx, member.fighter)?;
                            p.image(img, dst.shrink(2. * s), crop, C::WHITE);
                        }
                    }
                }
                label(
                    640.,
                    697.,
                    17.,
                    if touch {
                        "Start   Add     ·     Back   Undo     ·     Square   Costume"
                    } else {
                        "Start   Add fighter       ·       Back   Undo       ·       First attack   Change costume"
                    },
                    C::WHITE,
                );
            } else {
                label(640., 629., 25., game.mode.label(), GOLD);
                label(640., 681., 19., if touch { "Square   Costume      ·      Start   Confirm" } else { "Square / first attack   Change costume      ·      Start   Confirm" }, C::WHITE);
            }
        }
        Screen::Arena => {
            p.rect_filled(rect(640., 57., 1280., 114.), 0., C::from_black_alpha(185));
            label(640., 43., 35., "STAGE SELECT", GOLD);
            label(640., 86., 22., &format!("{}    VS    {}", game.names[game.picks[0]], game.names[game.picks[1]]), C::WHITE);
            p.rect_filled(rect(640., 655., 1280., 130.), 0., C::from_black_alpha(185));
            label(640., 630., 38., &format!("‹   ARENA {:02} / {}   ›", game.stage + 1, STAGES.len()), GOLD);
            label(640., 681., 22., "Choose arena and press Start", C::WHITE);
        }
        Screen::Fight => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn clock_uses_supported_glyphs_and_whole_simulation_ticks() {
        assert_eq!(super::clock(0), "00:00.00");
        assert_eq!(super::clock(3599), "00:59.98");
        assert_eq!(super::clock(3601), "01:00.01");
    }
}
