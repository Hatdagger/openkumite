//! Tobal's packets address individual texels and CLUTs. Interpolate UV and
//! color in screen space at the original resolution before host scaling.
use glam::{Vec2, Vec3};
use ok_tobal2_converter::vram::Vram;

pub(super) const W: usize = 512;
pub(super) const H: usize = 480;
pub(super) type Pixel = [u8; 4];
#[derive(Clone, Copy)]
pub(super) struct Page {
    pub page: u16,
    pub clut: u16,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Vertex {
    pub pos: Vec3,
    pub uv: Vec2,
    pub color: Vec3,
}
pub(super) struct Frame {
    pub pixels: Vec<Pixel>,
    z: Vec<f32>,
}
fn expand(c: u32) -> u8 {
    let c = c.min(31) as u8;
    c << 3 | c >> 2
}
// Ordered dither is applied to polygon channels before truncating
// to five bits. Sprites use the palette directly.
const DITHER: [[i32; 4]; 4] = [[-4, 0, -3, 1], [2, -2, 3, -1], [-3, 1, -4, 0], [3, -1, 2, -2]];
fn quantize(channel: i32, offset: i32) -> u8 {
    expand((channel + offset).clamp(0, 255) as u32 >> 3)
}
pub(super) fn shade(word: u16, tint: [u8; 3], offset: i32) -> Pixel {
    let channel = |shift: u32, light: u8| quantize((((i32::from(word) >> shift) & 31) * i32::from(light)) >> 4, offset);
    [channel(0, tint[0]), channel(5, tint[1]), channel(10, tint[2]), 255]
}
impl Frame {
    pub fn new() -> Self {
        Self { pixels: vec![[0, 0, 0, 255]; W * H], z: vec![f32::INFINITY; W * H] }
    }
    pub fn clear_depth(&mut self) {
        self.z.fill(f32::INFINITY)
    }
    pub fn rect(&mut self, [x, y, w, h]: [usize; 4], rgb: [u8; 3]) {
        for row in self.pixels.as_chunks_mut::<W>().0.iter_mut().skip(y).take(h) {
            row[x..x + w].fill([rgb[0], rgb[1], rgb[2], 255])
        }
    }
    pub fn sprite(&mut self, mem: &Vram, page: Page, [dx, dy]: [i32; 2], [u, v]: [u8; 2], [w, h]: [i32; 2], tint: [u8; 3]) {
        for y in dy.max(0)..(dy + h).min(H as i32) {
            for x in dx.max(0)..(dx + w).min(W as i32) {
                let word = mem.texel(page.page, page.clut, u.wrapping_add((x - dx) as u8), v.wrapping_add((y - dy) as u8));
                if word != 0 {
                    self.pixels[y as usize * W + x as usize] = shade(word, tint, 0)
                }
            }
        }
    }
    pub fn triangle(&mut self, mem: &Vram, page: Option<Page>, [a, b, c]: [Vertex; 3]) {
        let lo = a.pos.min(b.pos).min(c.pos).max(Vec3::ZERO);
        let hi = a.pos.max(b.pos).max(c.pos).min(Vec3::new(W as f32, H as f32, f32::MAX));
        let ab = (b.pos - a.pos).truncate();
        let ac = (c.pos - a.pos).truncate();
        let area = ab.perp_dot(ac);
        if area.abs() < 0.5 || lo.x >= hi.x || lo.y >= hi.y {
            return;
        }
        let dx = Vec2::new(ac.y, -ab.y) / area;
        let dy = Vec2::new(-ac.x, ab.x) / area;
        let offset = lo.truncate() - a.pos.truncate();
        let mut row = dx * offset.x + dy * offset.y;
        let bz = b.pos.z - a.pos.z;
        let cz = c.pos.z - a.pos.z;
        for y in lo.y as usize..hi.y as usize {
            let mut uv = row;
            row += dy;
            for x in lo.x as usize..hi.x as usize {
                let Vec2 { x: s, y: t } = uv;
                uv += dx;
                if s < -0.0001 || t < -0.0001 || s + t > 1.0001 {
                    continue;
                }
                let i = W * y + x;
                let z = a.pos.z + bz * s + cz * t;
                if z >= self.z[i] {
                    continue;
                }
                let w = 1. - s - t;
                let color = a.color * w + b.color * s + c.color * t;
                let tint = color.round().to_array().map(|c| c as u8);
                let offset = DITHER[y & 3][x & 3];
                let rgb = if let Some(page) = page {
                    let uv = (a.uv * w + b.uv * s + c.uv * t).round();
                    let word = mem.texel(page.page, page.clut, uv.x as u8, uv.y as u8);
                    if word == 0 {
                        continue;
                    }
                    shade(word, tint, offset)
                } else {
                    let [r, g, b] = tint.map(|c| quantize(i32::from(c), offset));
                    [r, g, b, 255]
                };
                self.z[i] = z;
                self.pixels[i] = rgb;
            }
        }
    }
}

impl Frame {
    pub fn spark(&mut self, mem: &Vram, [dx, dy]: [i32; 2], size: i32, tint: [u8; 3]) {
        for y in dy.max(0)..(dy + size).min(H as i32) {
            for x in dx.max(0)..(dx + size).min(W as i32) {
                let u = ((x - dx) * 16 / size) as u8;
                let v = ((y - dy) * 16 / size + 16) as u8;
                let word = mem.texel(29, 302 * 64 + 55, u, v);
                if word != 0 {
                    let dst = &mut self.pixels[y as usize * W + x as usize];
                    let light = shade(word, tint, 0);
                    for j in 0..3 {
                        dst[j] = dst[j].saturating_add(light[j])
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_zero_is_transparent_and_sprite_clipping_advances_uv() -> anyhow::Result<()> {
        let mut frame = Frame::new();
        let mut mem = Vram::default();
        // A direct-color row with a transparent pixel, red and opaque black.
        mem.upload(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 1, 0, 0, 0, 31, 0, 0, 128])?;
        frame.rect([0, 0, 3, 2], [30; 3]);
        let page = Page { page: 256, clut: 0 };
        frame.sprite(&mem, page, [0, 0], [0, 0], [3, 1], [128; 3]);
        frame.sprite(&mem, page, [-1, 1], [0, 0], [3, 1], [64; 3]);
        assert_eq!(&frame.pixels[..3], &[[30, 30, 30, 255], [255, 0, 0, 255], [0, 0, 0, 255]]);
        assert_eq!(frame.pixels[W], [123, 0, 0, 255]);
        Ok(())
    }

    #[test]
    fn clipped_triangles_keep_the_closest_visible_texel() {
        let mut frame = Frame::new();
        let mem = Vram::default();
        let triangle = |z: f32, color: Vec3| [[-5., -5.], [12., 0.], [0., 12.]].map(|[x, y]| Vertex { pos: Vec3::new(x, y, z), color, uv: Vec2::ZERO });
        frame.triangle(&mem, Some(Page { page: 256, clut: 0 }), triangle(1., Vec3::ONE));
        frame.triangle(&mem, None, triangle(4., Vec3::X * 255.));
        frame.triangle(&mem, None, triangle(6., Vec3::Y * 255.));
        assert_eq!(frame.pixels[W + 1], [255, 0, 0, 255]);
        assert_eq!(frame.pixels[12 * W + 12], [0, 0, 0, 255]);
        frame.clear_depth();
        frame.triangle(&mem, None, triangle(6., Vec3::Y * 255.));
        assert_eq!(frame.pixels[W + 1], [0, 255, 0, 255]);
    }
}
