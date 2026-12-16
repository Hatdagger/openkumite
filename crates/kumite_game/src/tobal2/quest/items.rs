//! Quest inventory, food clock, and per-limb combat progression.
use serde::{Deserialize, Serialize};
pub const STATS: [&str; 8] = ["HEAD", "BODY", "L HAND", "R HAND", "L FOOT", "R FOOT", "GRAB", "GUARD"];
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Meat,
    Fruit,
    Rotten,
    Potion(u8),
    Ruby,
    Jade,
    Amber,
    Cursed,
    Stone,
}
impl Item {
    pub fn name(self) -> &'static str {
        match self {
            Self::Meat => "MEAT",
            Self::Fruit => "FRUIT",
            Self::Rotten => "OLD MEAT",
            Self::Stone => "PURPLE STONE",
            Self::Potion(c) => ["RED POTION", "BLUE POTION", "GREEN POTION", "GOLD POTION"][usize::from(c % 4)],
            Self::Ruby => "RUBY",
            Self::Jade => "JADE",
            Self::Amber => "AMBER",
            Self::Cursed => "DARK STONE",
        }
    }
    pub fn price(self) -> u32 {
        match self {
            Self::Fruit => 5,
            Self::Meat => 10,
            Self::Stone => 20,
            Self::Potion(_) => 15,
            Self::Rotten => 2,
            _ => 40,
        }
    }
    pub fn gem(self) -> bool {
        matches!(self, Self::Ruby | Self::Jade | Self::Amber | Self::Cursed)
    }
}
pub const STOCK: [Item; 8] = [Item::Fruit, Item::Meat, Item::Stone, Item::Potion(0), Item::Potion(1), Item::Ruby, Item::Jade, Item::Amber];
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Pack {
    pub bag: Vec<Item>,
    pub gems: [Option<Item>; 5],
    pub xp: [u16; 8],
    pub gold: u32,
    pub food: u16,
    pub capacity: u16,
    pub max_hp: u16,
    pub poison: u16,
    /// Ticks during which food and poison advance.
    pub time: u32,
    /// Dialogue, inventory and battle ticks count towards play time only.
    pub other_ticks: u32,
    pub effects: [u8; 4],
    pub known: u8,
    pub keys: u8,
}
impl Default for Pack {
    fn default() -> Self {
        Self { bag: Vec::new(), gems: [None; 5], xp: [0; 8], gold: 0, food: 100, capacity: 100, max_hp: 256, poison: 0, time: 0, other_ticks: 0, effects: [0, 1, 2, 3], known: 0, keys: 0 }
    }
}
impl Pack {
    pub fn new(seed: u32) -> Self {
        let mut p = Self::default();
        let mut v = seed;
        for i in (1..4).rev() {
            v = v.wrapping_mul(1664525).wrapping_add(1013904223);
            p.effects.swap(i, (v as usize >> 16) % (i + 1));
        }
        p
    }
    pub fn sanitize(&mut self) {
        self.bag.truncate(8);
        self.max_hp = self.max_hp.clamp(256, 999);
        self.capacity = self.capacity.clamp(100, 999);
        self.food = self.food.min(self.capacity);
        for slot in &mut self.gems {
            if slot.is_some_and(|g| !g.gem()) {
                *slot = None;
            }
        }
        self.xp.iter_mut().for_each(|n| *n = (*n).min(9899));
    }
    pub fn gain(&mut self, part: usize, amount: u16) {
        if let Some(v) = self.xp.get_mut(part) {
            *v = v.saturating_add(amount).min(9899);
        }
    }
    fn count(&self, item: Item) -> i32 {
        self.gems.iter().filter(|g| **g == Some(item)).count() as i32
    }
    pub fn power(&self, part: usize) -> i32 {
        100 + i32::from(self.xp[part] / 100) * 3 + 15 * self.count(Item::Ruby) + 25 * self.count(Item::Cursed)
    }
    pub fn defence(&self, part: usize) -> i32 {
        100 + i32::from(self.xp[part] / 100) * 3 + 15 * self.count(Item::Jade)
    }
    pub fn insert(&mut self, item: Item) -> bool {
        if self.bag.len() >= 8 {
            return false;
        }
        self.bag.push(item);
        true
    }
    pub fn buy(&mut self, index: usize) -> &'static str {
        let Some(&item) = STOCK.get(index) else { return "NO ITEM" };
        if self.gold < item.price() {
            return "NOT ENOUGH GOLD";
        }
        if !self.insert(item) {
            return "BAG FULL";
        }
        self.gold -= item.price();
        "BOUGHT"
    }
    pub fn sell(&mut self, index: usize) -> &'static str {
        if index >= self.bag.len() {
            return "NO ITEM";
        }
        self.gold = self.gold.saturating_add(self.bag.remove(index).price() / 2);
        "SOLD"
    }
    pub fn remove(&mut self, slot: usize) -> &'static str {
        let Some(Some(item)) = self.gems.get(slot).copied() else { return "EMPTY" };
        if item == Item::Cursed {
            return "VISIT THE PRIEST";
        }
        if !self.insert(item) {
            return "BAG FULL";
        }
        self.gems[slot] = None;
        "REMOVED"
    }
    pub fn effect(&self, c: u8) -> &'static str {
        if self.known & (1 << (c % 4)) == 0 {
            return "UNKNOWN";
        }
        ["HEAL", "POISON", "MAX HP", "MAX FOOD"][usize::from(self.effects[usize::from(c % 4)] % 4)]
    }
    pub fn use_item(&mut self, i: usize, hp: &mut u16, slot: Option<usize>) -> &'static str {
        let Some(&item) = self.bag.get(i) else { return "EMPTY" };
        if item.gem() {
            let Some(index) = slot.or_else(|| self.gems.iter().position(Option::is_none)) else { return "NO FREE SLOT" };
            if !self.gems.get(index).is_some_and(Option::is_none) {
                return "SLOT FULL";
            }
            self.gems[index] = Some(self.bag.remove(i));
            return "EQUIPPED";
        }
        if slot.is_some() {
            return "SELECT A GEM";
        }
        if item == Item::Stone {
            return "GUARD AND LOW IN BATTLE";
        }
        self.bag.remove(i);
        match item {
            Item::Meat | Item::Fruit | Item::Rotten => {
                self.food = self.food.saturating_add(if item == Item::Fruit { 20 } else { 40 }).min(self.capacity);
                if item == Item::Rotten {
                    self.poison = 900;
                    "POISONED"
                } else {
                    "ATE FOOD"
                }
            }
            Item::Potion(c) => {
                self.known |= 1 << (c % 4);
                match self.effects[usize::from(c % 4)] % 4 {
                    0 => *hp = (*hp + 80).min(self.max_hp),
                    1 => self.poison = 900,
                    2 => {
                        self.max_hp = (self.max_hp + 16).min(999);
                        *hp = (*hp + 16).min(self.max_hp);
                    }
                    _ => {
                        self.capacity = (self.capacity + 10).min(999);
                        self.food = (self.food + 10).min(self.capacity);
                    }
                }
                self.effect(c)
            }
            _ => "",
        }
    }
    pub fn elapsed_seconds(&self) -> u32 {
        self.time.saturating_add(self.other_ticks) / 60
    }
    pub fn clock(&mut self, hp: &mut u16, rest: bool, dungeon: bool) {
        self.time = self.time.wrapping_add(1);
        if self.poison > 0 {
            self.poison -= 1;
            if self.time.is_multiple_of(60) {
                *hp = hp.saturating_sub(1);
            }
        }
        if rest || dungeon {
            if self.food == 0 {
                if self.time.is_multiple_of(60) {
                    *hp = hp.saturating_sub(1);
                }
            } else if self.time.is_multiple_of(if rest { 6 } else { 180 + 60 * self.count(Item::Amber) as u32 }) {
                self.food -= 1;
                *hp = (*hp + 1).min(self.max_hp);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transactions_are_atomic() {
        let mut p = Pack { gold: 40, ..Default::default() };
        let mut hp = 70;
        p.buy(5);
        assert_eq!(p.gold, 0);
        p.use_item(0, &mut hp, Some(2));
        assert!(p.power(2) > 100);
        for _ in 0..8 {
            assert!(p.insert(Item::Meat));
        }
        assert_eq!(p.remove(2), "BAG FULL");
        assert_eq!(p.gems[2], Some(Item::Ruby));
        p.sell(0);
        assert_eq!(p.gold, 5);
        p.remove(2);
        assert_eq!(p.power(2), 100);
        assert_eq!(p.buy(0), "BAG FULL");
        assert_eq!(p.gold, 5);
    }
    #[test]
    fn food_rest_and_poison() {
        let mut p = Pack::new(7);
        let mut hp = 90;
        for _ in 0..180 {
            p.clock(&mut hp, false, true);
        }
        assert_eq!((p.food, hp), (99, 91));
        for _ in 0..60 {
            p.clock(&mut hp, true, true);
        }
        assert_eq!((p.food, hp), (89, 101));
        p.insert(Item::Rotten);
        p.use_item(0, &mut hp, None);
        for _ in 0..60 {
            p.clock(&mut hp, false, false);
        }
        assert_eq!(hp, 100);
    }
}
