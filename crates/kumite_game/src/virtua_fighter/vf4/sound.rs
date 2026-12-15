//! Contact sound selection from Evolution's snd_req_rob_act (0x2cad40).
//! Produces sound IDs and banks; the host owns decoding and playback.
use super::data::Move;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactKind {
    Hit {
        counter: bool,
    },
    Guard {
        crouch: bool,
    },
    Deflect,
    /// Actor was caught by a parry or grab: cv_stop cuts its current voice.
    Caught,
}

#[derive(Clone, Debug)]
pub struct Contact {
    pub actor: usize,
    pub motion: String,
    pub kind: ContactKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Shared,
    Character(usize),
    Voice(usize),
    VoiceStop(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cue {
    pub source: Source,
    pub id: i32,
}

pub fn contact_cues(event: &Contact, motion: &Move, characters: [usize; 2], data: &Value) -> Vec<Cue> {
    let mut cues = Vec::new();
    let effect = |cues: &mut Vec<Cue>, id: usize| {
        if let Some(index) = id.checked_sub(1) {
            for id in data["hit_effects"][index].as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|v| *v >= 0) {
                cues.push(Cue { source: Source::Shared, id: id as i32 });
            }
        }
    };
    let result = match event.kind {
        ContactKind::Hit { counter } => {
            if counter {
                3
            } else {
                1
            }
        }
        ContactKind::Guard { .. } => 0x20,
        ContactKind::Deflect => 0,
        ContactKind::Caught => return vec![Cue { source: Source::VoiceStop(event.actor), id: 0 }],
    };
    // The first matching setup-35 record replaces default contact sounds.
    // Unmatched records fall through to the defaults at 0x2cb090.
    for sound in &motion.attack_sounds {
        if sound.result_mask != 0 && sound.result_mask & result == 0 {
            continue;
        }
        match sound.kind {
            1 => effect(&mut cues, sound.id as usize),
            2 => cues.push(Cue { source: Source::Shared, id: sound.id as i32 }),
            3 => cues.push(Cue { source: Source::Voice(event.actor), id: sound.id as i32 }),
            _ => continue,
        }
        return cues;
    }
    let character = |cues: &mut Vec<Cue>, side: usize, index: usize| {
        let key = if side == 0 { "sounds_1p" } else { "sounds_2p" };
        if let Some(id) = data["characters"][characters[side]][key]["ids"][index].as_i64().filter(|v| *v >= 0) {
            cues.push(Cue { source: Source::Character(side), id: id as i32 });
        }
    };
    match event.kind {
        ContactKind::Deflect => cues.push(Cue { source: Source::Shared, id: 814 }),
        ContactKind::Caught => {}
        ContactKind::Guard { crouch } => character(&mut cues, 1 - event.actor, if crouch { 7 } else { 5 }),
        ContactKind::Hit { counter } => {
            if let Some(attack) = motion.attack {
                if attack.sound_effect != 0 {
                    effect(&mut cues, attack.sound_effect);
                } else {
                    let index = if attack.flags & 0x100 != 0 {
                        8
                    } else if attack.flags & 0x2000 != 0 {
                        9
                    } else if attack.flags & 0x40000 != 0 {
                        12
                    } else {
                        13
                    };
                    character(&mut cues, event.actor, index + if counter { 2 } else { 0 });
                    character(
                        &mut cues,
                        1 - event.actor,
                        match attack.hit_level {
                            3 | 5 | 6 | 9 | 12 => 18,
                            2 => 17,
                            _ => 16,
                        },
                    );
                }
            }
        }
    }
    cues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::virtua_fighter::vf4::data::{Attack, AttackSound};

    #[test]
    fn contact_routes_character_banks_and_authored_overrides() {
        let ids = |base: i32| (0..24).map(|i| base + i).collect::<Vec<_>>();
        let data = serde_json::json!({"characters":[
            {"sounds_1p":{"ids":ids(100)},"sounds_2p":{"ids":ids(200)}},
            {"sounds_1p":{"ids":ids(300)},"sounds_2p":{"ids":ids(400)}}
        ],"hit_effects":[[778],[781,782]]});
        let mut motion = Move { attack: Some(Attack { flags: 0x100, hit_level: 2, ..Default::default() }), ..Default::default() };
        let mut event = Contact { actor: 0, motion: String::new(), kind: ContactKind::Hit { counter: false } };
        assert_eq!(contact_cues(&event, &motion, [0, 1], &data), vec![Cue { source: Source::Character(0), id: 108 }, Cue { source: Source::Character(1), id: 417 }]);
        event.kind = ContactKind::Hit { counter: true };
        assert_eq!(contact_cues(&event, &motion, [0, 1], &data)[0].id, 110);
        for (crouch, id) in [(false, 405), (true, 407)] {
            event.kind = ContactKind::Guard { crouch };
            assert_eq!(contact_cues(&event, &motion, [0, 1], &data), vec![Cue { source: Source::Character(1), id }]);
        }
        motion.attack_sounds.push(AttackSound { kind: 1, id: 2, result_mask: 1 });
        assert_eq!(contact_cues(&event, &motion, [0, 1], &data), vec![Cue { source: Source::Character(1), id: 407 }], "unmatched override falls through to the guard cue");
        event.kind = ContactKind::Hit { counter: false };
        assert_eq!(contact_cues(&event, &motion, [0, 1], &data), vec![Cue { source: Source::Shared, id: 781 }, Cue { source: Source::Shared, id: 782 }]);
        event.kind = ContactKind::Caught;
        motion.attack_sounds.push(AttackSound { kind: 2, id: 814, result_mask: 0 });
        assert_eq!(contact_cues(&event, &motion, [0, 1], &data), vec![Cue { source: Source::VoiceStop(0), id: 0 }], "a caught attack cuts its voice without the hit or deflection sound");
    }
}
