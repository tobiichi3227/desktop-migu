//! Standard desktop poses. The brain still chooses the action, follows ledges
//! and advances the stride and voice clocks at their normal rates.
use crate::brain::{Action, Action::*, Brain, FPS};

pub const WIDTH: usize = 288;
pub const HEIGHT: usize = 256;
pub const BASE: usize = HEIGHT - 12;
pub const SCALE: f32 = 104.;
const TURN: usize = 14;
// The head of each clip includes the blend from the preceding pose. The two
// short return clips ease her back from a side view and from a nap.
pub const CLIPS: &[(Action, Action, usize)] = &[
    (Rest, Rest, 80),
    (Rest, Watch, 68),
    (Rest, Rise, 26),
    (Stand, Stand, 72),
    (Stand, Sit, 26),
    (Stand, Wave, 53),
    (Rise, Wave, 53), // Turn and greet a neighboring Migu.
    (Stand, Hop, 26),
    (Stand, Walk, TURN + 28),
    (Stand, Run, TURN + 19),
    (Stand, Skip, TURN + 19),
    (Rest, Lie, 80),
    (Walk, Stand, 10),
    (Lie, Rest, 12),
    (Lie, Rise, 26),
    (Run, Bump, 46),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub index: usize,
    pub flipped: bool,
}

#[derive(Default)]
pub struct Playback {
    previous: Option<(u64, Action, bool)>,
    from: Option<(Action, bool)>,
}
impl Playback {
    pub fn frame(&mut self, b: &Brain) -> Option<Frame> {
        let t = (b.t * FPS).round() as usize;
        if let Some((serial, act, flipped)) = self.previous
            && serial != b.serial
        {
            self.from = Some((act, flipped));
        }
        let flipped = match b.act {
            Walk | Run | Skip => b.speed < 0.,
            Lie | Wave | Watch | Bump => b.side < 0.,
            _ => false,
        };
        self.previous = Some((b.serial, b.act, flipped));
        if b.manual || b.chase_active || b.dizzy() || (b.act == Wave && b.seated) {
            return None;
        }
        let (start, action, flip) = match (self.from, b.act) {
            (Some((Walk | Skip | Run, dir)), Stand) if t < 10 => (Walk, Stand, dir),
            (Some((Lie, dir)), Rest | Watch) if t < 12 => (Lie, Rest, dir),
            (Some((Lie, dir)), Rise) => (Lie, Rise, dir),
            (_, Wave) if b.is_greeting() => (Rise, Wave, flipped),
            (_, Bump) => (Run, Bump, flipped),
            (_, Rest | Watch | Rise | Lie) => (Rest, b.act, flipped),
            _ => (Stand, b.act, flipped),
        };
        let mut index = 0;
        for &(from, act, len) in CLIPS {
            if (from, act) == (start, action) {
                index += match act {
                    Walk | Run | Skip if t >= TURN => TURN + (t - TURN) % (len - TURN),
                    Lie if t >= len => 30 + (t - 30) % (len - 30),
                    Rest | Watch | Stand if t >= len => {
                        // Continue breathing without replaying the initial tilt.
                        let span = len - 1 - 28;
                        len - 1 - ((t - 28) % (2 * span)).abs_diff(span)
                    }
                    _ => t.min(len - 1),
                };
                return Some(Frame {
                    index,
                    flipped: flip,
                });
            }
            index += len;
        }
        None
    }
}
