//! Evolution's main-menu tree. `Console_MainSel_SetUpList` (0x25ebf0) reads
//! links and four packed bytes from the `sMainSel_*` records. No guest code
//! runs here: the converter resolves the links to names in modes.json.

use anyhow::{ensure, Context, Result};
use std::collections::{BTreeMap, HashSet};

/// Retail selector slots, left to right (seven on top after the upper-left cell, eight below), then that cell: Dural,
/// locked on the PS2, open here (the user's decision 2026-12-10: every character selectable).
pub const ROSTER: [&str; 16] = ["AKI", "PAI", "LAU", "WOL", "JEF", "KAG", "BLK", "JDK", "SAR", "JAK", "SHN", "LIO", "AOI", "BOZ", "MUE", "DUR"];

/// Moving vertically preserves the physical column, horizontally wraps the row (eight cells each; Dural's the upper
/// row's first).
pub fn select_move(slot: usize, x: i32, y: i32) -> usize {
    let (col, row) = match slot.min(15) {
        15 => (0, 0),
        s if s < 7 => (s as i32 + 1, 0),
        s => (s as i32 - 7, 1),
    };
    let (col, row) = if y != 0 { (col, 1 - row) } else { ((col + x).rem_euclid(8), row) };
    match (col, row) {
        (0, 0) => 15,
        (c, 0) => c as usize - 1,
        (c, _) => c as usize + 7,
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub label: String,
    /// MainSel callback number, or None for a submenu/EXIT.
    pub action: Option<u8>,
    /// Title of the containing menu and the label's DSX frame.
    pub title: usize,
    pub frame: usize,
    /// LC_MAINSEL.FTS description, indexed by the record's tag + 1.
    pub help: usize,
    pub exit: bool,
    next: Option<String>,
    child: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../tests/vf4/evo_menu.json")).unwrap()
    }

    #[test]
    fn evolution_navigation_and_return_cursor() {
        let mut menu = Menu::parse(&reference()).unwrap();
        assert_eq!(menu.rows().map(|e| e.frame).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
        assert_eq!(menu.confirm(), Action::Launch(0)); // direct Arcade, no course submenu
        menu.move_cursor(3);
        assert_eq!(menu.confirm(), Action::None);
        assert_eq!(menu.current().title, 2);
        menu.move_cursor(1);
        assert_eq!(menu.confirm(), Action::Launch(8)); // FREE
        menu.move_cursor(1);
        menu.confirm(); // TRIAL
        assert_eq!(menu.current().title, 23);
        menu.move_cursor(3);
        assert_eq!(menu.confirm(), Action::Launch(12)); // MISSION
        menu.move_cursor(1);
        menu.confirm(); // EXIT returns to TRIAL, not COMMAND
        assert_eq!(menu.current().label, "TRIAL");
        menu.back();
        assert_eq!(menu.current().label, "TRAINING");
        menu.move_cursor(-4); // the first/last row is a stop, not a wrap
        assert_eq!(menu.current().label, "ARCADE");
        menu.move_cursor(99);
        assert_eq!(menu.current().label, "OPTIONS");
        assert_eq!(menu.back(), Action::Title);
    }

    #[test]
    fn corrupt_links_are_rejected_before_navigation() {
        let mut v = reference();
        v["groups"]["menu"]["sMainSel_VS"]["words"][1] = "sMainSel_Arcade".into();
        assert!(Menu::parse(&v).is_err());
        v["groups"]["menu"]["sMainSel_VS"]["words"][1] = "missing".into();
        assert!(Menu::parse(&v).is_err());
    }

    #[test]
    fn selector_preserves_columns_and_reaches_dural() {
        assert_eq!(ROSTER[select_move(0, 0, 1)], "SAR");
        assert_eq!(ROSTER[select_move(7, 0, -1)], "DUR");
        assert_eq!(ROSTER[select_move(15, 0, 1)], "JDK");
        assert_eq!(ROSTER[select_move(14, 0, -1)], "BLK");
        assert_eq!((select_move(0, -1, 0), select_move(15, -1, 0), select_move(6, 1, 0)), (15, 6, 15));
        assert_eq!(select_move(14, 1, 0), 7);
    }

    #[test]
    fn selector_matches_live_locked_cell_and_wrapping() {
        let rows: serde_json::Value = serde_json::from_str(include_str!("../../../tests/vf4/evo_ps2_selector_navigation.json")).unwrap();
        for row in rows["transitions"].as_array().unwrap() {
            let (x, y) = match row["key"].as_str().unwrap() {
                "up" => (0, -1),
                "down" => (0, 1),
                "left" => (-1, 0),
                "right" => (1, 0),
                _ => panic!("unknown reference direction"),
            };
            // Retail cell zero is the locked Dural cell; native roster starts
            // at retail cell one (Akira). Open here: Goh's up / down reach it.
            let before = row["before"].as_u64().unwrap() as usize - 1;
            let after = if before == 7 && y != 0 { 15 } else { row["after"].as_u64().unwrap() as usize - 1 };
            assert_eq!(select_move(before, x, y), after, "{row}");
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Title,
    Launch(u8),
}

#[derive(Clone, Debug)]
pub struct Menu {
    entries: BTreeMap<String, Entry>,
    level: (Vec<String>, usize),
    /// Each parent remembers its selection when a child is entered.
    parents: Vec<(Vec<String>, usize)>,
}

impl Menu {
    pub fn parse(value: &serde_json::Value) -> Result<Self> {
        ensure!(value["format"] == "vf4evo_modes", "unrecognized Evolution modes data");
        let records = value["groups"]["menu"].as_object().context("missing Evolution menu records")?;
        let mut entries = BTreeMap::new();
        for (name, record) in records {
            let w = &record["words"];
            let packed = w[3].as_u64().context("missing menu callback/artwork bytes")? as u32;
            let link = |i: usize| -> Result<Option<String>> {
                if w[i] == 0 {
                    Ok(None)
                } else {
                    Ok(Some(w[i].as_str().context("invalid menu link")?.to_owned()))
                }
            };
            entries.insert(
                name.clone(),
                Entry {
                    name: name.clone(),
                    label: w[8]["str"].as_str().context("missing menu label")?.to_owned(),
                    action: (packed as u8 != 255).then_some(packed as u8),
                    title: ((packed >> 16) & 255) as usize,
                    frame: (packed >> 24) as usize,
                    help: ((w[0].as_u64().context("missing menu tag")? >> 8) & 255) as usize + 1,
                    exit: w[7].as_u64().context("missing menu exit flag")? != 0,
                    next: link(1)?,
                    child: link(2)?,
                },
            );
        }
        let mut menu = Self { entries, level: (Vec::new(), 0), parents: Vec::new() };
        // Validate the whole graph, including currently hidden course menus.
        let mut visited = HashSet::new();
        menu.validate("sMainSel_Arcade", &mut visited)?;
        menu.level.0 = menu.list("sMainSel_Arcade");
        Ok(menu)
    }

    fn validate(&self, name: &str, visited: &mut HashSet<String>) -> Result<()> {
        ensure!(visited.insert(name.to_owned()), "cyclic/shared menu link: {name}");
        let e = self.entries.get(name).with_context(|| format!("missing menu entry {name}"))?;
        for link in [&e.next, &e.child].into_iter().flatten() {
            self.validate(link, visited)?;
        }
        Ok(())
    }

    fn list(&self, first: &str) -> Vec<String> {
        let mut list = Vec::new();
        let mut name = Some(first);
        while let Some(n) = name {
            list.push(n.to_owned());
            name = self.entries[n].next.as_deref();
        }
        list
    }

    pub fn rows(&self) -> impl Iterator<Item = &Entry> {
        self.level.0.iter().map(|n| &self.entries[n])
    }

    pub fn selected(&self) -> usize {
        self.level.1
    }
    pub fn current(&self) -> &Entry {
        let (rows, selected) = &self.level;
        &self.entries[&rows[*selected]]
    }

    pub fn move_cursor(&mut self, delta: i32) {
        let (rows, selected) = &mut self.level;
        *selected = (*selected as i32 + delta).clamp(0, rows.len() as i32 - 1) as usize;
    }

    pub fn back(&mut self) -> Action {
        if let Some(parent) = self.parents.pop() {
            self.level = parent;
            Action::None
        } else {
            Action::Title
        }
    }

    pub fn confirm(&mut self) -> Action {
        let entry = self.current();
        if entry.exit {
            return self.back();
        }
        // Retail Evolution dispatches Arcade directly to character selection.
        // The stored course subtree is not the ordinary Arcade entry flow.
        if entry.action == Some(0) {
            return Action::Launch(0);
        }
        if let Some(child) = &entry.child {
            let next = (self.list(child), 0);
            self.parents.push(std::mem::replace(&mut self.level, next));
            Action::None
        } else {
            entry.action.map_or(Action::None, Action::Launch)
        }
    }
}
