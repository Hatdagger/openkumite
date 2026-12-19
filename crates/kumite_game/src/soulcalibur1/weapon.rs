//! Where a fighter's weapon pieces are each frame, as the game places them: a motion may place each weapon bone on
//! a slot (a body bone, the root, or an earlier weapon piece) through its items ([`Item`]); a piece the motion
//! leaves alone rests where the fighter wears it (`sc1/mounts.json`, read from the game program at conversion:
//! a sheath on the hips, a shield on the forearm, the blade in a hand). Further bones of a piece (Ivy's whip links)
//! follow their parent at their rest place unless an item moves them.
use super::{rig::to_glam, DIR, HANDS};
use anyhow::{Context, Result};
use glam::{Mat4, Vec3};
use ok_soulcalibur_dc_converter::{
    model::{self, Model},
    motion::{Frame, Item, SLOTS},
};
use serde::Deserialize;
use std::path::Path;

/// A piece's resting place: a slot (see [`Item::slot`]), and a rotation and place relative to it.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Mount {
    pub slot: Option<u8>,
    pub rotation: [i16; 3],
    pub position: [f32; 3],
}

#[derive(Deserialize)]
struct MountsFile {
    groups: Vec<Vec<Mount>>,
}

/// Fighter `group`'s resting places for its weapon's first pieces, from the pack (`None`: an older pack has none).
pub fn mounts(root: &Path, group: usize) -> Option<Vec<Mount>> {
    let read = || -> Result<Vec<Mount>> {
        let raw = kumite_fs::read(&root.join(DIR).join("mounts.json")).context("no sc1/mounts.json")?;
        let file: MountsFile = serde_json::from_slice(&raw)?;
        file.groups.get(group).cloned().context("no mounts for this fighter")
    };
    read().map_err(|e| log::info!("Soulcalibur fighter {group}: weapons held in the hands ({e:#})")).ok()
}

struct Bone {
    parent: Option<usize>,
    /// its rest matrix in its parent's axes (or the model's, for a root)
    rest: Mat4,
    inverse_bind: Mat4,
}

/// A weapon's skeleton and where its fighter wears it.
pub struct Weapon {
    bones: Vec<Bone>,
    mounts: Vec<Mount>,
}

/// A rotation and place as a matrix in a slot's axes (the motions' axis order).
fn local(rotation: [i16; 3], position: [f32; 3]) -> Mat4 {
    let [x, y, z] = rotation;
    Mat4::from_translation(Vec3::from_array(position)) * to_glam(&model::motion_rotation(x, y, z))
}

impl Weapon {
    /// `mounts`: where the fighter wears its pieces (`None`: unknown; each top piece is then held as it is modelled
    /// in a hand, [`HANDS`]).
    pub fn new(m: &Model, mounts: Option<Vec<Mount>>) -> Self {
        let bones = m
            .bones
            .iter()
            .map(|b| {
                let [x, y, z] = b.rotation;
                let at = Vec3::from_array(b.position.map(|p| f32::from(p) / model::UNITS));
                Bone { parent: b.parent, rest: Mat4::from_translation(at) * to_glam(&model::rotation(x, y, z)), inverse_bind: to_glam(&b.world).inverse() }
            })
            .collect();
        let mounts = mounts.unwrap_or_else(|| HANDS.iter().map(|&h| Mount { slot: Some(h as u8 + 2), rotation: [0; 3], position: [0.; 3] }).collect());
        Self { bones, mounts }
    }

    /// The weapon bones' world matrices for a body pose (`body`: the fighter's bone world matrices) and the frame it
    /// was posed from (`None`: a pose from elsewhere, such as a throw: the pieces rest where they are worn).
    pub fn pose(&self, body: &[Mat4], frame: Option<&Frame>) -> Vec<Mat4> {
        let waist = body.first().copied().unwrap_or(Mat4::IDENTITY);
        // slot 1: the root's place, the waist without its own turn; slot 0: the fighter's place on the ground
        let (place, origin) = match frame {
            Some(f) => {
                let [x, y, z] = f.rotations[0];
                let place = waist * to_glam(&model::motion_rotation(x, y, z)).inverse();
                (place, place * Mat4::from_translation(-Vec3::from_array(f.root)))
            }
            None => (waist, waist),
        };
        let items: &[Item] = frame.map_or(&[], |f| &f.items);
        let mut world: Vec<Mat4> = Vec::with_capacity(self.bones.len());
        for (i, b) in self.bones.iter().enumerate() {
            let slot = |s: u8, world: &[Mat4]| -> Option<Mat4> {
                match s {
                    0 => Some(origin),
                    1 => Some(place),
                    s if s < SLOTS => body.get(usize::from(s) - 2).copied(),
                    s => world.get(usize::from(s - SLOTS)).copied(),
                }
            };
            let parent = b.parent.and_then(|p| world.get(p).copied());
            let placed = match items.get(i) {
                Some(it) => match it.slot {
                    Some(s) => slot(s, &world).map(|m| m * local(it.rotation, it.position)),
                    None => parent.map(|m| m * local(it.rotation, it.position)),
                },
                None => None,
            };
            let w = placed.unwrap_or_else(|| match (parent, self.mounts.get(i)) {
                (Some(p), _) => p * b.rest,
                (None, Some(Mount { slot: Some(s), rotation, position })) => slot(*s, &world).map_or(waist * b.rest, |m| m * local(*rotation, *position)),
                // (a piece the fighter does not wear: where its first piece is)
                (None, _) => world.first().copied().unwrap_or(waist) * b.rest,
            });
            world.push(w);
        }
        world
    }

    /// Skinning matrices for [`Weapon::pose`]'s world matrices.
    pub fn skin(&self, world: &[Mat4]) -> Vec<Mat4> {
        world.iter().zip(&self.bones).map(|(w, b)| *w * b.inverse_bind).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_places_its_piece_on_its_slot() {
        let body: Vec<Mat4> = (0..18).map(|b| Mat4::from_translation(Vec3::new(b as f32, 0., 0.))).collect();
        let w = Weapon {
            bones: vec![Bone { parent: None, rest: Mat4::IDENTITY, inverse_bind: Mat4::IDENTITY }, Bone { parent: None, rest: Mat4::IDENTITY, inverse_bind: Mat4::IDENTITY }],
            mounts: vec![Mount { slot: Some(8), rotation: [0; 3], position: [0.; 3] }, Mount { slot: Some(13), rotation: [0; 3], position: [0., 1., 0.] }],
        };
        // no frame: both pieces rest where they are worn (bone 6, and one up from bone 11)
        let rest = w.pose(&body, None);
        assert_eq!(rest[0].w_axis.truncate(), Vec3::new(6., 0., 0.));
        assert_eq!(rest[1].w_axis.truncate(), Vec3::new(11., 1., 0.));
        // a motion moving the first piece to the left hand (slot 12: bone 10)
        let frame = Frame { root: [0.; 3], rotations: [[0; 3]; 18], reach: None, items: vec![Item { slot: Some(12), position: [0., 0., 2.], rotation: [0; 3] }] };
        let moved = w.pose(&body, Some(&frame));
        assert_eq!(moved[0].w_axis.truncate(), Vec3::new(10., 0., 2.));
        assert_eq!(moved[1].w_axis.truncate(), Vec3::new(11., 1., 0.));
    }
}
