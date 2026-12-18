//! Hash simulation state using the same widths on wasm and native.
use super::Fight;
use std::hash::{Hash, Hasher};
struct Digest(u64);
impl Hasher for Digest {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
    fn write_usize(&mut self, x: usize) {
        self.write_u64(x as u64);
    }
    fn write_isize(&mut self, x: isize) {
        self.write_i64(x as i64);
    }
}
impl Fight {
    pub fn checksum(&self, seed: u64) -> u64 {
        let mut h = Digest(seed);
        (self.time, self.freeze, self.result, self.wins, self.target_wins, self.round, self.finished, self.ring_out, self.shoe_contact).hash(&mut h);
        self.right.to_array().map(f32::to_bits).hash(&mut h);
        self.pair.as_ref().map(super::grapple::Pair::hash_fields).hash(&mut h);
        for p in &self.actors {
            (p.slot, p.style.owner, p.action, p.frame, p.life, p.landed, &p.input, p.follow, p.stance_follow, p.queue).hash(&mut h);
            (p.position.to_array().map(f32::to_bits), p.elevation.to_bits(), p.yaw.to_bits(), p.fall_distance.to_bits()).hash(&mut h);
            p.travel.hash(&mut h);
            p.response.hash_fields().hash(&mut h);
            for style in &p.other_styles {
                style.owner.hash(&mut h);
            }
        }
        h.finish()
    }
}
