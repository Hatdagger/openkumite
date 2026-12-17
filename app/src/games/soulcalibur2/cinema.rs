//! Original US Sofdec movies and the illustrated Arcade epilogues.
//! Timelines use the engine's 60 Hz clock, independent of redraw rate.
use super::Key;
use anyhow::{ensure, Context, Result};
use egui::{pos2, vec2, Align2, Color32, ColorImage, FontId, Rect, TextureHandle, TextureOptions};
use kumite_assets::console::formats::pss;
use ok_soulcalibur2_converter::{archive::sections, audio, texture};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

const PAGE: usize = 360;
const FADE: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Item {
    Movie(usize),
    Story(usize),
}

// The story bank orders Charade, Necrid, Yun and the platform guests
// differently from the fighting roster. The US PS2 disc has Heihachi's art.
fn story_index(slot: usize) -> Option<usize> {
    match slot {
        0..=15 => Some(slot),
        16 => Some(17),
        17 => Some(18),
        18 => Some(16),
        23 => Some(20),
        _ => None,
    }
}

fn u32_at(b: &[u8], at: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(b.get(at..at + 4).context("short story table")?.try_into()?) as usize)
}

fn captions(b: &[u8], index: usize) -> Result<Vec<String>> {
    let count = u32_at(b, 4)?;
    ensure!(u32_at(b, 0)? == 1 && count <= 256 && index < count / 4, "invalid story table");
    let start = 8 + 4 * count;
    let mut out = Vec::new();
    for i in index * 4..index * 4 + 4 {
        let at = start.checked_add(u32_at(b, 8 + i * 4)?).context("story offset")?;
        let bytes = b.get(at..).context("missing story line")?;
        let text = std::str::from_utf8(&bytes[..bytes.iter().position(|&v| v == 0).context("unterminated story line")?])?.trim();
        if !text.is_empty() && !out.last().is_some_and(|s: &String| s == text) {
            out.push(text.to_owned())
        }
    }
    ensure!(!out.is_empty(), "empty story");
    Ok(out)
}

struct Pages {
    images: [ColorImage; 2],
    lines: Vec<String>,
}
impl Pages {
    fn read(b: &[u8], index: usize) -> Result<Self> {
        let parts = sections(b);
        let lines = captions(parts.get(1).context("missing ending text")?, index)?;
        let bank = texture::textures(parts[0])?;
        let picture = |i: usize| -> Result<ColorImage> {
            let tex = bank.get(i).context("missing ending artwork")?;
            ensure!(tex.w > 0 && tex.h > 0 && tex.w <= 1024 && tex.h <= 1024, "invalid ending size");
            Ok(ColorImage::from_rgba_unmultiplied([tex.w as usize, tex.h as usize], &tex.decode()))
        };
        Ok(Self { images: [picture(0)?, picture(1)?], lines })
    }
}

fn soundtrack(bytes: Arc<[u8]>) -> Result<audio::Pcm> {
    let mut stream = pss::Demux::new(bytes.clone());
    let mut adx = Vec::new();
    while let Some(packet) = stream.next_packet().map_err(anyhow::Error::msg)? {
        if packet.stream == 0xc0 {
            ensure!(adx.len() + packet.payload.len() <= 16 * 1024 * 1024, "excessive movie audio");
            adx.extend_from_slice(&bytes[packet.payload]);
        }
    }
    audio::adx(&adx)
}

enum Media {
    Loading,
    Film(Box<pss::Movie>),
    Book(Pages),
}
pub(super) struct Player {
    pub item: Item,
    path: PathBuf,
    next: Option<usize>,
    media: Media,
    tick: usize,
    decoded: usize,
    pixels: Option<ColorImage>,
    texture: Option<TextureHandle>,
    sound: Option<audio::Pcm>,
}
impl Player {
    pub fn new(root: &Path, item: Item) -> Result<Box<Self>> {
        let path = match item {
            Item::Movie(n @ 0..=2) => root.join(format!("movie/{n}.sfd")),
            Item::Movie(_) => anyhow::bail!("--movie expects 0, 1 or 2"),
            Item::Story(slot) => root.join(format!("olk/2-{}.bin", 65 + story_index(slot).context("no individual ending for this fighter")?)),
        };
        kumite_fs::prefetch(std::slice::from_ref(&path));
        Ok(Box::new(Self { item, path, next: None, media: Media::Loading, tick: 0, decoded: 0, pixels: None, texture: None, sound: None }))
    }
    pub fn finale(root: &Path, fighter: usize) -> Result<Box<Self>> {
        let mut out = Self::new(root, Item::Movie(2))?;
        out.next = story_index(fighter).map(|_| fighter);
        Ok(out)
    }
    pub fn next(&self, root: &Path) -> Option<Box<Self>> {
        self.next.and_then(|i| Self::new(root, Item::Story(i)).ok())
    }
    pub fn load(&mut self, with_audio: bool) -> Result<bool> {
        if !matches!(self.media, Media::Loading) || !kumite_fs::ready(std::slice::from_ref(&self.path)) {
            return Ok(false);
        }
        let bytes = kumite_fs::read(&self.path)?;
        self.media = match self.item {
            Item::Story(slot) => Media::Book(Pages::read(&bytes, story_index(slot).context("missing ending")?)?),
            Item::Movie(_) => {
                let bytes: Arc<[u8]> = bytes.into();
                let decoder = pss::Movie::open(bytes.clone()).map_err(anyhow::Error::msg)?;
                let (w, h) = decoder.size();
                ensure!(w > 0 && w <= 1024 && h > 0 && h <= 1024, "invalid movie size");
                if with_audio {
                    self.sound = soundtrack(bytes).map_err(|e| log::warn!("Soulcalibur II movie audio: {e}")).ok();
                }
                Media::Film(Box::new(decoder))
            }
        };
        self.seek(0)?;
        Ok(true)
    }
    pub fn play_sound(&mut self, player: &mut kumite_audio::Audio) {
        if let Some(pcm) = self.sound.take() {
            let track = kumite_assets::sound::Track::plain(&self.path, false);
            player.music_pcm(&track, pcm.rate, pcm.samples.into_iter().map(|s| s as f32 / 32768.).collect());
        }
    }
    pub fn step(&mut self) -> Result<bool> {
        self.seek(self.tick + 1)
    }
    pub fn seek(&mut self, tick: usize) -> Result<bool> {
        match &mut self.media {
            Media::Loading => return Ok(false),
            Media::Book(pages) => {
                if tick / PAGE >= pages.lines.len() {
                    return Ok(true);
                }
                let image = usize::from(tick >= 2 * PAGE);
                if self.decoded != image + 1 {
                    self.pixels = Some(pages.images[image].clone());
                    self.decoded = image + 1;
                }
            }
            Media::Film(video) => {
                let wanted = (tick as f64 * video.fps() / 60.).floor() as usize + 1;
                while self.decoded < wanted {
                    let Some(frame) = video.next_picture() else {
                        if let Some(e) = video.error() {
                            anyhow::bail!("movie decode: {e}")
                        }
                        return Ok(true);
                    };
                    self.decoded += 1;
                    if self.decoded == wanted {
                        self.pixels = Some(ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.to_rgba()));
                    }
                }
            }
        }
        self.tick = tick;
        Ok(false)
    }
    pub fn input(&mut self, key: Key) -> bool {
        match key {
            Key::Back | Key::Start => true,
            Key::Left if matches!(self.media, Media::Book(_)) => self.seek((self.tick / PAGE).saturating_sub(1) * PAGE).unwrap_or(true),
            Key::Right | Key::Button(0..=2) if matches!(self.media, Media::Book(_)) => self.seek((self.tick / PAGE + 1) * PAGE).unwrap_or(true),
            Key::Button(0..=2) => true,
            _ => false,
        }
    }
    pub fn paint(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        p.rect_filled(screen, 0., Color32::BLACK);
        if let Some(pixels) = self.pixels.take() {
            if let Some(t) = &mut self.texture {
                t.set(pixels, TextureOptions::LINEAR)
            } else {
                self.texture = Some(ctx.load_texture("sc2/cinema", pixels, TextureOptions::LINEAR))
            }
        }
        let Some(tex) = &self.texture else {
            p.text(screen.center(), Align2::CENTER_CENTER, "LOADING", FontId::proportional(20.), Color32::WHITE);
            return;
        };
        let aspect = if self.item == Item::Movie(0) { 16. / 9. } else { 4. / 3. };
        let h = screen.height().min(screen.width() / aspect);
        let rect = Rect::from_center_size(screen.center(), vec2(h * aspect, h));
        let tint = if matches!(self.media, Media::Book(_)) {
            let local = self.tick % (2 * PAGE);
            Color32::from_gray((255 * local.min(2 * PAGE - local).min(FADE) / FADE) as u8)
        } else {
            Color32::WHITE
        };
        p.image(tex.id(), rect, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), tint);
        if let Media::Book(book) = &self.media {
            let text = &book.lines[self.tick / PAGE];
            let local = self.tick % PAGE;
            let alpha = (255 * local.min(PAGE - local).min(FADE) / FADE) as u8;
            let size = h * 0.035;
            let loc = pos2(rect.center().x, rect.top() + h * 0.866);
            p.text(loc, Align2::CENTER_CENTER, text, FontId::proportional(size), Color32::from_rgba_unmultiplied(255, 244, 211, alpha));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stories_follow_the_disc_order_and_reject_invalid_offsets() {
        assert_eq!((0..24).filter_map(story_index).count(), 20);
        assert_eq!(story_index(23), Some(20));
        assert_eq!(story_index(18), Some(16));
        assert_eq!(story_index(19), None);
        let mut data = vec![0; 26];
        data[0] = 1;
        data[4] = 4;
        data[24] = b'A';
        assert_eq!(captions(&data, 0).unwrap(), ["A"]);
        assert!(captions(&data[..25], 0).is_err());
        data[8..12].fill(255);
        assert!(captions(&data, 0).is_err());
        assert!(captions(&data, 1).is_err());
    }
    #[test]
    #[ignore = "requires OK_SC2"]
    fn us_ending_art_and_captions_are_present() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for i in 0..24 {
            let Some(mut player) = Player::finale(&root, i)?.next(&root) else {
                assert!((19..=22).contains(&i));
                continue;
            };
            assert!(player.load(false)?);
            assert!(!player.seek(PAGE * 2)?, "missing second picture for {i}");
            assert_eq!(player.decoded, 2);
            assert!(!player.input(Key::Left));
            assert_eq!(player.decoded, 1);
            assert!(player.seek(PAGE * 4)?);
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires OK_SC2"]
    fn us_movies_decode_with_stereo_sound_and_finish() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for (id, count) in [4464, 719, 479].into_iter().enumerate() {
            let mut movie = Player::new(&root, Item::Movie(id))?;
            assert!(movie.load(true)?);
            let sound = movie.sound.take().context("missing movie audio")?;
            assert_eq!((sound.channels, sound.rate), (2, 48000));
            assert!(!movie.seek(60)?);
            assert_eq!(movie.decoded, 30);
            assert!(movie.seek(10000)?);
            assert_eq!(movie.decoded, count);
        }
        Ok(())
    }
}
