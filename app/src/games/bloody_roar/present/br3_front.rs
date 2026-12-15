//! The PS2 game's ported front end on screen (engine addition): the frame's draw list of `fight::br3` (`Draw2d`) as
//! the engine's 2D quads, its textures decoded from the sets' `.ti` files once and kept.
//!
//! State: presentation (reads the state, never writes it; its texture cache is the GPU's copy)
//!
//! The GS's coordinates of a draw become the 640 × 224 field the game shows (x − 0x6c0; y − 0x790 for a halved
//! primitive, y − 0x720 otherwise), the field fitted to the window at 4:3 (each field line two of the frame's), the
//! colour divided by 0x80 (the GS's 1.0); drawn back to front by depth (the game's depth test).
//!
//! The frame's models (`Draw3d`) go through the PS2 model pipeline: each model part made once into a mesh whose
//! vertices are skinned to the game's matrix they use (one joint each), the game's live matrices its joint palette
//! every frame, the game's view × projection (to the GS's screen) turned into the window's clip space over the same
//! 4:3 picture as the 2D (its depth from the projection's Z range, the near end first).

use crate::games::bloody_roar::fight::br3::draw::TexRef;
use crate::games::bloody_roar::fight::br3::Machine;
use crate::games::bloody_roar::formats::br3_model::{Blend, Br3Model, Draw};
use crate::games::bloody_roar::formats::br3_ti;
use crate::games::bloody_roar::formats::gltf_model::{Image, Vertex};
use crate::games::bloody_roar::render::ps2::{Ps2Instance, Ps2Light, Ps2Model, Ps2Texture, Quad2, QuadBlend, Rect, MAX_JOINTS};
use crate::games::bloody_roar::render::ConsolePass;
use glam::Mat4;
use std::collections::HashMap;

/// The field the game draws (the display's 224 lines of 640).
const FIELD: [f32; 2] = [640.0, 224.0];

#[derive(Default)]
pub struct FrontView {
    textures: HashMap<TexRef, Option<(Ps2Texture, [f32; 2])>>,
    /// the machine's `textures_generation` the cache holds
    generation: u32,
    /// the models' parts on the GPU by (model, part), made once (None: nothing to draw)
    /// (model, part, blend: the low byte 0 alpha tested, 1 added, 2 blended, 3 taken away; 0x100 with FIX << 16 when the
    /// alpha is the form's FIX)
    /// with the game's matrices the part's palette takes, in its joints' order (a part's own palette: a model can have
    /// more matrices than the GPU's palette holds, `MAX_JOINTS`)
    parts: HashMap<(u32, u32, u32), Option<(Ps2Model, Vec<u32>)>>,
    /// the frame's instances (one per part drawn), kept from frame to frame
    instances: Vec<Ps2Instance>,
    /// the movie showing (`fight::br3::movie`): its file, its decoder, the picture shown and its texture
    movie: Option<MovieView>,
}

/// A movie's pictures as the presentation decodes them (`formats::pss`): on demand, up to the one the game's movie
/// state shows.
struct MovieView {
    bytes: std::sync::Arc<[u8]>,
    decoder: crate::games::bloody_roar::formats::pss::Movie,
    /// the pictures decoded so far
    decoded: u32,
    texture: Option<(Ps2Texture, [u32; 2])>,
}

impl FrontView {
    /// The window's 4:3 picture: its top left and its scale (window pixels per field pixel, x and y).
    fn fit(win: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let k = (win[0] / 640.0).min(win[1] / 480.0);
        let (w, h) = (640.0 * k, 480.0 * k);
        ([(win[0] - w) / 2.0, (win[1] - h) / 2.0], [w / FIELD[0], h / FIELD[1] * (224.0 / 240.0)])
    }

    fn texture(&mut self, r: &mut ConsolePass, m: &Machine, t: TexRef) -> Option<usize> {
        let entry = self.textures.entry(t).or_insert_with(|| {
            let bytes = m.ti_copies.get(&t.table)?;
            let im = br3_ti::decode(bytes, t.image as usize)?;
            Some((r.ps2_texture(im.width, im.height, &im.rgba, false), [im.width as f32, im.height as f32]))
        });
        entry.as_ref().map(|_| 0)
    }

    /// A model's part as a mesh: its triangles (from the RAM) with their textures decoded, a joint per vertex (the
    /// game's matrix it uses), the PS2's modulation (0x80 = 1.0) in the vertex colour; draws by texture, alpha
    /// tested (the GS's test the models use), unlit.
    fn part_mesh(m: &Machine, model: u32, set: u32, part: u32, blend: u32) -> Option<(Br3Model, Vec<u32>)> {
        let tris: Vec<_> = m.model_triangles(model).into_iter().filter(|t| t.part == part).collect();
        if tris.is_empty() {
            return None;
        }
        let table = m.ram.r32(set + 0x2c);
        let mut images: Vec<Image> = Vec::new();
        let mut image_of: HashMap<u32, Option<usize>> = HashMap::new();
        let mut by_image: HashMap<Option<usize>, Vec<u32>> = HashMap::new();
        let mut vertices = Vec::with_capacity(tris.len() * 3);
        // the part's own palette: each game matrix it uses, numbered in the order met
        let mut palette: Vec<u32> = Vec::new();
        let mut joint_of = |g: u32| -> u32 {
            match palette.iter().position(|&x| x == g) {
                Some(i) => i as u32,
                None => {
                    palette.push(g);
                    (palette.len() - 1) as u32
                }
            }
        };
        for t in &tris {
            let img = t.tex.and_then(|(tbp, _)| m.set_image_at(set, tbp)).and_then(|i| {
                *image_of.entry(i).or_insert_with(|| {
                    let im = br3_ti::decode(m.ti_copies.get(&table)?, i as usize)?;
                    images.push(Image { name: String::new(), width: im.width, height: im.height, rgba: im.rgba });
                    Some(images.len() - 1)
                })
            });
            let first = vertices.len() as u32;
            for c in 0..3 {
                vertices.push(Vertex {
                    pos: t.pos[c],
                    normal: t.nrm[c],
                    uv: t.uv[c],
                    color: {
                        let mut col = t.rgba[c].map(|x| x as f32 / 128.0);
                        // the form's FIX for the texels' alpha (the GS's C = FIX: As not used)
                        if blend & 0x100 != 0 {
                            col[3] = (blend >> 16 & 0xff) as f32 / 128.0;
                        }
                        col
                    },
                    joints: [joint_of(t.mat[c] as u32), 0, 0, 0],
                    weights: [1.0, 0.0, 0.0, 0.0],
                });
            }
            by_image.entry(img).or_default().extend([first, first + 1, first + 2]);
        }
        let mut indices = Vec::new();
        let mut draws = Vec::new();
        let mut keys: Vec<_> = by_image.keys().copied().collect();
        keys.sort();
        for key in keys {
            let ix = &by_image[&key];
            let blend = match blend & 0xff {
                0 => Blend::Mask,
                1 => Blend::Add,
                3 => Blend::Sub,
                _ => Blend::Alpha,
            };
            draws.push(Draw { first: indices.len() as u32, count: ix.len() as u32, image: key, blend, nearest: false, unlit: true });
            indices.extend_from_slice(ix);
        }
        if palette.len() > MAX_JOINTS {
            log::warn!("br3: model {model:#x} part {part}: {} matrices, past the GPU's palette", palette.len());
        }
        Some((Br3Model { vertices, indices, draws, images, nodes: Vec::new(), skins: Vec::new(), clips: HashMap::new(), clip_names: Vec::new(), palette: 0 }, palette))
    }

    /// The game's view × projection (rows, to the GS's screen: x, y about 2048, Z / W in [z min, z max] the near end
    /// the largest) as the window's clip space over the picture at `o` scaled by `k` (the 2D's mapping).
    fn clip_matrix(m: &Machine, vp: &[[f32; 4]; 4], win: [f32; 2], o: [f32; 2], k: [f32; 2]) -> Mat4 {
        let (zmin, zmax) = m.z_range();
        let game = Mat4::from_cols_array_2d(vp);
        // x: (X / W − 0x6c0)·kx + ox over the window, y: (Y / W − 0x790)·ky + oy (the field's lines), downwards
        let sx = 2.0 * k[0] / win[0];
        let tx = 2.0 * (o[0] - 0x6c0 as f32 * k[0]) / win[0] - 1.0;
        let sy = -2.0 * k[1] / win[1];
        let ty = 1.0 - 2.0 * (o[1] - 0x790 as f32 * k[1]) / win[1];
        let dz = (zmax - zmin).max(1.0);
        let to_window = Mat4::from_cols_array_2d(&[[sx, 0.0, 0.0, 0.0], [0.0, sy, 0.0, 0.0], [0.0, 0.0, -1.0 / dz, 0.0], [tx, ty, zmax / dz, 1.0]]);
        to_window * game
    }

    /// The movie's picture `index` over the window's 4:3 picture (its height the picture's: 448 or 480 lines shown
    /// as the display's), black around; false when the window had no surface texture.
    fn draw_movie(&mut self, r: &mut ConsolePass, bytes: &std::sync::Arc<[u8]>, index: u32, rects: &[Rect]) -> bool {
        if self.movie.as_ref().is_none_or(|v| !std::sync::Arc::ptr_eq(&v.bytes, bytes)) {
            self.movie = crate::games::bloody_roar::formats::pss::Movie::open(bytes.clone()).map_err(|e| log::warn!("br3: movie: {e}")).ok().map(|decoder| MovieView {
                bytes: bytes.clone(),
                decoder,
                decoded: 0,
                texture: None,
            });
        }
        let win = [r.size()[0].max(1) as f32, r.size()[1].max(1) as f32];
        let (o, k) = Self::fit(win);
        let mut quads = Vec::new();
        let mut textures = Vec::new();
        if let Some(v) = self.movie.as_mut() {
            let mut latest = None;
            while v.decoded <= index {
                match v.decoder.next_frame() {
                    Some(px) => {
                        v.decoded += 1;
                        latest = Some(px);
                    }
                    None => break,
                }
            }
            if let Some(px) = latest {
                let (w, h) = v.decoder.size();
                v.texture = Some((r.ps2_texture(w, h, &px, false), [w, h]));
            }
            if let Some((t, [_, h])) = &v.texture {
                // the display's 640 x 480 (240 field lines): the picture's lines two to a field line, centred
                let lines = *h as f32 / 2.0;
                let (x0, y0) = (o[0], o[1] + (240.0 - lines) / 2.0 * k[1]);
                let (x1, y1) = (o[0] + 640.0 * k[0], y0 + lines * k[1]);
                quads.push(Quad2 { xy: [[x0, y0], [x1, y0], [x0, y1], [x1, y1]], uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]], col: [[1.0; 4]; 4], tex: Some(0), blend: QuadBlend::Alpha });
                textures.push(t);
            }
        }
        let clip = [o[0], o[1], o[0] + 640.0 * k[0], o[1] + 240.0 * k[1]];
        r.frame_ps2_quads(&[], &quads, &textures, Some(clip), rects, [0.0, 0.0, 0.0])
    }

    /// One frame of the machine's draws (and `rects` over them); false when the window had no surface texture.
    pub fn draw(&mut self, r: &mut ConsolePass, m: &Machine, rects: &[Rect]) -> bool {
        if let Some((_, bytes, index)) = m.movie_picture() {
            let bytes = bytes.clone();
            return self.draw_movie(r, &bytes, index, rects);
        }
        self.movie = None;
        if self.generation != m.textures_generation {
            self.textures.clear();
            self.parts.clear();
            self.generation = m.textures_generation;
        }
        let win = [r.size()[0].max(1) as f32, r.size()[1].max(1) as f32];
        let (o, k) = Self::fit(win);
        // the models: each drawn part an instance with the game's matrices as its joints
        let mut placed: Vec<((u32, u32, u32), usize)> = Vec::new();
        for d in &m.draws3d {
            let clip = Self::clip_matrix(m, &d.view_projection, win, o, k);
            let n = m.ram.r32(d.model + 0xc);
            for part in 0..n {
                if d.part.is_some_and(|p| p != part) || d.hidden.get(part as usize).copied().unwrap_or(false) {
                    continue;
                }
                use crate::games::bloody_roar::fight::br3::draw::GsBlend;
                let (kind, fix) = match d.gs_blend() {
                    GsBlend::Opaque => (0, None),
                    GsBlend::Add(f) => (1, f),
                    GsBlend::Alpha(f) => (2, f),
                    GsBlend::Sub(f) => (3, f),
                };
                let blend = kind | fix.map_or(0, |f| 0x100 | (f as u32) << 16);
                let key = (d.model, part, blend);
                let mesh = self.parts.entry(key).or_insert_with(|| Self::part_mesh(m, d.model, d.set, part, key.2).map(|(b, pal)| (r.upload_ps2(&b), pal)));
                let Some((_, palette)) = mesh.as_ref() else { continue };
                // the part's palette: the game's matrices it uses
                let joints: Vec<Mat4> = palette.iter().take(MAX_JOINTS).map(|&g| d.matrices.get(g as usize).map(Mat4::from_cols_array_2d).unwrap_or(Mat4::IDENTITY)).collect();
                if placed.len() == self.instances.len() {
                    self.instances.push(r.ps2_instance());
                }
                let mut game = [[0.0f32; 4]; 8];
                game[..7].copy_from_slice(&d.lights);
                // OKB_BR3NOLIGHT: the colours as stored (a check of the lighting)
                let on = if crate::games::bloody_roar::base::env::var("BR3NOLIGHT").is_ok() { 0.0 } else { 1.0 };
                game[7] = [on, crate::games::bloody_roar::fight::br3::draw::LIGHT_SCALE, crate::games::bloody_roar::fight::br3::draw::LIGHT_MAX / 128.0, 0.0];
                let light = Ps2Light { ambient: 1.0, diffuse: 0.0, bright: 1.0, game, ..Ps2Light::default() };
                r.set_ps2_instance(&self.instances[placed.len()], clip, Mat4::IDENTITY, &joints, light);
                placed.push((key, placed.len()));
            }
        }
        let mut used: Vec<TexRef> = Vec::new();
        let mut quads = Vec::with_capacity(m.draws.len());
        // the GS's depth test (greater or equal wins): back to front, equal depths in the frame's order
        let mut order: Vec<&crate::games::bloody_roar::fight::br3::draw::Draw2d> = m.draws.iter().collect();
        order.sort_by_key(|d| d.z);
        for d in order {
            let tex = d.tex.and_then(|t| {
                self.texture(r, m, t)?;
                let i = used.iter().position(|u| *u == t).unwrap_or_else(|| {
                    used.push(t);
                    used.len() - 1
                });
                Some(i)
            });
            let size = d.tex.and_then(|t| self.textures.get(&t)?.as_ref().map(|e| e.1)).unwrap_or([1.0, 1.0]);
            let yoff = if d.halved { 0x790 as f32 } else { 0x720 as f32 };
            let xy = d.xy.map(|p| [o[0] + (p[0] - 0x6c0 as f32) * k[0], o[1] + (p[1] - yoff) * k[1]]);
            let uv = d.uv.map(|p| [p[0] / size[0], p[1] / size[1]]);
            let col = match d.shade {
                Some(s) => s.map(|c| c.map(|x| x as f32 / 128.0)),
                None => [d.rgba.map(|c| c as f32 / 128.0); 4],
            };
            quads.push(Quad2 { xy, uv, col, tex, blend: QuadBlend::Alpha });
        }
        let textures: Vec<&Ps2Texture> = used.iter().filter_map(|t| self.textures.get(t)?.as_ref().map(|e| &e.0)).collect();
        let c = m.clear_colour();
        let clip = [o[0], o[1], o[0] + 640.0 * k[0], o[1] + 240.0 * k[1]];
        let items: Vec<(&Ps2Model, &Ps2Instance)> = placed.iter().filter_map(|(key, i)| Some((&self.parts.get(key)?.as_ref()?.0, &self.instances[*i]))).collect();
        r.frame_ps2_quads(&items, &quads, &textures, Some(clip), rects, [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0])
    }
}
