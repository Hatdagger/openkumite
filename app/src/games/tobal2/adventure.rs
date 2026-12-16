//! Controller-driven field interaction and inventory screens.
use super::{shift, Action, Key, Menu, Screen};
use kumite_game::tobal2::{
    fight::{Pick, HEALTH},
    quest::{
        field::{Event, Field, Place},
        Quest,
    },
};
use kumite_sim::input::Pad;
use std::path::{Path, PathBuf};
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Panel {
    #[default]
    Walk,
    Talk,
    Status,
    Bag,
    Equip,
    Choose(usize),
    Shop,
    Buy,
    Sell,
    Rest,
    Travel,
}
#[derive(Default)]
pub struct Adventure {
    root: PathBuf,
    pub available: bool,
    pub field: Option<Field>,
    pub panel: Panel,
    pub row: usize,
    pub note: &'static str,
    pub timer: u8,
    pub anchor: [i32; 2],
    pub lines: Vec<String>,
    pub line: usize,
    dialogue: Vec<u8>,
}
// Preserve explicit line breaks in the converted messages and wrap long
// lines before pagination. The English prologue uses five rows per page.
fn pages(message: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for line in message.lines() {
        let mut rest = line;
        while let Some((end, _)) = rest.char_indices().nth(23) {
            let split = rest[..end].rfind(' ').filter(|&i| i > 0).unwrap_or(end);
            rows.push(&rest[..split]);
            rest = rest[split..].trim_start();
        }
        rows.push(rest);
    }
    rows.chunks(5).map(|lines| lines.join("\n")).collect()
}

impl Adventure {
    pub fn open(root: &Path) -> Self {
        let dialogue = kumite_fs::read(&root.join("raw/1095.bin")).unwrap_or_default();
        let available = !dialogue.is_empty() && kumite_fs::exists(&root.join("raw/1049.bin"));
        Self { root: root.to_owned(), available, dialogue, ..Default::default() }
    }
    pub fn panel(&mut self, panel: Panel) {
        self.panel = panel;
        self.row = 0;
        self.timer = 0;
    }
    fn note(&mut self, text: &'static str) {
        self.note = text;
        self.timer = 115;
    }
    fn talk(&mut self, q: &Quest) {
        let (group, start, n) = match q.place {
            Place::Inn => (16, 0, 3),
            Place::Temple => (19, 0, 3),
            Place::Store => (14, 0, 2),
            Place::Town => (15, 0, 4),
            Place::Palace => (53, 0, 0),
            Place::Dungeon => (38, 1, 2),
        };
        self.lines.clear();
        self.line = 0;
        if q.place == Place::Palace
            && let Ok(bytes) = kumite_fs::read(&self.root.join("parts/prologue.txt"))
            && let Ok(s) = std::str::from_utf8(&bytes)
        {
            self.lines.extend(pages(s));
        }
        for i in start..start + n {
            if let Some(line) = ok_tobal2_converter::quest::message(&self.dialogue, group, i) {
                self.lines.extend(pages(&line));
            }
        }
        if self.lines.is_empty() {
            self.lines.push(q.place.name().to_owned());
        }
        self.panel(Panel::Talk);
    }
}
impl Menu {
    pub fn explore(&mut self) -> Action {
        self.dirty = true;
        let Some(q) = &mut self.progress.quest else { return Action::None };
        self.screen = Screen::Explore;
        let a = &mut self.adventure;
        a.panel(Panel::Walk);
        if q.finished() {
            a.field = None;
            return Action::None;
        }
        let Ok(field) = Field::load(&a.root, q) else {
            a.field = None;
            a.available = false;
            self.page(Screen::Quest, 2);
            return Action::None;
        };
        if q.pos == [0; 2] || !field.valid(q.pos) {
            q.pos = field.spawn;
        }
        q.moving = false;
        self.picks[0] = Pick { slot: q.hero, alternate: q.alternate };
        self.starting_hp = [i32::from(q.hp), HEALTH];
        let enemy = q.enemy();
        let preview = field.sites.iter().enumerate().find_map(|(i, s)| match s.event {
            Event::Encounter(slot) if q.defeated & (1 << i) == 0 => Some(slot),
            _ => None,
        });
        a.anchor = if enemy.is_some() && !q.boss() { field.sites.get(usize::from(q.cell)).map_or(q.pos, |s| s.at) } else { q.pos };
        a.field = Some(field);
        if q.place == Place::Palace {
            a.talk(q);
        }
        self.picks[1] = Pick::first(enemy.or(preview).unwrap_or(usize::from(q.hero == 0)));
        if let Some(slot) = enemy {
            self.progress.encounter(slot);
            return self.battle();
        }
        Action::Preview
    }
    pub fn walking(&self) -> bool {
        self.screen == Screen::Explore && self.adventure.panel == Panel::Walk
    }
    pub fn field_tick(&mut self, pad: Pad) -> Action {
        let a = &mut self.adventure;
        let Some(q) = &mut self.progress.quest else { return Action::None };
        if q.finished() {
            return Action::None;
        }
        let Some(field) = &a.field else { return Action::None };
        a.timer = a.timer.saturating_sub(1);
        let rest = a.panel == Panel::Rest;
        let walk = a.panel == Panel::Walk;
        q.moving = false;
        if walk || rest {
            q.pack.clock(&mut q.hp, rest, q.place == Place::Dungeon);
            if q.hp == 0 {
                q.retry();
                return self.explore();
            }
            if rest && (q.hp >= q.pack.max_hp || q.pack.food == 0) {
                a.panel(Panel::Walk);
                self.dirty = true;
                return Action::None;
            }
            self.dirty |= q.pack.time.is_multiple_of(180);
        } else {
            q.pack.other_ticks = q.pack.other_ticks.saturating_add(1);
        }
        if walk {
            q.walk(field, i32::from(pad.right) - i32::from(pad.left), i32::from(pad.down) - i32::from(pad.up));
            if let Some((i, Event::Encounter(slot))) = field.near(q)
                && distance_to(q, field, i) < 1450 * 1450
            {
                q.cell = i as u8;
                q.pending = Some(slot);
                return self.explore();
            }
        }
        Action::None
    }
    pub fn field_key(&mut self, key: Key) -> Action {
        use Panel::*;
        let a = &mut self.adventure;
        let Some(q) = &mut self.progress.quest else { return Action::None };
        if q.finished() {
            self.home();
            return Action::None;
        }
        let back = matches!(key, Key::Back | Key::Button(3));
        let confirm = matches!(key, Key::Start | Key::Button(0..=2));
        let prev = matches!(key, Key::Left | Key::Up);
        if back {
            self.dirty = true;
            match a.panel {
                Walk => self.page(Screen::Quest, 1),
                Talk if q.place == Place::Palace => {
                    q.visit(Place::Inn);
                    return self.explore();
                }
                Bag | Equip => a.panel(Status),
                Choose(_) => a.panel(Equip),
                Buy | Sell => a.panel(Shop),
                _ => a.panel(Walk),
            }
            return Action::None;
        }
        if !confirm {
            let n = match a.panel {
                Bag | Buy | Sell | Choose(_) => 8,
                Equip => 5,
                Shop => 2,
                Status => 3,
                Travel => 4,
                _ => return Action::None,
            };
            a.row = shift(a.row, prev, n);
            a.timer = 0;
            return Action::None;
        }
        self.dirty = true;
        let row = a.row;
        match a.panel {
            Walk => {
                if matches!(key, Key::Start | Key::Button(2)) {
                    a.panel(Status);
                } else if key == Key::Button(1) && q.place == Place::Town {
                    a.panel(Travel);
                } else if let Some((index, event)) = a.field.as_ref().and_then(|f| f.near(q)) {
                    match event {
                        Event::Travel(to) => {
                            q.visit(to);
                            return self.explore();
                        }
                        Event::Talk => a.talk(q),
                        Event::Shop => a.panel(Shop),
                        Event::Purify => {
                            for slot in &mut q.pack.gems {
                                if *slot == Some(kumite_game::tobal2::quest::items::Item::Cursed) {
                                    *slot = None;
                                }
                            }
                            q.pack.poison = 0;
                            a.note("BLESSED");
                        }
                        Event::Rest => {
                            q.hp = q.pack.max_hp;
                            q.pack.food = q.pack.capacity;
                            q.pack.poison = 0;
                            a.note("RESTED");
                        }
                        Event::Stairs if q.key => {
                            q.descend();
                            return self.explore();
                        }
                        Event::Stairs => a.note("FIND THE KEY"),
                        Event::Encounter(slot) => {
                            q.cell = index as u8;
                            q.pending = Some(slot);
                            return self.explore();
                        }
                        Event::Pickup(item) => {
                            if q.collect(index, item) {
                                a.note(item.name());
                            } else {
                                a.note("BAG FULL");
                            }
                        }
                    }
                } else {
                    match q.place {
                        Place::Town => a.panel(Travel),
                        Place::Inn | Place::Temple | Place::Store => {
                            q.visit(Place::Town);
                            return self.explore();
                        }
                        _ => a.note("MOVE CLOSER"),
                    }
                }
            }
            Talk => {
                a.line += 1;
                if a.line >= a.lines.len() {
                    if q.place == Place::Palace {
                        q.visit(Place::Inn);
                        return self.explore();
                    }
                    a.panel(Walk);
                }
            }
            Status => match row {
                0 => a.panel(Bag),
                1 if q.hp < q.pack.max_hp && q.pack.food > 0 => a.panel(Rest),
                1 => a.note("CANNOT REST"),
                _ => a.panel(Equip),
            },
            Bag => a.note(q.pack.use_item(row, &mut q.hp, None)),
            Rest => a.panel(Walk),
            Equip if q.pack.gems[row].is_some() => a.note(q.pack.remove(row)),
            Equip => a.panel(Choose(row)),
            Choose(i) => {
                let result = q.pack.use_item(row, &mut q.hp, Some(i));
                if q.pack.gems[i].is_some() {
                    a.panel(Equip);
                    a.row = i;
                }
                a.note(result);
            }
            Travel => {
                q.visit([Place::Dungeon, Place::Store, Place::Inn, Place::Temple][row]);
                return self.explore();
            }
            Shop => a.panel(if row == 0 { Buy } else { Sell }),
            Buy => a.note(q.pack.buy(row)),
            Sell => a.note(q.pack.sell(row)),
        }
        Action::None
    }
}
fn distance_to(q: &Quest, f: &Field, i: usize) -> i64 {
    kumite_game::tobal2::quest::field::distance(q.pos, f.sites[i].at)
}

#[cfg(test)]
mod tests {
    use super::super::Mode;
    use super::*;
    use anyhow::{Context, Result};
    use kumite_game::tobal2::{fight::catalog, quest::items::Item};
    #[test]
    fn long_messages_keep_the_end_of_every_line() {
        let input = "one\ntwo\nthree\nfour\nfive\nsix seven eight nine ten\n01234567890123456789012éEND";
        let output = pages(input);
        assert_eq!(output[0], "one\ntwo\nthree\nfour\nfive");
        assert!(output.iter().all(|p| p.lines().count() <= 5 && p.lines().all(|l| l.chars().count() <= 23)));
        assert_eq!(output.join("").split_whitespace().collect::<String>(), input.split_whitespace().collect::<String>());
    }
    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn new_game_return_to_town_and_resume_inventory() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("disc")?);
        let mut m = Menu::new(false);
        m.roster = catalog(&root)?;
        m.adventure = Adventure::open(&root);
        for key in [Key::Down, Key::Down, Key::Start, Key::Start, Key::Right, Key::Up, Key::Start] {
            m.input(0, key);
        }
        assert_eq!(m.mode, Mode::Quest);
        assert_eq!(m.screen, Screen::Explore);
        assert_eq!(m.adventure.panel, Panel::Talk);
        assert_eq!(m.picks[0], Pick { slot: 1, alternate: true });
        for _ in 0..20 {
            if m.adventure.panel != Panel::Talk {
                break;
            }
            m.input(0, Key::Button(0));
        }
        assert_eq!(m.progress.quest.as_ref().unwrap().place, Place::Inn);
        for key in [Key::Button(0), Key::Button(1), Key::Down, Key::Button(0)] {
            m.input(0, key);
        }
        assert_eq!(m.progress.quest.as_ref().unwrap().place, Place::Store);
        m.progress.quest.as_mut().unwrap().pack.gold = 40;
        for key in [Key::Button(0), Key::Button(0), Key::Up, Key::Up, Key::Up, Key::Button(0), Key::Back, Key::Back, Key::Start, Key::Up, Key::Button(0), Key::Button(0), Key::Button(0)] {
            m.input(0, key);
        }
        assert_eq!(m.adventure.panel, Panel::Equip);
        for _ in 0..3 {
            m.input(0, Key::Back);
        }
        assert_eq!(m.screen, Screen::Quest);
        let save = serde_json::to_vec(&m.progress)?;
        m.progress = serde_json::from_slice(&save)?;
        m.progress.sanitize();
        m.input(0, Key::Start);
        assert_eq!(m.screen, Screen::Explore);
        let q = m.progress.quest.as_ref().unwrap();
        assert_eq!(q.pack.gems[0], Some(Item::Ruby));
        assert_eq!(q.pack.gold, 0);
        assert!(q.alternate);
        assert_eq!(q.hero, 1);
        Ok(())
    }
}
