//! List the commands that this style can actually enter. Frame numbers
//! use the simulation clock, independent of the display refresh rate.
use super::{commands::Motion, data::Style, Pad};
impl super::Actor {
    /// Current action and reaction table rows for numeric training traces.
    pub fn motion_rows(&self) -> [Option<usize>; 2] {
        let attack = if let super::Action::Strike(id) = self.action { Some(self.style.strikes[id].row) } else { None };
        [attack, self.response.row]
    }
    pub fn joint_position(&self, index: usize) -> anyhow::Result<glam::Vec3> {
        let matrices = self.pose().joint_matrices(&self.style.rig, self.world())?;
        let joint = matrices.get(index).ok_or_else(|| anyhow::anyhow!("unknown joint {index}"))?;
        Ok(joint.w_axis.truncate())
    }
}
pub struct Entry {
    pub input: String,
    pub first: usize,
    pub last: usize,
    pub duration: usize,
    pub damage: i32,
    pub row: usize,
}
fn notation(direction: u8, buttons: u8) -> String {
    let mut keys = match direction {
        1 => "DB",
        2 => "D",
        3 => "DF",
        4 => "BCK",
        6 => "F",
        7 => "UB",
        8 => "U",
        9 => "UF",
        _ => "",
    }
    .to_owned();
    for (bit, name) in [(1, "A"), (2, "B"), (4, "K"), (8, "G")] {
        if buttons & bit != 0 {
            if !keys.is_empty() {
                keys.push('+');
            }
            keys.push_str(name);
        }
    }
    keys
}
pub fn pad_label(p: Pad, facing: f32) -> String {
    let right = i8::from(p.right) - i8::from(p.left);
    let forward = if facing < 0. { -right } else { right };
    let vertical = i8::from(p.up) - i8::from(p.down);
    notation((5 + forward + 3 * vertical) as u8, p.buttons)
}
impl Style {
    pub fn command_list(&self) -> Vec<Entry> {
        self.commands
            .0
            .iter()
            .map(|&(key, id)| {
                let attack = &self.strikes[id];
                let lead = match key.motion {
                    Motion::Standing => "",
                    Motion::Running => "Run ",
                    Motion::LateJump => "Air ",
                    Motion::QuarterForward => "D DF ",
                    Motion::QuarterBack => "D DB ",
                    Motion::Crouching => "Crouch ",
                    Motion::Rising => "Rise ",
                };
                Entry { input: format!("{lead}{}", notation(key.direction, key.buttons)), first: attack.start, last: attack.end, duration: attack.duration, damage: attack.damage, row: attack.row }
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opposing_inputs_use_the_same_notation() {
        let input = Pad { buttons: 3, down: true, left: true, ..Default::default() };
        assert_eq!(pad_label(input, -1.), "DF+A+B");
        assert_eq!(pad_label(input, 1.), "DB+A+B");
        assert_eq!(pad_label(Pad::default(), 1.), "");
    }
}
