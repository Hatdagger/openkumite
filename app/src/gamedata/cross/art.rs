//! Optional selector art from installed packs. Only pages that have been
//! displayed own GPU textures. The cache is dropped on a window handoff.
use egui::{ColorImage, TextureHandle, TextureOptions};
use image::RgbaImage;
use std::{collections::HashMap, path::Path};
#[derive(Default)]
pub(super) struct Art {
    pub preview: Option<Box<crate::crossover::Preview>>,
    /// The two fighters' victory poses behind the portrait boxes (2P), and the picks that could not load.
    pub showcase: Option<Box<crate::crossover::Showcase>>,
    pub failed: Vec<String>,
    cache: HashMap<String, Option<TextureHandle>>,
    versus: Option<Vec<u8>>,
}
fn png(dir: &Path, name: &str) -> Option<RgbaImage> {
    let bytes = kumite_fs::read(&dir.join(name)).ok()?;
    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok().map(|image| image.into_rgba8())
}
fn tim(bytes: &[u8]) -> Option<RgbaImage> {
    let word = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    if word(0)? != 16 {
        return None;
    }
    let indexed = match word(4)? {
        9 => true,
        2 => false,
        _ => return None,
    };
    let pos = if indexed { 8 + usize::from(word(8)?) } else { 8 };
    let w = u32::from(word(pos + 8)?) * if indexed { 2 } else { 1 };
    let h = u32::from(word(pos + 10)?);
    let pixels = w.checked_mul(h)? as usize;
    let data = bytes.get(pos + 12..)?;
    if w == 0 || h == 0 || w > 1024 || h > 1024 || data.len() < pixels * if indexed { 1 } else { 2 } {
        return None;
    }
    let mut rgba = Vec::with_capacity(pixels * 4);
    for (i, &b) in data.iter().take(pixels).enumerate() {
        let c = word(if indexed { 20 + usize::from(b) * 2 } else { pos + 12 + i * 2 })?;
        rgba.extend([0, 5, 10].map(|shift| (((c >> shift) & 31) * 255 / 31) as u8));
        rgba.push(if c == 0 { 0 } else { 255 })
    }
    RgbaImage::from_raw(w, h, rgba)
}
#[derive(serde::Deserialize)]
struct Sprite {
    src: [f32; 4],
    dst: [i32; 4],
    hflip: bool,
    vflip: bool,
}
fn virtua(dir: &Path, code: &str, alt: bool) -> Option<RgbaImage> {
    let code = match code {
        "JAK" => "jac".into(),
        "SHN" => "shu".into(),
        "BOZ" => "lei".into(),
        "BLK" => "van".into(),
        "JDK" => "goh".into(),
        "MUE" => "bra".into(),
        _ => code.to_lowercase(),
    };
    let key = format!("ui/sel_cha/sel_cha_{code}_{}p", if alt { 2 } else { 1 });
    let raw = png(dir, &format!("{key}.png"))?;
    let info: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&dir.join(format!("{key}.json"))).ok()?).ok()?;
    let parts: Vec<Sprite> = serde_json::from_value(info["frames"][0]["sprites"].clone()).ok()?;
    let bounds = |k: usize| {
        let min = parts.iter().map(|p| p.dst[k]).min()?;
        let size = parts.iter().map(|p| p.dst[k + 2]).max()?.checked_sub(min)?;
        (1..=1024).contains(&size).then_some((min, size as u32))
    };
    let (left, w) = bounds(0)?;
    let (top, h) = bounds(1)?;
    let mut canvas = RgbaImage::new(w, h);
    for Sprite { src, dst: [dx, dy, _, _], hflip, vflip } in parts {
        let [x, y, r, b] = src.map(|n| n as i32);
        if x < 0 || y < 0 || r <= x || b <= y || r as u32 > raw.width() || b as u32 > raw.height() {
            return None;
        }
        for j in 0..b - y {
            for i in 0..r - x {
                let pixel = *raw.get_pixel((if hflip { r - 1 - i } else { x + i }) as u32, (if vflip { b - 1 - j } else { y + j }) as u32);
                if pixel[3] > 0 {
                    *canvas.get_pixel_mut_checked(dx.checked_sub(left)?.checked_add(i)? as u32, dy.checked_sub(top)?.checked_add(j)? as u32)? = pixel;
                }
            }
        }
    }
    Some(canvas)
}
// VERSUS.TI packs faces in the game's character order. The converted
// manifest can be sorted differently, so match the selected fighter code.
fn br3_face(code: &str) -> Option<usize> {
    const FACES: [&str; 14] = ["YUG", "ALI", "LON", "MAR", "SHU", "BUS", "JEN", "BAK", "ULI", "GAD", "MBA", "RON", "STU", "URA"];
    FACES.iter().position(|&c| c == code).map(|i| i + 7)
}
impl Art {
    fn fighter(&mut self, root: &Path, key: &str, index: usize, alt: bool) -> Option<RgbaImage> {
        let mut fields = key.split(':');
        let id = fields.next()?;
        let code = fields.next()?;
        let base = root.join("packs").join(id);
        let dir = base.join("assets");
        match id {
            "tobal2" => crate::games::tobal2::frame::portrait(&base, code.parse().ok()?, fields.next() == Some("2")).ok(),
            "t3" => {
                let f = format!("pictures/portraits/{index:02}.png");
                png(&dir, &f).or_else(|| png(root, &f))
            }
            "ttt" => {
                let n = [174, 164, 166, 161, 181, 170, 154, 167, 151, 157, 158, 162, 149, 153, 172, 169, 156, 176, 146, 160, 171, 155, 175, 168, 180, 165, 143, 152, 163, 150, 159, 148, 147, 179]
                    .get(code.parse::<usize>().ok()?)?;
                png(&dir, &format!("pictures/{n}_000.png"))
            }
            "t4" => {
                let index = if crate::save::unlock_all_characters() {
                    index
                } else {
                    let manifest: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&base.join("manifest.json")).ok()?).ok()?;
                    manifest["fighters"].as_array()?.iter().position(|f| f["name"] == code)?
                };
                png(&dir, &format!("t4/front/portraits_{index:02}.png"))
            }
            "vf4" => virtua(&dir, code, alt).or_else(|| virtua(&dir, code, false)),
            "doa2" => {
                let n = [5, 13, 0, 1, 2, 3, 4, 6, 7, 8, 9, 12, 17, 24].get(index)?;
                png(&dir, &format!("hud/chr{n}_8_9.png"))
            }
            "br1" => {
                let n = match code {
                    "MIT" => 4,
                    "FOX" => 3,
                    "GRE" => 7,
                    "URI" => 10,
                    _ => return None,
                };
                tim(&kumite_fs::read(&base.join(format!("pictures/ART0/ART0{n:02}.TIM"))).ok()?)
            }
            "br2" => tim(&kumite_fs::read(&base.join(format!("engine/cmn/SB{index:02X}.DAT"))).ok()?),
            "br3" => {
                let n = br3_face(code)?;
                if self.versus.is_none() {
                    self.versus = Some(kumite_fs::read(&base.join("game/image00/ISSHIKI/VERSUS.TI")).ok()?)
                }
                let im = kumite_assets::console::formats::br3_ti::decode(self.versus.as_ref()?, n)?;
                RgbaImage::from_raw(im.width, im.height, im.rgba)
            }
            _ => None,
        }
    }
    pub fn load(&mut self, ctx: &egui::Context, root: &Path, key: &str, slot: Option<(usize, bool)>) -> Option<TextureHandle> {
        let alt = slot.is_some_and(|(_, v)| v) && key.starts_with("vf4:");
        let id = if alt { format!("{key}+") } else { key.into() };
        if let Some(img) = self.cache.get(&id) {
            return img.clone();
        }
        let image = if let Some((i, _)) = slot {
            self.fighter(root, key, i, alt)
        } else if let Some(id) = key.strip_prefix("tobal2:") {
            crate::games::tobal2::frame::arena_card(&root.join("packs/tobal2"), id.parse().ok()?).ok()
        } else if let Some(code) = key.strip_prefix("vf4:") {
            let file = if let Some(old) = code.strip_suffix("_OLD") {
                format!("old_{}", if old == "GDN" { "han".into() } else { old.to_lowercase() })
            } else if code.starts_with("TRA") {
                "tra".into()
            } else if code.starts_with("VF1_") {
                "vf1".into()
            } else {
                code.to_lowercase()
            };
            png(root, &format!("packs/vf4/assets/ui/scroll/_sel_st_bak_{file}.png"))
        } else if let Some(num) = key.strip_prefix("t4:").and_then(|n| n.parse::<usize>().ok()).and_then(|n| n.checked_sub(200)) {
            png(root, &format!("packs/t4/assets/pictures/t4/select_{num:02}_0.png"))
        } else {
            None
        };
        let texture = image.map(|img| ctx.load_texture(&id, ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()), TextureOptions::LINEAR));
        self.cache.insert(id, texture.clone());
        texture
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn br3_faces_follow_fighter_codes() {
        for (code, slot) in [("URA", 20), ("SHU", 11), ("RON", 18), ("MBA", 17)] {
            assert_eq!(super::br3_face(code), Some(slot));
        }
        assert_eq!(super::br3_face("???"), None);
    }
}
