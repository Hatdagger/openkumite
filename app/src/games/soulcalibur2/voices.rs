//! Disc PHDp voices. Animation programs name a VTB group, which has
//! alternate takes of up to sixteen timed events each.
use super::{Cut, Fight};
use kumite_audio::Audio;
use kumite_game::soulcalibur2::{data::record, Action};
use ok_soulcalibur2_converter::{archive::sections, audio, fighter_slot};
use std::{path::Path, sync::Arc};

type Clip = Arc<[f32]>;

fn sample(bank: &[u8], set: usize, index: usize) -> Option<Clip> {
    let sample = audio::samples(bank).ok()?.into_iter().find(|s| s.set == set && s.index == index)?;
    // The tables include short silent placeholders for unused slots.
    if !(256..=512 * 1024).contains(&sample.bytes.len()) {
        return None;
    }
    let pcm = sample.decode().ok()?;
    let rate = pcm.rate as usize;
    if pcm.channels != 1 || rate < 8000 || pcm.samples.is_empty() {
        return None;
    }
    let n = pcm.samples.len().checked_mul(48000)? / rate;
    let frames = (0..n).flat_map(|j| {
        let pos = j * rate;
        let i = pos / 48000;
        let a = f32::from(pcm.samples[i]);
        let b = f32::from(*pcm.samples.get(i + 1).unwrap_or(&pcm.samples[i]));
        [(a + (b - a) * (pos % 48000) as f32 / 48000.) / 40000.; 2]
    });
    Some(frames.collect())
}

pub(super) fn effects(root: &Path) -> [Option<Clip>; 3] {
    let bytes = record(root, 2, 1).unwrap_or_default();
    let bank = sections(&bytes)[0];
    [(0, 3), (1, 0), (1, 14)].map(|(set, i)| sample(bank, set, i))
}

pub(super) fn name(root: &Path, slot: usize, side: usize) -> Option<Clip> {
    let data = record(root, 4, fighter_slot(slot)).ok()?;
    sample(sections(&data).get(2)?, 0, side)
}

fn word(b: &[u8], p: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?) as usize)
}

fn row(table: &[u8], group: usize, take: usize) -> Option<&[u8]> {
    if !table.starts_with(b"vtb\0") || group >= word(table, 28)?.min(256) {
        return None;
    }
    let start = word(table, 32 + group * 8)?;
    let count = word(table, 36 + group * 8)?;
    let base = word(table, 24)?;
    if count == 0 || start.checked_add(count)? > word(table, 20)?.min(65536) || base > table.len() {
        return None;
    }
    let p = base.checked_add(132 * (start + take % count))?;
    let entry = table.get(p..p.checked_add(132)?)?;
    (usize::from(u16::from_le_bytes([entry[0], entry[1]])) == group).then_some(&entry[4..])
}

// The LPB labels sometimes contain an English recording direction after
// a Japanese prefix. Only show a subtitle when the actual recorded parts
// match an entire string in this fighter's English text table.
fn label(b: &[u8], id: usize) -> Option<&str> {
    let lpb = b.get(word(b, 48)?..)?;
    if !lpb.starts_with(b"lpb\0") || id >= word(lpb, 32)? {
        return None;
    }
    let start = 68 + 84 * id;
    let text = lpb.get(start..start + 80)?.split(|&v| v == 0).next()?;
    let mut i = 0;
    let mut suffix = 0;
    while let Some(&v) = text.get(i) {
        i += 1;
        if !v.is_ascii() {
            if matches!(v,0x81..=0x9f | 0xe0..=0xfc) {
                i += 1;
            }
            suffix = i;
        }
    }
    std::str::from_utf8(text.get(suffix..)?).ok()
}
fn normalized(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}
fn subtitles(table: &[u8]) -> std::collections::HashMap<String, String> {
    let mut captions = std::collections::HashMap::new();
    let Some(count @ 1..=512) = word(table, 4) else { return captions };
    for i in 0..count {
        let Some(offset) = word(table, 8 + i * 4) else { break };
        let Some(line) = (8 + count * 4).checked_add(offset).and_then(|p| table.get(p..)) else { continue };
        let Some(n) = line.iter().take(256).position(|&v| v == 0) else { continue };
        if let Ok(text) = std::str::from_utf8(&line[..n])
            && !text.is_empty()
        {
            captions.insert(normalized(text), text.into());
        }
    }
    captions
}

#[derive(Default)]
struct Take {
    events: Vec<(usize, usize, usize, usize)>,
    text: Option<String>,
}
impl Take {
    fn parse(bytes: &[u8], banks: &[Vec<u8>; 3], available: &[std::collections::HashSet<(usize, usize)>; 3], captions: &std::collections::HashMap<String, String>) -> Option<Self> {
        let mut out = Self::default();
        let mut words = String::new();
        for e in bytes.as_chunks::<8>().0 {
            let half = |i: usize| usize::from(u16::from_le_bytes([e[i], e[i + 1]]));
            let (at, code, id) = (half(0), half(2), half(4));
            if at == 0xffff {
                break;
            }
            let (bank, set) = match code {
                0x200b | 0x200c => (code - 0x200b, 0),
                1..=0x1fff => (2, code >> 12),
                _ => continue,
            };
            if !available[bank].contains(&(set, id)) {
                if bank < 2 {
                    return None;
                }
                continue;
            }
            if bank < 2 {
                words.push_str(label(&banks[bank], id).unwrap_or("missing"));
            }
            out.events.push((at, bank, set, id));
        }
        if !words.is_empty() {
            out.text = captions.get(&normalized(&words)).cloned()
        }
        (!out.events.is_empty()).then_some(out)
    }
}

#[derive(Default)]
pub(super) struct Bank {
    groups: Vec<Vec<Take>>,
    banks: [Vec<u8>; 3],
}
impl Bank {
    pub fn read(root: &Path, slot: usize) -> Self {
        let base = fighter_slot(slot);
        let Ok(bytes) = record(root, 4, base) else { return Self::default() };
        let parts = sections(&bytes);
        let Some(&table) = parts.get(5) else { return Self::default() };
        let Some(&combat) = parts.get(12) else { return Self::default() };
        let captions = subtitles(parts.get(6).copied().unwrap_or_default());
        let [entry, win] = if matches!(slot, 18 | 19) { Default::default() } else { [34, 35].map(|id| record(root, 4, base + id).unwrap_or_default()) };
        let banks = [entry, win, combat.to_vec()];
        let available = banks.each_ref().map(|bank| audio::samples(bank).unwrap_or_default().into_iter().filter(|s| s.bytes.len() >= 256).map(|s| (s.set, s.index)).collect());
        let groups = (0..word(table, 28).unwrap_or_default().min(256))
            .map(|group| (0..word(table, 36 + 8 * group).unwrap_or_default().min(64)).filter_map(|i| Take::parse(row(table, group, i)?, &banks, &available, &captions)).collect())
            .collect();
        Self { groups, banks }
    }
    fn take(&self, group: usize, take: usize) -> Option<&Take> {
        let choices = self.groups.get(group)?;
        choices.get(take % choices.len().max(1))
    }
    fn sequence(&self, group: usize, take: usize, tick: usize) -> Option<Clip> {
        self.take(group, take)?.events.iter().filter(|e| e.0 == tick).find_map(|&(_, bank, set, id)| sample(&self.banks[bank], set, id))
    }
    fn selection(cut: Cut, fight: &Fight) -> Option<(usize, usize, usize)> {
        let (seat, clip) = cut.clip(fight)?;
        let n = match cut.shot {
            super::Shot::Entrance(_) => fight.actors[seat].style.entrances.len(),
            _ => fight.actors[seat].style.victories.len(),
        };
        Some((seat, clip.voice?, cut.take / n.max(1)))
    }
    pub fn subtitle<'a>(banks: &'a [Self; 2], cut: Cut, fight: &Fight) -> Option<&'a str> {
        let (seat, group, take) = Self::selection(cut, fight)?;
        let selected = banks[seat].take(group, take)?;
        let first = selected.events.iter().map(|e| e.0).min()?;
        let last = selected.events.iter().map(|e| e.0).max()?;
        if cut.tick < first || cut.tick > last + 105 || cut.holding(fight) {
            return None;
        }
        selected.text.as_deref()
    }
    pub fn cut(banks: &[Self; 2], cut: Cut, fight: &Fight, audio: &mut Audio) {
        if cut.holding(fight) {
            return;
        }
        if cut.tick == 0 {
            audio.voices_off(false)
        }
        if let Some((seat, group, take)) = Self::selection(cut, fight)
            && let Some(line) = banks[seat].sequence(group, take, cut.tick)
        {
            audio.pcm_voice(&line, Some(seat as u8))
        }
    }
    pub fn battle(&self, seat: usize, fight: &Fight, before: (Action, usize), audio: &mut Audio) {
        let actor = &fight.actors[seat];
        let start = actor.action != before.0 || actor.frame < before.1;
        let hit = fight.impacts[seat].as_ref().filter(|h| h.age == 0 && !h.guarded && !h.deflected);
        // Reaction choices are reconstructed, unlike the scripted performance cues.
        let variation = fight.time + seat;
        let id = if let Some(h) = hit {
            if actor.life == 0 {
                22
            } else if h.damage >= 25 {
                19 + variation % 3
            } else {
                15 + variation % 4
            }
        } else if start && matches!(actor.action, Action::Strike(_) | Action::Reach(_)) {
            variation % 8
        } else {
            return;
        };
        if let Some(clip) = sample(&self.banks[2], 0, id) {
            audio.pcm_voice(&clip, Some(seat as u8))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn truncated_rows_and_overflowing_offsets_are_silent() {
        let mut b = [0u8; 172];
        b[..4].copy_from_slice(b"vtb\0");
        b[20] = 1;
        b[24] = 40;
        b[28] = 1;
        b[36] = 1;
        assert!(row(&b, 0, 0).is_some());
        for i in 0..b.len() {
            assert!(row(&b[..i], 0, 0).is_none())
        }
        b[24..28].fill(255);
        assert!(row(&b, 0, 0).is_none());
        assert!(row(&b, usize::MAX, 1).is_none());
    }

    #[test]
    #[ignore = "requires OK_SC2"]
    fn us_voice_timing_and_effects() {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let bank = Bank::read(&root, 0);
        assert!(name(&root, 0, 0).is_some());
        assert!(effects(&root).iter().all(Option::is_some));
        let style = kumite_game::soulcalibur2::data::Style::load(&root, 0).unwrap();
        assert_eq!(style.entrances[0].voice, Some(4));
        let ticks: Vec<_> = (0..150).filter(|&i| bank.sequence(4, 0, i).is_some()).collect();
        assert_eq!(ticks, [15, 100]);
        assert!(bank.take(4, 0).unwrap().text.is_some());
        for i in 0..8 {
            assert!(bank.sequence(4, i, 15).is_some())
        }
        assert!(bank.sequence(8, 0, 95).is_some());
        assert!(sample(&bank.banks[2], 0, 0).is_some());
    }
}
