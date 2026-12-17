//! Some US stage packets are effects drawn over the solid architecture.
//! Texture IDs are local to each stage. Variants can reuse the same flame
//! sheet at a different index, including the bridge with shared scenery.
use kumite_render::Surface;

/// (stage, fire, glow) in the original texture table.
const TORCHES: &[(usize, usize, usize)] = &[
    (76, 70, 71),
    (90, 96, 97),
    (246, 46, 47),
    (253, 42, 43),
    (260, 50, 51),
    (267, 44, 43),
    (274, 43, 44),
    (281, 37, 38),
    (288, 40, 41),
    (295, 38, 39),
    (302, 40, 41),
    (309, 36, 37),
    (328, 31, 29),
    (335, 29, 30),
    (342, 33, 31),
    (349, 34, 31),
    (356, 28, 27),
    (363, 26, 25),
    (370, 31, 32),
    (377, 31, 32),
    (384, 31, 32),
    (398, 17, 18),
];

// These diffuse packets have a second pass over the same triangles.
// Low alpha on the blue tiles, castle ironwork, pillars and horse
// reliefs controls the highlight, not the visibility of the surface.
pub(super) fn architecture(stage: usize, texture: Option<usize>) -> bool {
    matches!((stage, texture), (76, Some(35 | 45 | 50)) | (90, Some(68)) | (104, Some(60)) | (342, Some(25)) | (349, Some(24)))
}

// These scenery packets are the backdrops beyond the local fog volume.
// Applying the short-range floor fog to them would erase the entire sky.
pub(super) fn backdrop(stage: usize, texture: Option<usize>) -> bool {
    matches!((stage, texture), (160, Some(0 | 2..=6)) | (309, Some(0..=22 | 31..=37)))
}

pub(super) fn layer(stage: usize, texture: Option<usize>, material: u8) -> Option<(Surface, [f32; 4])> {
    let id = texture?;
    let glow = (Surface::Additive, [1., 1., 1., 0.62]);
    let fire = (Surface::Additive, [8., 4., 2., 1.16]);
    // The green-fire variant uses the lit packet format.
    let pass = if stage == 281 { 3 } else { 1 };
    if material == pass {
        if let Some(&(_, sheet, light)) = TORCHES.iter().find(|&&(s, _, _)| s == stage) {
            if id == sheet {
                return Some(fire);
            }
            if id == light {
                return Some(glow);
            }
        }
        if matches!((stage, id), (48, 84) | (194, 79) | (201, 85)) {
            return Some(fire);
        }
    }
    let translucent = (Surface::Translucent, [1., 1., 1., 1.]);
    match (material, stage, id) {
        // Coloured light across the paving and mist along the battlements.
        (1, 76, 67) => Some(glow),
        (3, 76, 69 | 72) => Some(translucent),
        // Clouds behind the temple and dust in the light shafts.
        (1, 90, 89..=91) | (3, 90, 88) => Some(translucent),
        (1, 90, 98 | 99) | (3, 281, 39) => Some(glow),
        // Soft light above the dungeon arch.
        (3, 328 | 335 | 342 | 370 | 377 | 384, 14) | (3, 349, 17) => Some(glow),
        // Water below the dungeon walkways.
        (1, 328 | 335, 28) | (1, 342 | 370 | 377 | 384, 30) | (1, 349, 32) | (1, 356, 26) | (1, 363, 24) | (1, 398, 16) => Some(translucent),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flames_and_glow_use_distinct_draws_even_when_slots_swap() {
        for &(stage, sheet, glow) in TORCHES {
            let pass = if stage == 281 { 3 } else { 1 };
            assert!(matches!(layer(stage, Some(sheet), pass), Some((Surface::Additive, [8., 4., 2., _]))));
            assert!(matches!(layer(stage, Some(glow), pass), Some((Surface::Additive, [1., 1., _, _]))));
            assert!(layer(stage, Some(sheet), 4 - pass).is_none());
        }
        assert!(layer(20, Some(30), 1).is_none());
        assert!(matches!(layer(76, Some(69), 3), Some((Surface::Translucent, _))));
    }
}
