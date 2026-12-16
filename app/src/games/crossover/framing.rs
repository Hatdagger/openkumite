//! Fit the shared Cross-fight camera to the displayed poses, including KO replays.
use super::{Camera, Vec3};

/// Roots can stay on the deck while a lift carries the victim several metres
/// overhead. Project both players together so a high throw keeps the thrower
/// visible, including on narrow screens and at opposite walls.
pub(super) fn frame_duel(cam: &mut Camera, aspect: f32, pair: [Vec3; 2], points: impl Iterator<Item = Vec3>) {
    let view = cam.view();
    let mut half = (cam.fov_y * 0.5).tan();
    for p in pair {
        let v = view.transform_point3(p);
        half = half.max((v.x.abs() + 0.7) / (-v.z * aspect * 0.92).max(0.1));
    }
    cam.fov_y = 2.0 * half.atan();
    fit_vertical(cam, points.chain(pair), 0.62, 0.85, 0.19, 0.12);
}

/// The Tag root stays close to the ground through some somersaults.
/// Use the actual joints, also during replay, and allow extra space at
/// the bottom for the winner banner when the fighter kneels.
pub(super) fn frame_fighter(cam: &mut Camera, points: impl Iterator<Item = Vec3>, winner: bool) {
    let (upper, lower) = if winner { (0.88, 0.51) } else { (0.66, 0.88) };
    fit_vertical(cam, points, upper, lower, 0.14, 0.09);
}

fn fit_vertical(cam: &mut Camera, points: impl Iterator<Item = Vec3>, upper: f32, lower: f32, headroom: f32, footroom: f32) {
    let view = cam.view();
    let half = (cam.fov_y * 0.5).tan();
    let (mut top, mut bottom) = (0f32, 0f32);
    for p in points {
        let v = view.transform_point3(p);
        top = top.max(v.y + headroom + upper * v.z * half);
        bottom = bottom.max(-v.y + footroom + lower * v.z * half);
    }
    // At the new depth both projected limits must be satisfied at once.
    let extra = (top + bottom) / (upper + lower);
    let offset = view.row(1).truncate() * (top - upper * extra) + view.row(2).truncate() * (extra / half);
    cam.eye += offset;
    cam.target += offset;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overhead_hold_and_beast_jump_fit_in_both_seat_orders() {
        for aspect in [4. / 3., 16. / 9., 21. / 9.] {
            for h in [3.5, 6.9] {
                let floor = 4.;
                let pair = [Vec3::new(-0.8, floor, 0.), Vec3::new(0.8, floor, 0.)];
                for seat in 0..2 {
                    let mut cam = Camera::new(Vec3::new(0., floor + 1.55, 4.2), Vec3::Y * (floor + 0.9), 40f32.to_radians());
                    let top = pair[seat] + Vec3::Y * h + Vec3::Z * 0.45;
                    let feet = pair[1 - seat] + Vec3::Z * 0.3;
                    frame_duel(&mut cam, aspect, pair, [top, feet].into_iter());
                    let vp = cam.projection(aspect) * cam.view();
                    assert!(vp.project_point3(top).y < 0.62);
                    assert!(vp.project_point3(feet).y > -0.85);
                }
            }
        }
    }

    #[test]
    fn aerial_attack_and_crouched_winner_clear_the_hud() {
        for winner in [false, true] {
            let mut cam = Camera::new(Vec3::new(0., 1.65, 3.2), Vec3::Y * 1.3, 40f32.to_radians());
            let top = Vec3::Y * if winner { 1.1 } else { 3.4 };
            frame_fighter(&mut cam, [Vec3::ZERO, top].into_iter(), winner);
            let vp = cam.projection(16. / 9.) * cam.view();
            assert!(vp.project_point3(top).y < if winner { 0.88 } else { 0.66 });
            assert!(vp.project_point3(Vec3::ZERO).y > if winner { -0.51 } else { -0.88 });
        }
    }

    #[test]
    fn tall_beast_stays_below_health_bar() {
        let mut cam = Camera::new(Vec3::new(0., 1.55, 4.2), Vec3::Y * 0.9, 40f32.to_radians());
        let pair = [Vec3::NEG_X * 0.8, Vec3::X * 0.8];
        frame_duel(&mut cam, 4. / 3., pair, [pair[1] + Vec3::Y * 3.].into_iter());
        let vp = cam.projection(4. / 3.) * cam.view();
        assert!(vp.project_point3(pair[1] + Vec3::Y * 3.).y < 0.601);
        assert!(vp.project_point3(pair[0]).y > -1.);
    }

    #[test]
    fn both_walls_and_lifted_partner_fit_below_the_hud() {
        let pair = [Vec3::NEG_X * 6.37, Vec3::X * 6.37];
        for aspect in [1.0, 4.0 / 3.0, 16.0 / 9.0] {
            let mut cam = Camera::new(Vec3::new(0., 1.55, 12.), Vec3::Y * 0.9, 40f32.to_radians());
            frame_duel(&mut cam, aspect, pair, std::iter::empty());
            let vp = cam.projection(aspect) * cam.view();
            for p in pair {
                assert!(vp.project_point3(p).x.abs() < 0.92);
            }
            let mut cam = Camera::new(Vec3::new(0., 1., 4.), Vec3::Y, 40f32.to_radians());
            let lift = Vec3::Y * 3.4;
            frame_duel(&mut cam, aspect, [Vec3::ZERO, Vec3::X * 0.5], [lift].into_iter());
            let vp = cam.projection(aspect) * cam.view();
            assert!(vp.project_point3(lift).y < 0.6);
            assert!(vp.project_point3(Vec3::ZERO).y > -1.0);

            let mut cam = Camera::new(Vec3::new(0., 1., 4.), Vec3::Y * 1.65, 40f32.to_radians());
            let landing = Vec3::Z;
            frame_duel(&mut cam, aspect, [Vec3::ZERO, Vec3::X * 0.5], [landing].into_iter());
            let vp = cam.projection(aspect) * cam.view();
            assert!(vp.project_point3(landing).y > -0.85);
        }
    }
}
