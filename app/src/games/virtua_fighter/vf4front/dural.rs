//! Dural's moving scenery comes from EVOEF_DUR, not the stationary ring.
//! The stage effect uses the original vertex colours without STAGE_LIGHT
//! (black on this stage). Its extra translucent parts follow their groups.
use super::vf4;
use super::{texture, Blend, Model, Path, Renderer, Result, StaticMesh, StaticVertex};
use vf4::fight::Phase;

pub(super) struct Tunnel {
    tunnel: vf4::stage::DuralTunnel,
    parts: Vec<Part>,
    drawn: [[f32; 2]; 4],
}

struct Part {
    group: usize,
    mesh: StaticMesh,
    vertices: Vec<StaticVertex>,
    local_z: Vec<f32>,
}

impl Tunnel {
    pub(super) fn load(r: &Renderer, root: &Path, code: &str) -> Result<Option<Self>> {
        if code != "DUR" {
            return Ok(None);
        }
        let path = root.join("stages/effects/evoef_dur.glb");
        if !kumite_fs::exists(&path) {
            log::warn!("VF4 pack has no Dural tunnel. Convert the disc again for moving scenery.");
            return Ok(None);
        }
        let model = Model::from_glb(&kumite_fs::read(&path)?)?;
        let mut parts = Vec::new();
        for p in &model.parts {
            // efc_dur_stg_move_disp uses groups 0..3 at 0x44d440. Groups
            // 4 and 5 are separate beam anchors, not sections of the tunnel.
            let Some(group @ 0..=3) = p.display else { continue };
            if p.indices.is_empty() {
                continue;
            }
            // Primitives in the GLB share a complete object's vertex array.
            // Upload only the referenced vertices, with both repeats sharing
            // one material, one buffer update and one draw.
            let mut vertices = Vec::new();
            let mut indices = Vec::with_capacity(2 * p.indices.len());
            let mut remap = vec![None; p.vertices.len()];
            for &index in &p.indices {
                let i = index as usize;
                indices.push(*remap[i].get_or_insert_with(|| {
                    let slot = vertices.len() as u32;
                    let v = &p.vertices[i];
                    vertices.push(StaticVertex { pos: v.pos, uv: v.uv, color: p.colors[i], cell: [0.; 4], normal: [0., 0., 0., 16.] });
                    slot
                }));
            }
            let count = vertices.len() as u32;
            for i in 0..indices.len() {
                indices.push(indices[i] + count);
            }
            let local_z = vertices.iter().map(|v| v.pos[2]).collect();
            vertices.extend_from_within(..);
            let mesh = r.dynamic_mesh(&vertices, &indices, texture(r, p));
            let mesh = match p.blend {
                Blend::Add => mesh.blended(1),
                Blend::Blend => mesh.blended(3),
                Blend::Opaque | Blend::Cut => mesh,
            };
            parts.push(Part { group: group as usize, mesh, vertices, local_z });
        }
        Ok(Some(Self { tunnel: Default::default(), parts, drawn: [[f32::NAN; 2]; 4] }))
    }

    pub(super) fn step(&mut self, hp: [i32; 2], phase: Phase) {
        self.tunnel.step(hp, phase);
    }

    pub(super) fn meshes(&mut self, r: &Renderer) -> impl Iterator<Item = &StaticMesh> {
        let offsets = self.tunnel.offsets();
        if offsets != self.drawn {
            for part in &mut self.parts {
                for (copy, offset) in part.vertices.chunks_mut(part.local_z.len()).zip(offsets[part.group]) {
                    for (v, z) in copy.iter_mut().zip(&part.local_z) {
                        v.pos[2] = z + offset;
                    }
                }
                r.update_mesh(&mut part.mesh, &part.vertices);
            }
            self.drawn = offsets;
        }
        self.parts.iter().map(|p| &p.mesh)
    }
}
