//! Bounded native cloth surface solver for the original d_* mesh panels.
//! Topology comes from converted triangles. This is a PBD reconstruction, not
//! a claim to reproduce the original VU cloth integrator bit-for-bit.
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

pub struct Cloth {
    pub positions: Vec<Vec3>,
    velocity: Vec<Vec3>,
    edges: Vec<(usize, usize, f32)>,
    pins: Vec<bool>,
    last_anchor: Vec3,
    frame: Option<u64>,
}
impl Cloth {
    pub fn new(rest: &[Vec3], triangles: &[[usize; 3]], pins: Vec<bool>) -> Option<Self> {
        if rest.is_empty() || rest.len() > 4096 || pins.len() != rest.len() || !pins.iter().any(|v| *v) || rest.iter().any(|p| !p.is_finite()) {
            return None;
        }
        let mut adjacent = BTreeMap::<(usize, usize), Vec<usize>>::new();
        let mut pairs = BTreeSet::new();
        for &[a, b, c] in triangles {
            if [a, b, c].iter().any(|i| *i >= rest.len()) {
                return None;
            }
            for (x, y, opposite) in [(a, b, c), (b, c, a), (c, a, b)] {
                let edge = (x.min(y), x.max(y));
                pairs.insert(edge);
                adjacent.entry(edge).or_default().push(opposite);
            }
        }
        for neighbours in adjacent.values() {
            if let [a, b] = neighbours.as_slice() {
                pairs.insert(((*a).min(*b), (*a).max(*b)));
            }
        }
        let edges = pairs.into_iter().filter(|(a, b)| a != b).map(|(a, b)| (a, b, rest[a].distance(rest[b]))).collect();
        Some(Self { positions: rest.to_vec(), velocity: vec![Vec3::ZERO; rest.len()], edges, pins, last_anchor: Vec3::ZERO, frame: None })
    }
    pub fn step(&mut self, targets: &[Vec3], spheres: &[(Vec3, f32)], floor: f32, frame: u64) {
        if targets.len() != self.positions.len() || targets.iter().any(|p| !p.is_finite()) || self.frame == Some(frame) {
            return;
        }
        let anchor = targets.iter().zip(&self.pins).filter(|(_, pin)| **pin).map(|(p, _)| *p).sum::<Vec3>() / self.pins.iter().filter(|v| **v).count() as f32;
        if self.frame.is_none_or(|old| frame != old + 1) || anchor.distance_squared(self.last_anchor) > 4.0 {
            self.positions.copy_from_slice(targets);
            self.velocity.fill(Vec3::ZERO);
        }
        self.frame = Some(frame);
        self.last_anchor = anchor;
        let before = self.positions.clone();
        for (i, p) in self.positions.iter_mut().enumerate() {
            if self.pins[i] {
                *p = targets[i];
            } else {
                *p += self.velocity[i] * 0.96 + (targets[i] - *p) * 0.004 - Vec3::Y * f32::from_bits(0x3b443e72);
            }
        }
        for _ in 0..12 {
            for &(a, b, length) in &self.edges {
                let delta = self.positions[b] - self.positions[a];
                let distance = delta.length();
                if distance < 0.000001 {
                    continue;
                }
                let wa = if self.pins[a] { 0.0 } else { 1.0 };
                let wb = if self.pins[b] { 0.0 } else { 1.0 };
                if wa + wb == 0.0 {
                    continue;
                }
                let correction = delta * ((distance - length) / distance / (wa + wb));
                self.positions[a] += correction * wa;
                self.positions[b] -= correction * wb;
            }
            for (i, p) in self.positions.iter_mut().enumerate() {
                if self.pins[i] {
                    *p = targets[i];
                    continue;
                }
                for &(centre, radius) in spheres {
                    let d = *p - centre;
                    if radius > 0.0 && d.length_squared() < radius * radius {
                        *p = centre + d.normalize_or(Vec3::Z) * radius;
                    }
                }
                p.y = p.y.max(floor + 0.005);
            }
        }
        for (i, p) in self.positions.iter().enumerate() {
            self.velocity[i] = (*p - before[i]).clamp_length_max(0.1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned_panel_sways_collides_and_freezes() {
        let rest = [Vec3::new(-0.2, 1.0, 0.0), Vec3::new(0.2, 1.0, 0.0), Vec3::new(-0.2, 0.5, 0.0), Vec3::new(0.2, 0.5, 0.0)];
        let mut cloth = Cloth::new(&rest, &[[0, 1, 2], [1, 3, 2]], vec![true, true, false, false]).unwrap();
        let mut targets = rest;
        for f in 0..600 {
            targets = rest.map(|p| p + Vec3::Z * (f as f32 * 0.04).sin() * 0.1);
            cloth.step(&targets, &[(Vec3::new(0.0, 0.5, 0.0), 0.18)], 0.0, f);
            assert_eq!(cloth.positions[0], targets[0]);
            assert_eq!(cloth.positions[1], targets[1]);
            assert!(cloth.positions.iter().all(|p| p.is_finite() && p.length() < 2.0));
            for (a, b, n) in &cloth.edges {
                assert!(cloth.positions[*a].distance(cloth.positions[*b]) < n * 1.1);
            }
        }
        let before = cloth.positions.clone();
        cloth.step(&targets, &[], 0.0, 599);
        assert_eq!(before, cloth.positions);
        assert!(cloth.positions[2].distance(targets[2]) > 0.001);
    }
}
