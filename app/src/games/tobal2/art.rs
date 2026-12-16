//! Title and selection screens drawn in the game's 512×480 coordinate space.
use super::{
    frame::menu_background,
    hud,
    menu::{Menu, Screen, DUMMIES, TITLES},
    raster::{Frame, Page, Pixel, W},
};
use anyhow::Result;
use kumite_game::tobal2::{
    fight::{QUEST_START, STARTERS},
    quest::{Tile, CLOCK, DUNGEONS, HEIGHT, LEVELS, WIDTH},
};
use ok_tobal2_converter::vram::Vram;
use std::path::Path;

pub struct Art {
    logo: Vram,
    pub(super) title: Vec<Pixel>,
    select: Vec<Pixel>,
}
const WHITE: [u8; 3] = [128; 3];
const SILVER: [u8; 3] = [217, 216, 224];
impl Art {
    pub fn load(root: &Path) -> Result<Self> {
        let mut logo = Vram::default();
        for id in [1089, 1093, 1097] {
            logo.hud(id, &kumite_fs::read(&root.join(format!("raw/{id}.bin")))?)?;
        }
        Ok(Self { logo, title: menu_background(root, 635)?, select: menu_background(root, 636)? })
    }
    pub fn draw(&self, out: &mut Frame, mem: &Vram, m: &Menu, tick: u32) {
        if m.screen == Screen::Select {
            out.pixels.copy_from_slice(if m.training() { &self.title } else { &self.select });
            selection(out, mem, m, tick);
        } else {
            out.pixels.copy_from_slice(&self.title);
            if matches!(m.screen, Screen::Title | Screen::Champion) {
                title(out, &self.logo, m, tick);
            } else {
                panel(out, mem, m, tick);
            }
        }
    }
}
fn dark(out: &mut Frame, x: usize, y: usize, w: usize, h: usize) {
    for row in out.pixels.as_chunks_mut::<W>().0.iter_mut().skip(y).take(h) {
        for px in &mut row[x..x + w] {
            for c in &mut px[..3] {
                *c = (*c / 2) + 8
            }
        }
    }
}
fn title(out: &mut Frame, mem: &Vram, m: &Menu, tick: u32) {
    // The two halves of the logo have different bit depths.
    let drift = (tick as f32 * 0.035).sin() * 1.8;
    for (x, page, clut) in [(79, 14, 16574), (256, 158, 32736)] {
        for y in 0..241 {
            for col in 0..177 {
                let pixel = mem.texel(page, clut, (col * 188 / 177) as u8, (y * 256 / 241) as u8);
                if pixel != 0 {
                    out.pixels[(y + 49 + (drift + 2.) as usize - 2) * W + x + col] = super::raster::shade(pixel, [121; 3], 0);
                }
            }
        }
    }
    dark(out, 132, 296, 248, 114);
    if m.screen == Screen::Champion {
        text(out, 181, 313, "CHAMPION", [181, 255, 126]);
        hud::name(out, mem, m.name(m.picks[0].slot), 185, 348, false, [255, 179, 60]);
        text(out, 210, 382, "START", SILVER);
    } else {
        let active = m.title;
        dark(out, 146, 302 + 20 * active, 220, 20);
        for (i, label) in TITLES.iter().enumerate() {
            let y = 305 + 20 * i;
            let color = if active == i { [175, 255, 132] } else { SILVER };
            text(out, 182, y, label, color);
        }
        let y = 305 + 20 * active;
        for h in 0..7 {
            out.rect([150, y + h, 2 + h * 2, 1], [245; 3]);
            out.rect([150, y + 13 - h, 2 + h * 2, 1], [245; 3]);
        }
    }
    for (x, w, h, u, v, clut) in [(179, 220, 25, 0, 0, 17214), (288, 24, 24, 0, 28, 16702), (104, 24, 25, 32, 28, 16958)] {
        out.sprite(mem, Page { page: 13, clut }, [x, 420], [u, v], [w, h], WHITE);
    }
    for (x, u) in [(128, 60), (139, 188), (150, 188), (161, 156)] {
        out.sprite(mem, Page { page: 28, clut: 22387 }, [x, 424], [u, 40], [16, 16], WHITE);
    }
}
fn selection(out: &mut Frame, mem: &Vram, m: &Menu, tick: u32) {
    for (x, u, v) in [
        (43, 184, 88),
        (69, 96, 128),
        (97, 56, 88),
        (125, 56, 212),
        (153, 56, 88),
        (181, 184, 88),
        (207, 136, 212),
        (235, 0, 128),
        (261, 56, 212),
        (309, 84, 212),
        (337, 0, 128),
        (363, 60, 168),
        (389, 0, 128),
        (415, 184, 88),
        (441, 136, 212),
    ] {
        out.sprite(mem, Page { page: 29, clut: 22385 }, [x, 44], [u, v], [28, 40], [55, 137, 255]);
    }
    let choices = m.choices();
    for i in 0..if m.versus() || (m.training() && m.locked[0]) { 2 } else { 1 } {
        if m.locked[i] {
            continue;
        }
        let pick = m.picks[i];
        let start = m.first[i];
        let left = i * 256;
        for j in 0..4 {
            let slot = choices[(start + j) % choices.len()];
            let x = left + 8 + 60 * j;
            if let Some(fighter) = STARTERS.get(slot) {
                out.sprite(mem, Page { page: 141, clut: fighter.palette_row * 64 }, [x as i32, 100], fighter.portrait, [56, 70], WHITE);
            } else {
                out.rect([x, 100, 56, 70], [9, 10, 89]);
                let id = if slot >= QUEST_START { slot - QUEST_START + 1 } else { slot };
                text(out, x + 3, 126, &format!("{id:03}"), [255, 213, 55]);
                hud::name(out, mem, &m.name(slot).chars().take(4).collect::<String>(), x as i32 + 4, 148, false, SILVER);
            }
            if pick.slot == slot {
                let color = if tick % 30 < 8 { [255, 213, 20] } else { [255, 30, 12] };
                for rect in [[x, 100, 56, 2], [x, 168, 56, 2], [x, 100, 2, 70], [x + 54, 100, 2, 70]] {
                    out.rect(rect, color)
                }
            }
        }
        for (x, u, v, clut) in [(6, 224, 0, 19253), (228, 176, 20, 19254)] {
            out.sprite(mem, Page { page: 61, clut }, [left as i32 + x, 85], [u, v], [16, 13], WHITE);
        }
        let x = left + 6;
        out.rect([x, 184, 242, 70], [179, 180, 191]);
        out.rect([x + 1, 185, 240, 68], [245; 3]);
        for line in 0..66 {
            out.rect([x + 2, 186 + line, 238, 1], [0, 0, 187 - line as u8 * 2]);
        }
        text(out, x + 8, 191, if m.training() && i == 1 { "OPPONENT" } else { "Pick Fighter" }, SILVER);
        text(
            out,
            x + 8,
            211,
            if m.roster.get(pick.slot).is_some_and(|c| c.models[0] == c.models[1]) {
                "QUEST"
            } else if pick.alternate {
                "COSTUME 2"
            } else {
                "Up-Costume 2"
            },
            SILVER,
        );
        hud::name(out, mem, m.name(pick.slot), left as i32 + 10, 232, false, [182, 240, 28]);
        if !m.versus() {
            continue;
        }
        let x = if i == 0 { 48 } else { 334 };
        out.rect([x - 4, 386, 140, 20], [116; 3]);
        for step in (0..132).step_by(16) {
            out.sprite(mem, Page { page: 29, clut: 276 * 64 + 55 }, [(x + step) as i32, 390], [144, 32], [(132 - step).min(16) as i32, 12], WHITE);
        }
        for (j, u) in [76, 124, 140].into_iter().enumerate() {
            out.sprite(mem, Page { page: 28, clut: 22387 }, [if i == 0 { 191 } else { 288 } + 11 * j as i32, 390], [u, 40], [16, 16], if i == 0 { [255, 55, 55] } else { [0, 100, 255] });
        }
    }
}
// Small monospaced labels keep the same advance on every host. The
// English patch uses a different alphabet from the fighter-name atlas.
fn text(out: &mut Frame, x: usize, y: usize, s: &str, color: [u8; 3]) {
    for (i, c) in s.chars().enumerate() {
        if x + 17 * i + 14 > W {
            break;
        }
        let rows = match c {
            'A' => [28, 34, 65, 65, 127, 65, 65],
            'B' => [126, 65, 65, 126, 65, 65, 126],
            'C' => [62, 65, 64, 64, 64, 65, 62],
            'D' => [124, 66, 65, 65, 65, 66, 124],
            'E' => [127, 64, 64, 124, 64, 64, 127],
            'F' => [127, 64, 64, 124, 64, 64, 64],
            'G' => [62, 65, 64, 71, 65, 65, 62],
            'H' => [65, 65, 65, 127, 65, 65, 65],
            'I' => [8; 7],
            'J' => [31, 4, 4, 4, 4, 68, 56],
            'L' => [64, 64, 64, 64, 64, 64, 127],
            'W' => [65, 65, 65, 73, 73, 85, 34],
            'X' => [65, 34, 20, 8, 20, 34, 65],
            'Z' => [127, 2, 4, 8, 16, 32, 127],
            '%' => [99, 100, 8, 16, 38, 70, 0],
            '/' => [1, 2, 4, 8, 16, 32, 64],
            '0' => [62, 65, 67, 73, 97, 65, 62],
            '1' => [8, 24, 8, 8, 8, 8, 28],
            '3' => [126, 1, 1, 62, 1, 1, 126],
            '4' => [6, 10, 18, 34, 127, 2, 2],
            '5' => [127, 64, 64, 126, 1, 1, 126],
            '6' => [62, 64, 64, 126, 65, 65, 62],
            '7' => [127, 1, 2, 4, 8, 16, 32],
            '8' => [62, 65, 65, 62, 65, 65, 62],
            '9' => [62, 65, 65, 63, 1, 1, 62],
            'K' => [65, 66, 76, 112, 76, 66, 65],
            'M' => [65, 99, 85, 73, 65, 65, 65],
            'N' => [65, 97, 81, 73, 69, 67, 65],
            'O' => [62, 65, 65, 65, 65, 65, 62],
            'P' => [126, 65, 65, 126, 64, 64, 64],
            'Q' => [62, 65, 65, 65, 69, 66, 61],
            'R' => [126, 65, 65, 126, 68, 66, 65],
            'S' => [62, 65, 64, 62, 1, 65, 62],
            'T' => [127, 8, 8, 8, 8, 8, 8],
            'U' => [65, 65, 65, 65, 65, 65, 62],
            'V' => [65, 65, 65, 34, 34, 20, 8],
            'Y' => [65, 65, 34, 20, 8, 8, 8],
            'i' => [8, 0, 24, 8, 8, 8, 28],
            'c' => [0, 0, 30, 33, 32, 33, 30],
            'k' => [32, 32, 34, 36, 56, 36, 34],
            'g' => [0, 0, 30, 34, 30, 2, 28],
            'h' => [32, 32, 46, 49, 33, 33, 33],
            't' => [0, 16, 60, 16, 16, 17, 14],
            'e' => [0, 0, 30, 33, 63, 32, 30],
            'r' => [0, 0, 46, 49, 32, 32, 32],
            'p' => [0, 0, 62, 33, 62, 32, 32],
            'o' => [0, 0, 30, 33, 33, 33, 30],
            's' => [0, 0, 31, 32, 30, 1, 62],
            'u' => [0, 0, 33, 33, 33, 35, 29],
            'm' => [0, 0, 118, 73, 73, 73, 73],
            '2' => [62, 65, 1, 6, 24, 32, 127],
            '-' => [0, 0, 0, 62, 0, 0, 0],
            _ => [0; 7],
        };
        for (j, row) in rows.into_iter().enumerate() {
            for k in 0..7 {
                if row & (64 >> k) != 0 {
                    let x = x + 17 * i + 2 * k;
                    let y = y + 2 * j;

                    out.rect([x, y, 2, 2], color);
                }
            }
        }
    }
}

const ACTIVE: [u8; 3] = [181, 255, 126];
const GOLD: [u8; 3] = [255, 199, 64];
fn panel(out: &mut Frame, mem: &Vram, m: &Menu, tick: u32) {
    let p = &m.progress;
    let heading = match m.screen {
        Screen::Quest | Screen::Replace => "QUEST",
        Screen::Explore => return map(out, m, tick),
        Screen::Setup => "SETTING",
        Screen::Collection => "MONSTER LIST",
        _ => "OPTION MODE",
    };
    let x = (W - heading.len() * 17) / 2;
    text(out, x + 2, 71, heading, [8, 26, 69]);
    text(out, x, 69, heading, [167, 235, 255]);
    dark(out, 54, 111, 404, 310);
    if m.screen == Screen::Collection {
        for j in 0..10 {
            let k = (m.cursor / 10) * 10 + j;
            let slot = QUEST_START + k;
            if slot >= m.roster.len() {
                break;
            }
            let y = 130 + 26 * j;
            let color = if k == m.cursor {
                dark(out, 65, y - 4, 382, 23);
                ACTIVE
            } else {
                SILVER
            };
            let seen = p.seen.contains(&slot);
            let got = p.available(slot);
            text(out, 84, y, &format!("{:03}", k + 1), color);
            if got || seen {
                hud::name(out, mem, m.name(slot), 155, y as i32, false, color);
            } else {
                text(out, 156, y, "---", color);
            }
            if got || seen {
                text(out, 408, y, if got { "C" } else { "F" }, GOLD);
            }
        }
        text(out, 75, 392, "F FOUGHT   C CAPTURED", SILVER);
        return;
    }
    let none = "NONE".to_owned();
    let items = match m.screen {
        Screen::Setup => vec![
            ("DIFFICULTY", LEVELS[p.difficulty].to_owned()),
            ("ROUND", format!("{} SET", p.rounds)),
            ("TIME", if CLOCK[p.clock] == 0 { none.clone() } else { CLOCK[p.clock].to_string() }),
            ("RECOVERY", if p.recovery == 0 { none } else { format!("{}%", p.recovery * 10) }),
            ("SOUND", if p.mono { "MONO" } else { "STEREO" }.into()),
            ("EXIT", String::new()),
        ],
        Screen::Quest => vec![("NEW GAME", String::new()), ("CONTINUE", String::new()), ("EXIT", String::new())],
        Screen::Replace => vec![("REPLACE QUEST", String::new()), ("CANCEL", String::new())],
        _ => vec![
            ("GAME SETUP", String::new()),
            ("REPLAY", if p.replay.is_none() { none } else { "VS".into() }),
            ("MONSTER LIST", String::new()),
            ("TRAINING", DUMMIES[m.dummy].to_owned()),
            ("TITLE SCREEN", String::new()),
        ],
    };
    for (i, (label, value)) in items.into_iter().enumerate() {
        let y = 134 + i * 34;
        let disabled = match m.screen {
            Screen::Quest => i < 2 && (!m.full() || (i == 1 && p.quest.is_none())),
            Screen::Options => i == 1 && p.replay.is_none(),
            _ => false,
        };
        if m.cursor == i {
            dark(out, 62, y - 5, 386, 25);
            for j in 0..7 {
                out.rect([72, y + j, 2 + 2 * j, 1], GOLD);
                out.rect([72, y + 13 - j, 2 + 2 * j, 1], GOLD);
            }
        }
        let color = if disabled {
            [142; 3]
        } else if i == m.cursor {
            ACTIVE
        } else {
            SILVER
        };
        text(out, 98, y, label, color);
        text(out, 435 - value.len() * 17, y, &value, color);
    }
    if m.screen == Screen::Quest {
        if !m.full() {
            text(out, 83, 346, "CONVERT DISC AGAIN", GOLD);
            text(out, 83, 374, "FOR QUEST DATA", SILVER);
        } else if let Some(q) = &p.quest {
            hud::name(out, mem, m.name(q.hero), 96, 338, false, GOLD);
            text(out, 97, 367, DUNGEONS.get(q.dungeon).copied().unwrap_or("CLEARED"), ACTIVE);
        }
    }
}
fn map(out: &mut Frame, m: &Menu, tick: u32) {
    let Some(q) = &m.progress.quest else { return };
    dark(out, 0, 0, 512, 480);
    dark(out, 0, 0, 512, 480);
    if q.finished() {
        text(out, 130, 212, "QUEST CLEARED", ACTIVE);
        text(out, 208, 265, "START", SILVER);
        return;
    }
    text(out, 46, 35, DUNGEONS[q.dungeon], GOLD);
    text(out, 315, 35, &format!("FLOOR {}", q.floor), SILVER);
    text(out, 46, 65, &format!("HP {}  STONES {}", q.hp, q.stones), ACTIVE);
    for cell in 0..WIDTH * HEIGHT {
        let (x, y) = (60 + 44 * usize::from(cell % WIDTH), 100 + 40 * usize::from(cell / WIDTH));
        let (c, label) = match q.tile(cell) {
            Tile::Wall => ([28, 24, 30], ""),
            Tile::Open => ([107, 87, 70], ""),
            Tile::Stone => ([85, 41, 141], "S"),
            Tile::Food => ([13, 97, 55], "H"),
            Tile::Enemy(_) => ([131, 35, 26], "E"),
            Tile::Exit => (if q.key { [40, 128, 88] } else { [56, 51, 45] }, "X"),
        };
        out.rect([x, y, 42, 38], c);
        text(out, x + 14, y + 12, label, SILVER);
        if cell == q.cell {
            out.rect([x + 5, y + 4, 32, 30], if tick % 40 < 24 { [0, 95, 221] } else { [38, 117, 247] });
            text(out, x + 14, y + 12, "P", [255; 3]);
        }
    }
    text(out, 60, 398, if q.key { "X EXIT OPEN" } else { "BEAT ENEMY FOR KEY" }, GOLD);
    text(out, 60, 428, "E ENEMY S STONE H HEAL", SILVER);
}
