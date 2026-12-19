//! Soulcalibur (Dreamcast) fighters on the GPU: a costume's mesh skinned to its rig, its texture pages tiled into one
//! atlas (a tile per page and pixel format the strips read it as).
use anyhow::{ensure, Context, Result};
use kumite_render::{Renderer, SkinVertex, SkinnedModel};
use ok_soulcalibur_dc_converter::{
    fighters::{Costume, NAMES, SLOTS},
    olnk,
    texture::{self, Format, SIDE},
};
use std::path::Path;

/// Which of HUMAN.DAT's four costume slots each fighter group has.
pub(super) fn costumes(root: &Path) -> Result<Vec<[bool; 4]>> {
    let human = kumite_fs::read(&root.join(kumite_game::soulcalibur1::DIR).join("HUMAN.DAT")).context("Missing Soulcalibur HUMAN.DAT")?;
    let entries = olnk::entries(&human)?;
    Ok((0..NAMES.len()).map(|g| std::array::from_fn(|s| entries.get(g * SLOTS + s).is_some_and(|e| !e.is_empty()))).collect())
}

struct Atlas {
    tiles: Vec<(usize, Format)>,
    per_row: usize,
}
impl Atlas {
    fn side(&self) -> usize {
        self.per_row * SIDE
    }
    fn tile(&mut self, key: (usize, Format)) -> usize {
        match self.tiles.iter().position(|t| *t == key) {
            Some(i) => i,
            None => {
                self.tiles.push(key);
                self.tiles.len() - 1
            }
        }
    }
    /// A page's uv placed in its tile. UVs outside the page (wrapped in the game) are clamped to its edge.
    fn uv(&self, tile: usize, uv: [f32; 2]) -> [f32; 2] {
        let (x, y) = (tile % self.per_row, tile / self.per_row);
        let half = 0.5 / SIDE as f32;
        let n = self.per_row as f32;
        [(x as f32 + uv[0].clamp(half, 1. - half)) / n, (y as f32 + uv[1].clamp(half, 1. - half)) / n]
    }
}

pub(super) fn skin(r: &Renderer, c: &Costume) -> Result<SkinnedModel> {
    let mesh = c.model.mesh();
    ensure!(c.model.bones.len() <= kumite_render::MAX_BONES, "Soulcalibur model of {} bones", c.model.bones.len());
    let mut atlas = Atlas { tiles: Vec::new(), per_row: 1 };
    // (opaque strips first: those after `blend_from` are drawn blended)
    let mut prims: Vec<_> = mesh.primitives.iter().map(|(page, state, idx)| (Format::of_state(*state).has_alpha(), *page, *state, idx)).collect();
    prims.sort_by_key(|p| p.0);
    let keys: Vec<_> = prims.iter().map(|&(_, page, state, _)| atlas.tile((page, Format::of_state(state)))).collect();
    atlas.per_row = atlas.tiles.len().max(1).isqrt();
    if atlas.per_row * atlas.per_row < atlas.tiles.len() {
        atlas.per_row += 1;
    }
    atlas.per_row = atlas.per_row.next_power_of_two();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut blend_from = None;
    for ((blend, _, _, idx), tile) in prims.iter().zip(keys) {
        if *blend && blend_from.is_none() {
            blend_from = Some(indices.len());
        }
        // (a vertex per corner: a uv belongs to its tile)
        for &i in idx.iter() {
            let i = i as usize;
            indices.push(vertices.len() as u32);
            vertices.push(SkinVertex { pos: mesh.positions[i], normal: mesh.normals[i], uv: atlas.uv(tile, mesh.uvs[i]), joints: mesh.joints[i], weights: mesh.weights[i], look: [0.; 4] });
        }
    }
    ensure!(!indices.is_empty(), "empty Soulcalibur model");
    let side = atlas.side();
    let mut pixels = vec![0u8; side * side * 4];
    for (n, &(page, format)) in atlas.tiles.iter().enumerate() {
        let Some(raw) = c.pages.get(page) else { continue };
        let rgba = texture::page(raw, format)?;
        let (x, y) = (n % atlas.per_row * SIDE, n / atlas.per_row * SIDE);
        for row in 0..SIDE {
            let at = ((y + row) * side + x) * 4;
            pixels[at..at + SIDE * 4].copy_from_slice(&rgba[row * SIDE * 4..(row + 1) * SIDE * 4]);
        }
    }
    let blend_from = blend_from.unwrap_or(indices.len());
    let texture = r.texture(side as u32, side as u32, &pixels);
    let mut model = r.skinned(&vertices, &indices, blend_from, [indices.len(); 2], texture);
    r.set_shadow(&mut model, &vertices, &indices[..blend_from]);
    Ok(model)
}
