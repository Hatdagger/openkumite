//! Native BR3 attacks can draw the same model several times with different
//! animated parts. Keep immutable geometry and textures per fight and rebuild
//! the triangles from the displayed sample, including during KO replay.
use super::{change::Sheet, skeleton, Blend, Br3Model, Fighter, Mat4, Path, Renderer, Result, Vec3};
use kumite_game::crossover::br3::{AttackEffect, Bone};
use kumite_render::{StaticVertex, Texture};
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf, sync::Arc};

struct Model {
    data: Br3Model,
    bones: Vec<Bone>,
    textures: Vec<Arc<Texture>>,
    white: Arc<Texture>,
}

impl Model {
    fn load(renderer: &Renderer, path: &Path) -> Result<Self> {
        let data = Br3Model::from_glb(&kumite_fs::read(path)?).map_err(anyhow::Error::msg)?;
        anyhow::ensure!(data.skins.len() == 1, "unexpected BR3 effect skin");
        let bones = skeleton(&data);
        let textures = data.images.iter().map(|im| renderer.texture_smooth_clamped(im.width, im.height, &im.rgba)).collect();
        Ok(Self { data, bones, textures, white: renderer.texture(1, 1, &[255; 4]) })
    }

    fn submit(&self, effect: &AttackEffect, at: Vec3, sheets: &mut Vec<Sheet>) {
        let world = Mat4::from_translation(at);
        let mut skin = vec![world; self.bones.len()];
        for (index, m) in effect.matrices.iter().enumerate().take(skin.len().saturating_sub(1)) {
            skin[index + 1] = world * *m * self.bones[index + 1].inverse_bind;
        }
        for draw in &self.data.draws {
            let mut vertices = Vec::with_capacity(draw.count as usize);
            for tri in self.data.indices[draw.first as usize..(draw.first + draw.count) as usize].as_chunks::<3>().0 {
                let a = &self.data.vertices[tri[0] as usize];
                let part = a.joints[0].saturating_sub(1);
                if effect.part.is_some_and(|p| p != part) || effect.hidden.get(part as usize) == Some(&true) {
                    continue;
                }
                for &index in tri {
                    let v = &self.data.vertices[index as usize];
                    let pos: Vec3 = v.joints.iter().zip(v.weights).filter(|(_, w)| *w > 0.).map(|(&j, w)| skin[j as usize].transform_point3(v.pos.into()) * w).sum();
                    let mut color = v.color;
                    color[3] *= effect.alpha;
                    vertices.push(StaticVertex { pos: pos.to_array(), uv: v.uv, color, cell: [0.; 4], normal: [0.; 4] });
                }
            }
            if vertices.is_empty() {
                continue;
            }
            let tex = draw.image.and_then(|i| self.textures.get(i)).unwrap_or(&self.white).clone();
            if effect.additive || draw.blend == Blend::Add {
                sheets.push((tex, vec![], vertices, vec![]));
            } else {
                sheets.push((tex, vertices, vec![], vec![]));
            }
        }
    }
}

type Cache = BTreeMap<([u8; 3], u16), Option<Model>>;
pub(in crate::games::crossover) struct Attacks {
    dir: PathBuf,
    loaded: RefCell<Cache>,
}
impl Attacks {
    pub(super) fn new(root: &Path) -> Self {
        Self { dir: root.join("models/CHR"), loaded: RefCell::default() }
    }

    pub(in crate::games::crossover) fn draw(&self, r: &Renderer, f: &Fighter, at: Vec3, sheets: &mut Vec<Sheet>) {
        for effect in f.attack_effects() {
            let mut loaded = self.loaded.borrow_mut();
            let model = loaded.entry((effect.set, effect.id)).or_insert_with(|| {
                let key = std::str::from_utf8(&effect.set).ok()?;
                let path = self.dir.join(key).join(format!("{}.glb", effect.id));
                Model::load(r, &path).map_err(|e| log::warn!("BR3 move effect {} unavailable: {e:#}", path.display())).ok()
            });
            if let Some(m) = model {
                m.submit(effect, at, sheets);
            }
        }
    }
}
