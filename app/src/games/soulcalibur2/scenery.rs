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
    matches!((stage, texture), (62, Some(43 | 44)) | (160, Some(0 | 2..=6)) | (309, Some(0..=22 | 31..=37)))
}

pub(super) fn flame_light(id: usize, tick: usize) -> f32 {
    // The alternate platform uses the torch packets in the surrounding hall.
    let id = if id == 316 { 302 } else { id };
    if !TORCHES.iter().any(|x| x.0 == id) {
        return 0.;
    }
    let time = tick as f32;
    0.045 + time.mul_add(0.14, id as f32).sin() * 0.025 + (time * 0.37).sin() * 0.018
}

pub(super) fn layer(stage: usize, texture: Option<usize>, material: u8) -> Option<(Surface, [f32; 4])> {
    let id = texture?;
    let glow = (Surface::Additive, [1., 1., 1., 0.62]);
    let fire = (Surface::Additive, [8., 4., 2., 1.16]);
    // The green-fire variant uses the lit packet format.
    let pass = if stage == 281 { 3 } else { 1 };
    if material == pass
        && let Some(&(_, sheet, light)) = TORCHES.iter().find(|&&(s, _, _)| s == stage)
    {
        if id == sheet {
            return Some(fire);
        }
        if id == light {
            return Some(glow);
        }
    }
    let translucent = (Surface::Translucent, [1., 1., 1., 1.]);
    match (material, stage, id) {
        // Lanterns use an opaque black surround. The PS2 adds their colour
        // to the scene instead of drawing the black pixels over the walls.
        (1, 181, 69) => Some(glow),
        // Both harbour variants use the same sheets, but the second one
        // submits them with lit geometry. Preserve vertex fades on the rays.
        (1, 48, 84) | (1, 194, 79) | (3, 201, 85) => Some(fire),
        (3, 48, 82) | (1, 194, 77) | (3, 201, 87 | 89) => Some(glow),
        (1, 194, 76) | (3, 201, 86) | (3, 194, 94) | (3, 201, 103) => Some((Surface::Additive, [1., 1., 1., 0.32])),
        (1, 62, 44 | 64 | 65) => Some(translucent),
        // Coloured light across the paving and mist along the battlements.
        (1, 76, 67) => Some(glow),
        (3, 76, 69 | 72) => Some(translucent),
        // Clouds behind the temple and dust in the light shafts.
        (1, 90, 89..=91) => Some((Surface::Translucent, [1., 1., -2., translucent.1[3]])),
        (3, 90, 88) => Some(translucent),
        (1, 90, 98 | 99) | (3, 281, 39) => Some(glow),
        // Soft light above the dungeon arch.
        (3, 328 | 335 | 342 | 370 | 377 | 384, 14) | (3, 349, 17) => Some(glow),
        // Water beyond the platforms and below the dungeon walkways.
        (1, 48, 85) | (1, 194, 96) | (3, 201, 104) | (1, 328 | 335, 28) | (1, 342 | 370 | 377 | 384, 30) | (1, 349, 32) | (1, 356, 26) | (1, 363, 24) | (1, 398, 16) => {
            Some((Surface::Translucent, [1., 1., -1., translucent.1[3]]))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn light_sheets_and_water_keep_their_pass_on_both_harbour_variants() {
        for (stage, pass, rays, flame, pool) in [(194, 1, 76, 79, 96), (201, 3, 86, 85, 104)] {
            assert!(matches!(layer(stage, Some(rays), pass), Some((Surface::Additive, [1., 1., _, _]))));
            assert!(matches!(layer(stage, Some(flame), pass), Some((Surface::Additive, [8., 4., 2., _]))));
            assert!(matches!(layer(stage, Some(pool), pass), Some((Surface::Translucent, [1., 1., -1., _]))));
            assert!(layer(stage, Some(flame), 4 - pass).is_none());
        }
        assert!(matches!(layer(181, Some(69), 1), Some((Surface::Additive, _))));
        assert!(layer(174, Some(69), 1).is_none());
        assert!(backdrop(62, Some(43)) && !backdrop(62, Some(42)));
    }
    #[test]
    fn torch_fill_is_continuous_and_follows_the_shared_hall() {
        for tick in 0..240 {
            assert_eq!(flame_light(20, tick), 0.);
            let hall = flame_light(302, tick);
            assert!((0.0..0.09).contains(&hall));
            assert_eq!(flame_light(316, tick), hall);
            assert!((flame_light(302, tick + 1) - hall).abs() < 0.012);
        }
        assert_ne!(flame_light(76, 0), flame_light(76, 9));
    }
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
