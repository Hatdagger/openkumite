//! A travelling camera for the guest on foreign stages. Measure the animated
//! silhouette once, including claws, wings and hair beyond the body joints.
use super::{BTreeMap, Br3Model, Fighter, Pose, Vec3};
use crate::Camera;

const FOV: f32 = 40f32.to_radians();
const TOP: f32 = 0.88;
const SIDE: f32 = 0.91;

struct Frame {
    target: Vec3,
    back: Vec3,
    distance: f32,
    width: f32,
    near: f32,
}

impl Frame {
    fn camera_distance(&self, aspect: f32) -> f32 {
        self.distance.max(self.near + self.width / (SIDE * aspect * (FOV * 0.5).tan()))
    }
}

pub(in crate::games::crossover) struct Shots(BTreeMap<u16, Vec<Frame>>);

struct Sample<'a> {
    model: &'a Br3Model,
    pose: &'a Pose,
    origin: Vec3,
}

impl Shots {
    pub(super) fn new(fighter: &Fighter, models: &[Br3Model; 2]) -> Self {
        let mut clips = BTreeMap::new();
        fighter.scene_samples(|id, intro, beast, origin, pose| {
            let (_, frames) = clips.entry(id).or_insert_with(|| (intro, Vec::new()));
            frames.push(Sample { model: &models[usize::from(beast)], origin, pose });
        });
        Self(clips.into_iter().map(|(id, (intro, samples))| (id, track(&samples, intro))).collect())
    }

    pub(in crate::games::crossover) fn frame(&self, cam: &mut Camera, fighter: &Fighter, origin: Vec3, front: Vec3, aspect: f32) {
        let Some(clip) = self.0.get(&fighter.motion()) else { return };
        let frame = &clip[(fighter.motion_frame() as usize).min(clip.len() - 1)];
        let yaw = glam::Quat::from_rotation_y(front.x.atan2(front.z));
        let distance = frame.camera_distance(aspect);
        cam.fov_y = FOV;
        cam.target = origin + yaw * frame.target;
        cam.eye = cam.target + yaw * frame.back * distance;
    }
}

fn track(samples: &[Sample<'_>], intro: bool) -> Vec<Frame> {
    // Reserve the lower part of the viewport for the winner banner.
    let bottom = if intro { 0.86 } else { 0.49 };
    let half = (FOV * 0.5).tan();
    let last = samples.len() - 1;
    let window = |tick: usize| (-18isize..=18).map(move |d| tick.saturating_add_signed(d).min(last));
    let mut frames = Vec::with_capacity(samples.len());
    for (tick, sample) in samples.iter().enumerate() {
        let t = tick as f32 / last.max(1) as f32;
        let ease = t * t * (3. - 2. * t);
        let angle = if intro { 0.65 - 0.85 * ease } else { -0.7 + 1.07 * ease };
        let back = Vec3::new(-angle.sin(), 0.08 - ease * 0.06, angle.cos()).normalize();
        let right = Vec3::Y.cross(back).normalize();
        let up = back.cross(right);
        let hip = window(tick).map(|i| samples[i].pose.slots[1] - samples[i].origin).sum::<Vec3>().with_y(0.) / 37.;
        let mut bounds = Vec3::splat(f32::NEG_INFINITY);
        let mut width = 0.0f32;
        for v in &sample.model.vertices {
            let pos = Vec3::from(v.pos);
            let mut p = Vec3::ZERO;
            for (j, w) in v.joints.into_iter().zip(v.weights) {
                if w > 0. {
                    p += sample.pose.skin[j as usize].transform_point3(pos) * w;
                }
            }
            let delta = p - sample.origin - hip;
            let z = delta.dot(back);
            let y = delta.dot(up);
            // At camera distance D a point has vertical room (D - z) * tan(fov/2).
            bounds = bounds.max(Vec3::new(y + TOP * half * z, -y + bottom * half * z, z));
            width = width.max(delta.dot(right).abs());
        }
        // At the closest fit the projected top and bottom touch both margins.
        let fit = (bounds.x + bounds.y) / ((TOP + bottom) * half);
        let y = bounds.x - TOP * fit * half;
        frames.push(Frame { target: hip + up * y, back, distance: fit.max(if intro { 2.9 } else { 3.35 }), width, near: bounds.z });
    }
    // Look ahead through jumps and changes of form. Account for the smoothed
    // aim point in the clearance calculation so fast motion stays in shot.
    let heights: Vec<_> = frames.iter().map(|f| f.target.y).collect();
    for (tick, frame) in frames.iter_mut().enumerate() {
        let dy = window(tick).map(|i| heights[i]).sum::<f32>() / 37. - heights[tick];
        frame.target.y += dy;
        let depth = dy * frame.back.y;
        frame.near -= depth;
        frame.distance += dy.max(0.) / (bottom * half) + (-dy).max(0.) / (TOP * half) - depth;
    }
    // Limit the dolly speed in both directions without ever moving closer
    // than the fit. A finite lookahead alone can snap before a high flip.
    for i in 1..frames.len() {
        frames[i].distance = frames[i].distance.max(frames[i - 1].distance - 0.022);
    }
    for i in (0..last).rev() {
        frames[i].distance = frames[i].distance.max(frames[i + 1].distance - 0.022);
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::crossover::br3::{body_slots, load_audio, load_models, samples, skeleton};
    use anyhow::{Context, Result};

    #[test]
    #[ignore = "needs a converted BR3 pack under OPENKUMITE_ASSETS"]
    fn every_costume_fits_the_entrance_and_winner_shots() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var("OPENKUMITE_ASSETS")?).join("packs/br3");
        for code in ["ALI", "BAK", "BUS", "GAD", "JEN", "LON", "MAR", "RON", "SHU", "STU", "ULI", "YUG", "MBA", "URA"] {
            for costume in 1..=3 {
                let (_, _, models) = load_models(&root, &format!("{code}:{costume}"))?;
                let bones = models.each_ref().map(skeleton);
                let slots = [body_slots(&bones[0])?, body_slots(&bones[1])?];
                let fighter = Fighter::load(code, bones, |beast, id| samples(&models[usize::from(beast)], &slots[usize::from(beast)], beast, id))?;
                if costume == 1 {
                    let audio = load_audio(&root, code, &fighter).context("missing scene audio")?;
                    for entry in fighter.voice_entries() {
                        assert!(audio.voices.get(&entry).is_some_and(|pcm| !pcm.is_empty()), "{code} voice {entry}");
                    }
                }
                let shots = Shots::new(&fighter, &models);
                assert_eq!(shots.0.len(), 5);
                let mut ticks = BTreeMap::new();
                fighter.scene_samples(|id, intro, beast, origin, pose| {
                    let tick = ticks.entry(id).or_insert(0usize);
                    let frame = &shots.0[&id][*tick];
                    let aspect = 16. / 9.;
                    let cam = Camera::new(frame.target + frame.back * frame.camera_distance(aspect), frame.target, FOV);
                    let vp = cam.projection(aspect) * cam.view();
                    for v in &models[usize::from(beast)].vertices {
                        let p = Vec3::from(v.pos).extend(1.);
                        let vertex = v.joints.into_iter().zip(v.weights).filter(|(_, w)| *w > 0.).map(|(j, w)| (pose.skin[j as usize] * p).truncate() * w).sum::<Vec3>();
                        let screen = vp.project_point3(vertex - origin);
                        let bottom = if intro { -0.87 } else { -0.50 };
                        assert!(screen.x.abs() < 0.92 && (bottom..0.89).contains(&screen.y), "{code}:{costume} motion {id} frame {tick} at {screen:?}");
                    }
                    *tick += 1;
                });
            }
        }
        Ok(())
    }
}
