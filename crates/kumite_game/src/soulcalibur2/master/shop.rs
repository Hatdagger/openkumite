//! US Weapon Master stock. Item numbers 88..278 use a different fighter
//! order from the select screen. Each group has ten purchasable weapons.
//! Keep this order local to decoding prizes and evaluating chapter stock.
use super::{chapter, COUNT};

const SHOP_SLOTS: [usize; 19] = [13, 14, 17, 15, 0, 2, 4, 10, 11, 6, 7, 8, 3, 16, 23, 5, 1, 9, 12];
const PRICES: [u32; 10] = [600, 900, 1200, 1600, 2200, 3000, 4000, 7800, 9800, 12500];

pub(super) fn prize(id: usize) -> Option<(usize, usize)> {
    let offset = id.checked_sub(88)?;
    Some((*SHOP_SLOTS.get(offset / 10)?, 2 + offset % 10))
}

/// A chapter sells a common tier plus selected weapons from nearby tiers.
/// Both sets of missions share the shop. Owned equipment travels with the player.
pub fn offer(location: usize, slot: usize, item: usize) -> Option<u32> {
    if location >= COUNT {
        return None;
    }
    let group = SHOP_SLOTS.iter().position(|&s| s == slot)?;
    let price = *PRICES.get(item.checked_sub(2)?)?;
    let stocked = match (chapter(location), item) {
        (0, 2) | (1, 3) | (3 | 4, 5) | (5 | 6, 6) | (7 | 8, 7) | (9, 8) | (11, 11) | (14, 9) | (15, 10) => true,
        // Xianghua's weapon at index 4 is a mission prize.
        (2, 4) => group != 11,
        (1, 2) | (4, 6) | (6, 7) | (7, 6) | (9, 7) => matches!(group, 1 | 3 | 5 | 9 | 11),
        (1, 4) => matches!(group, 0 | 2 | 4 | 6 | 10),
        (2, 3) | (6, 5) => matches!(group, 0 | 2 | 4 | 10 | 12),
        (2, 5) => matches!(group, 1 | 3 | 5 | 9 | 11 | 13 | 14),
        (3, 4) => matches!(group, 1 | 3 | 5 | 9 | 15 | 16),
        (3, 6) => matches!(group, 6..=8 | 13 | 18),
        (4, 4) => matches!(group, 0 | 2 | 10 | 12 | 14),
        (5, 5) => matches!(group, 1 | 3 | 9 | 11),
        (5, 7) => matches!(group, 6..=8 | 13 | 14 | 17),
        (7, 8) => matches!(group, 0 | 2 | 4 | 10 | 12 | 14),
        (8, 6) => matches!(group, 0 | 6..=8 | 13),
        (8, 8) => matches!(group, 1 | 3 | 5 | 9 | 11 | 15),
        (12 | 13, 6..=8) => (chapter(location) == 13) == matches!(group, 1 | 3 | 5 | 9 | 11 | 15 | 16),
        _ => false,
    };
    stocked.then_some(price)
}

#[cfg(test)]
mod tests {
    use super::super::{Progress, PLACES, START};
    use super::*;

    #[test]
    fn chapter_shops_and_prizes_cover_every_weapon() {
        let mut n = 0;
        let mut total = 0;
        for id in 88..278 {
            let (slot, item) = prize(id).unwrap();
            let mut sold = false;
            for location in START {
                let offer_here = offer(location, slot, item);
                assert_eq!(offer_here, offer(location + PLACES, slot, item));
                if let Some(price) = offer_here {
                    n += 1;
                    total += price;
                    sold = true;
                }
            }
            assert_eq!(sold, id != 200);
        }
        assert_eq!((n, total), (393, 1_323_500));
        assert_eq!(prize(200), Some((8, 4)));
        assert_eq!(prize(277), Some((12, 11)));
        assert_eq!(prize(87), None);
        assert_eq!(prize(278), None);
        assert_eq!(offer(55, 23, 10), Some(9800));
        assert_eq!(offer(COUNT, 0, 2), None);
        assert_eq!(offer(0, 18, 2), None);
    }

    #[test]
    fn equipment_can_travel_but_unvisited_shops_cannot_sell() {
        let mut p = Progress { gold: 20_000, ..Progress::default() };
        assert!(!p.purchase(0, 0, 11));
        assert!(!p.purchase(40, 0, 11));
        assert!(p.purchase(0, 0, 2));
        assert!(p.purchase(0, 0, 0));
        for i in 0..3 {
            p.complete(i, 0, 0);
        }
        assert!(p.purchase(3, 0, 2));
        assert_eq!(p.gold, 19_400);
        assert_eq!(p.weapon(0), 2);
    }
}
