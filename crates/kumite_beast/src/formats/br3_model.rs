//! A model of the PS2 game (engine addition, converted by `ok_br3_converter` into glb): geometry, its
//! textures with their filter, the PS2 material modes, every skin of the file and the animation clips.
//!
//! State: static data (not serialised)
//!
//! The converter writes skinned fighters (one skin, ~130 joints), and stage scenes whose static parts are placed by
//! their nodes and whose animated props are skinned meshes, each with a skin of its own. One joint palette serves the
//! whole model: slot 0 is the identity (static vertices, baked into their node's place), then each skin's joints from
//! its `base` on. Materials: `alphaMode` MASK (alpha under ½ not drawn) or BLEND, the converter's
//! `extras.br3_blend = "additive"` (added), `KHR_materials_unlit`, the sampler's magnification filter (nearest or
//! linear: the PS2's TEX1). Coordinates are the converter's: metres, +Y up, a fighter facing +Z.

use super::gltf_model::{Channel, Clip, Image, Node, Track, Vertex, globals_from_locals, sample_index};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;

/// The most joints a model's palette may have (`render::ps2::MAX_JOINTS`).
pub const MAX_PALETTE: usize = 192;

/// How a draw goes over what is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    Opaque,
    /// alpha under ½ not drawn
    Mask,
    /// alpha blended, no depth write
    Alpha,
    /// added, no depth write
    Add,
    /// taken away from what is behind it (the GS's (0 - Cs) x alpha + Cd), no depth write
    Sub,
}

/// A run of triangles with one material.
#[derive(Clone, Copy, Debug)]
pub struct Draw {
    pub first: u32,
    pub count: u32,
    /// index into `Br3Model::images`; None: white
    pub image: Option<usize>,
    pub blend: Blend,
    /// sampled nearest (else bilinear)
    pub nearest: bool,
    pub unlit: bool,
}

/// A skin: its joints (node indices), their inverse bind matrices, its first palette slot.
#[derive(Clone, Debug)]
pub struct Skin {
    pub joints: Vec<usize>,
    pub inverse_bind: Vec<Mat4>,
    pub base: usize,
}

pub struct Br3Model {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// opaque and masked draws first, then the blended and added ones (file order within each)
    pub draws: Vec<Draw>,
    pub images: Vec<Image>,
    pub nodes: Vec<Node>,
    pub skins: Vec<Skin>,
    pub clips: HashMap<String, Clip>,
    /// the clips' names in file order
    pub clip_names: Vec<String>,
    /// the palette's size: 1 + every skin's joints
    pub palette: usize,
}

impl Br3Model {
    pub fn from_glb(bytes: &[u8]) -> Result<Br3Model, String> {
        let g = gltf::Gltf::from_slice(bytes).map_err(|e| e.to_string())?;
        let blob = g.blob.as_deref().ok_or("glb without binary chunk")?;
        let get = |_: gltf::Buffer| Some(blob);
        // the converter's additive marker is in the materials' extras (read from the JSON itself)
        let additive: Vec<bool> = {
            let json: serde_json::Value =
                serde_json::from_slice(&g.document.clone().into_json().to_vec().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            json["materials"].as_array().map(|m| m.iter().map(|m| m["extras"]["br3_blend"] == "additive").collect()).unwrap_or_default()
        };

        let mut nodes: Vec<Node> = g
            .nodes()
            .map(|n| {
                let (t, r, s) = n.transform().decomposed();
                Node { name: n.name().unwrap_or("").to_string(), parent: None, t: t.into(), r: Quat::from_array(r), s: s.into() }
            })
            .collect();
        for n in g.nodes() {
            for c in n.children() {
                nodes[c.index()].parent = Some(n.index());
            }
        }

        let mut images = Vec::new();
        for img in g.images() {
            let data = match img.source() {
                gltf::image::Source::View { view, .. } => blob.get(view.offset()..view.offset() + view.length()).ok_or("image past the buffer")?,
                gltf::image::Source::Uri { .. } => return Err("external image URIs are not supported".into()),
            };
            let im = image::load_from_memory_with_format(data, image::ImageFormat::Png).map_err(|e| e.to_string())?.to_rgba8();
            images.push(Image { name: img.name().unwrap_or("").to_string(), width: im.width(), height: im.height(), rgba: im.into_raw() });
        }

        let mut skins = Vec::new();
        let mut palette = 1;
        for skin in g.skins() {
            let joints: Vec<usize> = skin.joints().map(|n| n.index()).collect();
            let inverse_bind = skin
                .reader(get)
                .read_inverse_bind_matrices()
                .map(|it| it.map(|m| Mat4::from_cols_array_2d(&m)).collect())
                .unwrap_or_else(|| vec![Mat4::IDENTITY; joints.len()]);
            // the palette slots of this skin: after slot 0 and the skins before it
            skins.push(Skin { base: palette, joints, inverse_bind });
            palette += skins.last().map_or(0, |s| s.joints.len());
        }
        if palette > MAX_PALETTE {
            return Err(format!("{palette} joints (at most {MAX_PALETTE})"));
        }

        let rest = rest_globals(&nodes);
        let (mut vertices, mut indices, mut draws) = (Vec::new(), Vec::new(), Vec::new());
        for n in g.nodes() {
            let Some(mesh) = n.mesh() else { continue };
            let skin = n.skin().map(|s| &skins[s.index()]);
            let xf = if skin.is_some() { Mat4::IDENTITY } else { rest[n.index()] };
            for p in mesh.primitives() {
                let r = p.reader(get);
                let Some(pos) = r.read_positions() else { continue };
                let base = vertices.len() as u32;
                let pos: Vec<[f32; 3]> = pos.collect();
                let k = pos.len();
                let nrm: Vec<[f32; 3]> = r.read_normals().map(|i| i.collect()).unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; k]);
                let uv: Vec<[f32; 2]> = r.read_tex_coords(0).map(|i| i.into_f32().collect()).unwrap_or_else(|| vec![[0.0; 2]; k]);
                let col: Vec<[f32; 4]> = r.read_colors(0).map(|i| i.into_rgba_f32().collect()).unwrap_or_else(|| vec![[1.0; 4]; k]);
                let jn: Vec<[u16; 4]> = r.read_joints(0).map(|i| i.into_u16().collect()).unwrap_or_else(|| vec![[0; 4]; k]);
                let wt: Vec<[f32; 4]> = r.read_weights(0).map(|i| i.into_f32().collect()).unwrap_or_else(|| vec![[1.0, 0.0, 0.0, 0.0]; k]);
                if [nrm.len(), uv.len(), col.len(), jn.len(), wt.len()].iter().any(|&l| l != k) {
                    return Err(format!("{}: attributes of different lengths", n.name().unwrap_or("")));
                }
                for i in 0..k {
                    let (joints, weights) = match skin {
                        Some(s) => {
                            let j = jn[i].map(|x| x as usize);
                            if j.iter().any(|&x| x >= s.joints.len()) {
                                return Err(format!("{}: a joint past its skin", n.name().unwrap_or("")));
                            }
                            (j.map(|x| (s.base + x) as u32), wt[i])
                        }
                        None => ([0; 4], [1.0, 0.0, 0.0, 0.0]),
                    };
                    vertices.push(Vertex {
                        pos: xf.transform_point3(Vec3::from(pos[i])).into(),
                        normal: xf.transform_vector3(Vec3::from(nrm[i])).normalize_or_zero().into(),
                        uv: uv[i],
                        color: col[i],
                        joints,
                        weights,
                    });
                }
                let first = indices.len() as u32;
                match r.read_indices() {
                    Some(ix) => {
                        for i in ix.into_u32() {
                            if i as usize >= k {
                                return Err(format!("{}: an index past its vertices", n.name().unwrap_or("")));
                            }
                            indices.push(i + base);
                        }
                    }
                    None => indices.extend(base..base + k as u32),
                }
                let mat = p.material();
                let tex = mat.pbr_metallic_roughness().base_color_texture().map(|t| t.texture());
                let blend = if mat.index().and_then(|m| additive.get(m)).copied().unwrap_or(false) {
                    Blend::Add
                } else {
                    match mat.alpha_mode() {
                        gltf::material::AlphaMode::Opaque => Blend::Opaque,
                        gltf::material::AlphaMode::Mask => Blend::Mask,
                        gltf::material::AlphaMode::Blend => Blend::Alpha,
                    }
                };
                draws.push(Draw {
                    first,
                    count: indices.len() as u32 - first,
                    image: tex.as_ref().map(|t| t.source().index()),
                    blend,
                    nearest: tex.as_ref().is_some_and(|t| t.sampler().mag_filter() == Some(gltf::texture::MagFilter::Nearest)),
                    unlit: mat.unlit(),
                });
            }
        }
        draws.sort_by_key(|d| matches!(d.blend, Blend::Alpha | Blend::Add | Blend::Sub));

        let mut clips = HashMap::new();
        let mut clip_names = Vec::new();
        for a in g.animations() {
            let mut channels = Vec::new();
            let mut duration = 0.0f32;
            for ch in a.channels() {
                let r = ch.reader(get);
                let Some(times) = r.read_inputs() else { continue };
                let times: Vec<f32> = times.collect();
                duration = duration.max(*times.last().unwrap_or(&0.0));
                use gltf::animation::util::ReadOutputs;
                let track = match r.read_outputs() {
                    Some(ReadOutputs::Translations(v)) => Track::T(v.map(Vec3::from).collect()),
                    Some(ReadOutputs::Rotations(v)) => Track::R(v.into_f32().map(Quat::from_array).collect()),
                    Some(ReadOutputs::Scales(v)) => Track::S(v.map(Vec3::from).collect()),
                    _ => continue,
                };
                channels.push(Channel { node: ch.target().node().index(), times, track });
            }
            let name = a.name().unwrap_or("").to_string();
            clip_names.push(name.clone());
            clips.insert(name, Clip { duration, channels });
        }
        Ok(Br3Model { vertices, indices, draws, images, nodes, skins, clips, clip_names, palette })
    }

    /// The joint palette with `clips` applied over the rest pose, each at its time in seconds (looped over its
    /// duration): slot 0 the identity, then every skin's joints (`global × inverse bind`).
    pub fn pose(&self, clips: &[(&Clip, f32)]) -> Vec<Mat4> {
        let mut trs: Vec<(Vec3, Quat, Vec3)> = self.nodes.iter().map(|n| (n.t, n.r, n.s)).collect();
        for (clip, t) in clips {
            let t = if clip.duration > 0.0 { t.rem_euclid(clip.duration) } else { 0.0 };
            for ch in &clip.channels {
                let Some(n) = trs.get_mut(ch.node) else { continue };
                let (a, b, f) = sample_index(&ch.times, t);
                match &ch.track {
                    Track::T(v) if b < v.len() => n.0 = v[a].lerp(v[b], f),
                    Track::R(v) if b < v.len() => n.1 = v[a].slerp(v[b], f).normalize(),
                    Track::S(v) if b < v.len() => n.2 = v[a].lerp(v[b], f),
                    _ => {}
                }
            }
        }
        let locals: Vec<Mat4> = trs.iter().map(|(t, r, s)| Mat4::from_scale_rotation_translation(*s, *r, *t)).collect();
        let globals = globals_from_locals(&self.nodes, &locals);
        let mut out = vec![Mat4::IDENTITY; self.palette];
        for s in &self.skins {
            for (k, (&j, ib)) in s.joints.iter().zip(&s.inverse_bind).enumerate() {
                out[s.base + k] = globals.get(j).copied().unwrap_or(Mat4::IDENTITY) * *ib;
            }
        }
        out
    }

    /// The clips whose name starts with `prefix` (the stages' looping props: "ambient:"), in file order.
    pub fn clips_with(&self, prefix: &str) -> Vec<&Clip> {
        self.clip_names.iter().filter(|n| n.starts_with(prefix)).filter_map(|n| self.clips.get(n)).collect()
    }

    /// The model's bounds in its rest pose (static vertices only count for a skinned model: all of them).
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in &self.vertices {
            lo = lo.min(Vec3::from(v.pos));
            hi = hi.max(Vec3::from(v.pos));
        }
        if self.vertices.is_empty() { (Vec3::ZERO, Vec3::ZERO) } else { (lo, hi) }
    }
}

fn rest_globals(nodes: &[Node]) -> Vec<Mat4> {
    let locals: Vec<Mat4> = nodes.iter().map(|n| Mat4::from_scale_rotation_translation(n.s, n.r, n.t)).collect();
    globals_from_locals(nodes, &locals)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every model of a converted install loads (OKB_BR3_DATA = its folder; `cargo test --release -- --ignored`).
    #[test]
    #[ignore = "needs converted data (OKB_BR3_DATA)"]
    fn every_converted_model_loads() {
        let Ok(dir) = std::env::var("OKB_BR3_DATA") else { return };
        fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "glb") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&std::path::Path::new(&dir).join("models"), &mut files);
        assert!(!files.is_empty());
        let mut most = 0;
        for f in &files {
            let m = Br3Model::from_glb(&std::fs::read(f).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()), "{}", f.display());
            assert_eq!(m.pose(&[]).len(), m.palette);
            most = most.max(m.palette);
        }
        eprintln!("{} models, the largest palette {most}", files.len());
    }

    #[test]
    fn not_a_glb() {
        assert!(Br3Model::from_glb(b"nope").is_err());
    }

    #[test]
    fn a_rotation_clip_poses_a_two_joint_skin() {
        let nodes = vec![
            Node { name: "root".into(), parent: None, t: Vec3::ZERO, r: Quat::IDENTITY, s: Vec3::ONE },
            Node { name: "arm".into(), parent: Some(0), t: Vec3::Y, r: Quat::IDENTITY, s: Vec3::ONE },
        ];
        let m = Br3Model {
            vertices: vec![],
            indices: vec![],
            draws: vec![],
            images: vec![],
            nodes,
            skins: vec![Skin { joints: vec![0, 1], inverse_bind: vec![Mat4::IDENTITY, Mat4::from_translation(-Vec3::Y)], base: 1 }],
            clips: HashMap::new(),
            clip_names: vec![],
            palette: 3,
        };
        let rest = m.pose(&[]);
        assert_eq!(rest.len(), 3);
        assert!(rest[2].abs_diff_eq(Mat4::IDENTITY, 1e-6));
        let quarter = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let clip = Clip { duration: 1.0, channels: vec![Channel { node: 0, times: vec![0.0, 1.0], track: Track::R(vec![Quat::IDENTITY, quarter]) }] };
        let p = m.pose(&[(&clip, 0.5)]);
        // the arm's bind-space point (0, 1, 0) turns with the root: half of a quarter turn about Z
        let q = p[2].transform_point3(Vec3::Y);
        let want = Quat::from_rotation_z(std::f32::consts::FRAC_PI_4) * Vec3::Y;
        assert!(q.abs_diff_eq(want, 1e-5), "{q} {want}");
    }
}
