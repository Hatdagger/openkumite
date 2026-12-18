//! MIF and DGN share a 24-byte encounter format. Both directories store
//! parallel indices into the description and encounter arrays, in rows.
use super::{chapter, number, FIGHTER_IDS, LIFE, PLACES};
use anyhow::{ensure, Context, Result};

pub const WIDTH: usize = 6;
pub const CELLS: usize = WIDTH * 10;

#[derive(Debug, Clone, Copy)]
pub struct Battle {
    enemy: u8,
    persona: u8,
    pub hp: [i32; 2],
    pub seconds: usize,
    pub add_time: bool,
    pub recovery: i32,
    pub difficulty: usize,
}
impl Battle {
    pub fn opponent(self, hero: usize, seed: usize) -> usize {
        if self.enemy == 0x50 {
            return hero;
        }
        // Fixed cast, PS2 guest, mirror and story roles are separate opcodes.
        // Unidentified NPCs and random pools use a stable roster choice.
        let id = match (self.enemy, self.persona) {
            (0x4f, _) => 28,
            (0x51, 17) => 1,
            (0x51, 61) => 6,
            (0x51, 65) => 2,
            (0x51, 69) => 15,
            (0x51, 77 | 87) => 20,
            (0x51, 100 | 102) => 19,
            (id, _) => id,
        };
        FIGHTER_IDS.iter().position(|&v| v == id).unwrap_or_else(|| {
            let slot = (seed.wrapping_add(self.persona as usize)) % 18;
            if slot == hero {
                (slot + 1) % 18
            } else {
                slot
            }
        })
    }
}

pub struct Encounter {
    pub battles: Vec<Battle>,
    pub stage: usize,
    pub gold: u32,
    pub xp: u32,
}
pub struct Dungeon {
    pub entry: usize,
    pub boss: usize,
    pub rooms: [Option<Encounter>; CELLS],
}
impl Dungeon {
    pub fn neighbor(&self, cell: usize, dx: i32, dy: i32) -> Option<usize> {
        if cell >= CELLS || dx.unsigned_abs().saturating_add(dy.unsigned_abs()) != 1 {
            return None;
        }
        let x = (cell % WIDTH).checked_add_signed(dx as isize)?;
        let y = (cell / WIDTH).checked_add_signed(dy as isize)?;
        let target = y * WIDTH + x;
        (x < WIDTH && self.rooms.get(target)?.is_some()).then_some(target)
    }
}
pub struct Mission {
    pub weapon_prize: Option<(usize, usize)>,
    pub encounter: Encounter,
    pub dungeon: Option<Box<Dungeon>>,
}
fn half(row: &[u8], offset: usize) -> usize {
    u16::from_le_bytes([row[offset], row[offset + 1]]) as usize
}
fn life(units: usize) -> i32 {
    (units as i32 * LIFE + 120) / 240
}
struct Table<'a> {
    directory: &'a [u8],
    descriptions: &'a [u8],
    encounters: &'a [u8],
    count: usize,
}
impl<'a> Table<'a> {
    fn parse(bytes: &'a [u8], dungeon: bool) -> Result<Self> {
        let (magic, count) = if dungeon { (b"dgn\0", 10 * CELLS) } else { (b"mif\0", 128) };
        ensure!(bytes.starts_with(magic) && bytes.len() >= 28 + 4 * count, "invalid mission directory");
        let descriptions = half(bytes, 20);
        let encounters = half(bytes, 24);
        ensure!(descriptions >= 28 + 4 * count && encounters >= descriptions && encounters <= bytes.len(), "invalid mission sections");
        Ok(Self { directory: &bytes[28..], descriptions: &bytes[descriptions..encounters], encounters: &bytes[encounters..], count })
    }
    fn read(&self, index: usize) -> Result<Option<(&[u8], Vec<Battle>)>> {
        ensure!(index < self.count, "invalid mission index");
        let id = half(self.directory, index * 2);
        if id == 0xffff {
            return Ok(None);
        }
        let row = self.descriptions.get(id * 32..id * 32 + 32).context("invalid mission description")?;
        let first = half(self.directory, (self.count + index) * 2);
        let mut waves = Vec::new();
        let mut recovery = 0;
        for w in self.encounters.get(first * 24..).context("invalid battle offset")?.as_chunks::<24>().0.iter().take(9) {
            if w[9] == 0xff {
                return Ok(Some((row, waves)));
            }
            let hp = [half(w, 10), half(w, 12)];
            ensure!(hp.iter().all(|x| *x <= 2400), "invalid mission health");
            waves.push(Battle { enemy: w[9], persona: w[4], hp: hp.map(life), seconds: w[18] as usize, add_time: w[19] & 0x40 != 0, recovery, difficulty: w[22] as usize });
            let heal = half(w, 16);
            recovery = if heal & 0x4000 == 0 { life(heal.min(240)) } else { (heal & 0xff) as i32 * LIFE / 100 };
        }
        anyhow::bail!("unterminated battle list")
    }
    fn dungeon(&self, id: usize) -> Result<Dungeon> {
        let mut rooms = std::array::from_fn(|_| None);
        let mut entry = None;
        let mut boss = None;
        for (cell, room) in rooms.iter_mut().enumerate() {
            let Some((r, battles)) = self.read(id * CELLS + cell)? else { continue };
            if battles.is_empty() {
                ensure!(entry.replace(cell).is_none(), "duplicate entrance");
            }
            if r[18] & 0x40 != 0 {
                ensure!(!battles.is_empty() && boss.replace(cell).is_none(), "invalid boss room");
            }
            *room = Some(Encounter { battles, stage: stage(r[18] & 0x3f, r[19]), gold: half(r, 12) as u32, xp: half(r, 14) as u32 });
        }
        Ok(Dungeon { entry: entry.context("missing entrance")?, boss: boss.context("missing boss")?, rooms })
    }
}
fn stage(id: u8, variant: u8) -> usize {
    match id {
        1..=11 => 20 + (id as usize - 1) * 14,
        12 => 174 + (variant as usize & 1) * 7,
        13 => 194 + (variant as usize & 1) * 7,
        14 => 214 + (variant as usize & 3) * 7,
        _ => 246,
    }
}
pub(super) fn read(parts: &[&[u8]]) -> Result<Vec<Mission>> {
    ensure!(parts.len() >= 9, "missing Weapon Master tables");
    let mut out = Vec::with_capacity(PLACES * 2);
    for start in [5, 7] {
        let rooms = Table::parse(parts[start], true)?;
        let locations = Table::parse(parts[start + 1], false)?;
        for i in 0..PLACES {
            let key = 8 * chapter(i) + number(i) - 1;
            let (r, battles) = locations.read(key)?.context("missing map location")?;
            ensure!(!battles.is_empty(), "missing mission battle");
            let dungeon = if matches!(r[18], 15 | 16) { Some(Box::new(rooms.dungeon(r[19] as usize)?)) } else { None };
            let encounter = Encounter { battles, stage: stage(r[18], r[19]), gold: half(r, 20) as u32, xp: half(r, 22) as u32 };
            out.push(Mission { encounter, dungeon, weapon_prize: super::shop::prize(half(r, 24)) });
        }
    }
    Ok(out)
}
