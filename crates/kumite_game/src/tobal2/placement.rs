//! Convert the local targets of an action to stage coordinates before
//! blending and joint solving. All distances remain in disc units.
use super::action::Pose;

/// Which point stays fixed when the fighter turns.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// Preserve the movement authored into the clip.
    Origin,
    /// Place the animated root exactly at the supplied point.
    Root,
}

// Both endpoints of a quadrant occur twice. The descending quarter reads
// index 1023 first, not index 1024. Conventional cos/sin would change reach.
fn sine(yaw: i32) -> i32 {
    let step = yaw & 1023;
    let value = kumite_sim::ball::sin12(if yaw & 1024 == 0 { step } else { 1023 - step });
    if yaw & 2048 == 0 {
        value
    } else {
        -value
    }
}

impl Pose<'_> {
    /// Project the root and any limb targets, in their original order.
    /// One turn is 4096 units. Each signed product is shifted separately
    /// before addition, even when centering on the animated root.
    pub fn stage_targets(&self, at: [i32; 3], yaw: i16, anchor: Anchor) -> impl ExactSizeIterator<Item = [i32; 3]> + '_ {
        let s = sine(i32::from(yaw));
        let c = sine(i32::from(yaw) + 1024);
        let rotate = move |p: [i16; 3]| {
            let [x, y, z] = p.map(i32::from);
            [((x * c) >> 12) + ((z * s) >> 12), y, ((z * c) >> 12) - ((x * s) >> 12)]
        };
        let offset = match anchor {
            Anchor::Origin => [0; 3],
            Anchor::Root => self.positions.first().copied().map(rotate).unwrap_or_default(),
        };
        self.positions.iter().copied().map(rotate).map(move |p| std::array::from_fn(|i| at[i].wrapping_sub(offset[i]).wrapping_add(p[i])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn all_facing_angles_match_the_disc() {
        let mut bytes = Sha256::new();
        for angle in 0..4096 {
            for v in [sine(angle), sine(angle + 1024)] {
                bytes.update((v as i16).to_le_bytes());
            }
        }
        assert_eq!(format!("{:x}", bytes.finalize()), "b106234165685d79392c926192d1b2f9e30125307abde6040747e401a35d0e87");
    }

    #[test]
    fn centering_subtracts_the_rotated_root_after_rounding() {
        let pose = Pose { positions: &[[1, -8, -1], [2, 9, -2]], angles: &[], auxiliary: &[] };
        let at = [0, 3, -1];
        let mut free = pose.stage_targets(at, 512, Anchor::Origin);
        assert_eq!(free.next(), Some([-1, -5, -2]));
        assert_eq!(free.next(), Some([-1, 12, -4]));
        let mut fixed = pose.stage_targets(at, 512, Anchor::Root);
        assert_eq!(fixed.next(), Some(at));
        assert_eq!(fixed.next(), Some([0, 20, -3]));
        assert_eq!(fixed.next(), None);
        assert!(pose.stage_targets(at, -1024, Anchor::Origin).eq(pose.stage_targets(at, 3072, Anchor::Origin)));
    }
}
