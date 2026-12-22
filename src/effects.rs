//! One score for movement sounds and drawn accents. Only animation ticks
//! advance it. A redraw or a stream of pointer samples cannot replay a sound.
use crate::{
    acting::{KICK_HZ, STAMP_HZ, stride_cycles},
    brain::{Action::*, Brain},
    doodles::{Art, Mark as M},
    foley::{Cue, Sound as S},
    render::Drawing,
    rig::{Rig, TAILS},
};

#[derive(Default)]
pub struct Effects {
    pub cue: Cue,
    serial: u64,
    previous: f32,
    stride: f32,
    age: u8,
    squeezed: bool,
    lifted: bool,
    tail_pulled: Option<usize>,
    last_x: f32,
    art: Art,
}

fn alternating(i: i32) -> f32 {
    if i & 1 == 0 { 1. } else { -1. }
}
// Report a phase crossing once, even when speed changes or the period
// doesn't divide evenly into the drawing rate.
fn crossed(old: f32, now: f32, offset: f32, period: f32) -> Option<i32> {
    let index = |t: f32| ((t - offset) / period + 0.0001).floor() as i32;
    let n = index(now);
    (n >= 0 && n > index(old)).then_some(n)
}
impl Effects {
    pub fn relocate(&mut self, by: f32) {
        self.last_x += by;
    }
    pub fn reposition(&self, b: &Brain, r: &Rig, d: &mut Drawing) {
        self.art.paint(r, d, b);
    }
    fn sound(&mut self, s: S, volume: f32, pitch: f32) {
        self.cue.play(s, volume, pitch);
        self.age = 0;
    }
    pub fn tick(&mut self, b: &Brain, chatter: bool) {
        self.age = self.age.saturating_add(1);
        if self.age >= 4 {
            self.cue.expire();
        }
        self.art.advance();
        let new = self.serial != b.serial;
        if new {
            self.serial = b.serial;
            self.previous = -1.;
            self.stride = 0.;
            self.squeezed = false;
            self.lifted = false;
            self.art.change_action();
        }
        let t = b.t;
        let last = self.previous;
        self.previous = t;
        let at = |s: f32| last < s && t >= s;
        let every = |offset, period| crossed(last, t, offset, period);
        let side = if b.x > b.limits.x * 0.59 {
            -1.
        } else if b.x < -b.limits.x * 0.59 || b.side >= 0. {
            1.
        } else {
            -1.
        };

        let dx = b.x - self.last_x;
        self.last_x = b.x;
        let ambient = b.manual || chatter;
        let pulling = b.tail_grip.map(|h| usize::from(h.part == TAILS[1]));
        if pulling != self.tail_pulled {
            if let Some(i) = pulling {
                self.art.pop(M::TailFlick(i), alternating(i as i32), 5);
                self.sound(S::Rustle, 0.74, 1.12);
            } else if let Some(i) = self.tail_pulled
                && b.pointer.is_some()
                && !new
            {
                self.art.pop(M::TailFlick(i), -alternating(i as i32), 5);
                self.sound(S::Flutter, 0.46, 1.17);
            }
            self.tail_pulled = pulling;
        }
        match b.act {
            Walk | Run | Chase | Skip => {
                let stride = stride_cycles(b);
                if let Some(n) = crossed(self.stride, stride, 0.5, 0.5) {
                    let foot = alternating(n);
                    let tune = 1. + 0.069 * foot + 0.022 * (n as f32 * 1.7).sin();
                    let dir = if dx.abs() > 0.0001 {
                        dx.signum()
                    } else if b.yaw < 0. {
                        -1.
                    } else {
                        1.
                    };
                    if ambient || b.act == Chase {
                        match b.act {
                            Skip => {
                                self.sound(S::Skip, 0.89, [1., 1.125, 1.25, 1.5][n as usize % 4])
                            }
                            Walk => self.sound(S::Pad, 0.86, tune),
                            _ => self.sound(S::Scurry, if foot > 0. { 1. } else { 0.81 }, tune),
                        }
                    }
                    if b.act != Walk {
                        self.art.pop(M::Trail, -dir, 5);
                        if b.act == Skip && n % 3 == 0 {
                            self.art.pop(M::Note, -dir, 16);
                        }
                    }
                }
                self.stride = stride;
            }
            Hold | Hang => {
                if new {
                    self.sound(S::Catch, 0.92, if b.act == Hang { 1.1 } else { 0.96 });
                    self.art.pop(
                        if b.act == Hang {
                            M::Glints
                        } else {
                            M::Surprise
                        },
                        side,
                        10,
                    );
                }
                if let Some(n) = every(0.25 / KICK_HZ, 0.5 / KICK_HZ)
                    && n > 0
                {
                    // Pairs and rests, eventually quiet when held still.
                    let lively = b.sway.abs() > 0.12;
                    let burst = n <= 4 || (n < 16 && n % 6 <= 1) || (lively && n % 5 <= 1);
                    if burst {
                        let leg = alternating(n);
                        self.sound(
                            S::Kick,
                            if n < 5 || lively { 0.92 } else { 0.62 },
                            1. + 0.11 * leg + 0.12 * b.sway,
                        );
                        self.art.pop(M::Wiggle, leg, 6);
                        if n == 3 && b.act == Hold {
                            self.art.pop(M::Sweat, -side, 12);
                        }
                    }
                }
            }
            Hop | Leap => {
                let high = b.act == Leap;
                let (start, end, period) = if high {
                    (0.16, 0.88, 0.95)
                } else {
                    (0.27, 0.93, 1.25)
                };
                if every(start, period).is_some() {
                    if high || ambient {
                        self.sound(
                            S::Boing,
                            1.,
                            if high {
                                1.11 - 0.065 * b.efforts as f32
                            } else {
                                1.
                            },
                        );
                    }
                    self.art.pop(M::Launch, side, 9);
                } else if every(end, period).is_some() {
                    if high || ambient {
                        self.sound(S::Plop, 0.96, 1.02);
                    }
                    self.art.pop(M::Dust, side, 10);
                }
            }
            Tiptoe if at(0.09) => self.sound(S::Pad, 0.65, 1.25),
            Notice if new => {
                self.sound(S::Notice, 0.88, 1.);
                self.art.pop(M::Surprise, side, 10);
            }
            Trip if new => {
                self.sound(S::Slip, 0.88, 1.);
                self.art.pop(M::Sweat, side, 9);
            }
            Trip if at(0.33) => {
                self.sound(S::Tumble, 1., 1.);
                self.art.pop(M::Dust, side, 12);
                self.art.pop(M::Stars, side, 19);
            }
            Drop if let Some(hit) = b.rebound.filter(|hit| at(hit.at)) => {
                self.sound(S::Plop, 0.34, 1.32);
                self.art.pop(M::Bump, hit.side, 5);
            }
            Drop if new && (b.y > 0.24 || b.manual) => {
                self.sound(S::Slip, 0.79, 1.19);
                self.art.pop(M::Fall, side, 9);
            }
            Land if new => {
                self.sound(if b.hard_landing { S::Tumble } else { S::Plop }, 1., 0.95);
                self.art.pop(M::Dust, side, 11);
                if b.hard_landing {
                    self.art.pop(M::Stars, side, 16);
                }
            }
            Bump if new => {
                // A small plushy "kong" at the contact. It is deliberately
                // quieter than a fall.
                self.sound(S::Plop, 0.42, 1.30);
                self.art.pop(M::Bump, b.side, 8);
            }
            Bump if at(crate::brain::BUMP_SEAT) => {
                self.sound(S::Plop, 0.63, 1.07);
                self.art.pop(M::Dust, b.side, 10);
                self.art.pop(M::Stars, b.side, 18);
            }
            Wave if at(0.57) || at(1.34) => {
                if ambient {
                    self.sound(if t < 1. { S::Twinkle } else { S::Flutter }, 0.74, 1.);
                }
                self.art.pop(M::Glints, 1., 13);
            }
            Sit if at(1.04) && ambient => self.sound(S::Plop, 0.60, 1.14),
            Rise if at(0.18) && ambient => self.sound(S::Rustle, 0.83, 0.94),
            Lie | Flop => {
                if at(0.60) && ambient {
                    self.sound(S::Plop, 0.59, 0.80);
                }
                if b.act == Lie
                    && let Some(n) = every(1.48, 2.38)
                {
                    self.art.pop(M::Sleep, side * alternating(n), 30);
                }
            }
            Pant => {
                if let Some(n) = every(0.14, 0.625) {
                    if n < 5 && n % 2 == 0 {
                        self.sound(S::Huff, 0.64, 1. - 0.05 * n as f32);
                    }
                    self.art.pop(M::Sweat, side * alternating(n), 12);
                }
            }
            Pat => {
                if let Some(n) = every(0.08, 0.92) {
                    if n < 3 {
                        self.sound(if n == 0 { S::Heart } else { S::Rustle }, 0.85, 1.);
                    }
                    self.art.pop(M::Love, side * alternating(n), 18);
                }
            }
            Delight if at(0.20) => {
                self.sound(S::Twinkle, 0.86, 1.12);
                self.art.pop(M::Love, -side, 19);
            }
            Poke if new => {
                self.sound(S::Poke, 1., 1.04 - b.mood.irritation * 0.20);
                self.art.pop(M::Rays, side, 7);
            }
            Press if new => {
                self.sound(S::Squeeze, 1., 1.);
                self.art.pop(M::WiggleHead, side, 10);
            }
            Press if !self.squeezed && t > 0.24 && (b.manual || b.pressure > 0.72) => {
                self.squeezed = true;
                self.sound(S::Poke, 0.65, 0.73);
                self.art.pop(M::Sweat, side, 11);
            }
            Brush if !self.lifted && (b.manual || b.fringe.abs() > 0.57) => {
                self.lifted = true;
                self.sound(S::Flick, 1., 1.);
                self.art.pop(M::Rays, side, 10);
            }
            Fix if at(0.18) => {
                self.sound(S::Flutter, 1., 1.09);
                self.art.pop(M::WiggleHead, side, 9);
            }
            Fix if at(0.81) => {
                self.sound(S::Boing, 0.89, 1.11);
                self.art.pop(M::Launch, side, 9);
            }
            Fix if at(1.12) => self.sound(S::Flick, 0.74, 0.90),
            Fix if at(1.26) => {
                self.sound(S::Plop, 0.83, 1.06);
                self.art.pop(M::Dust, side, 9);
            }
            Stamp => {
                if new {
                    self.art.pop(M::Cross, side, 21);
                }
                if let Some(n) = every(0.25 / STAMP_HZ, 0.5 / STAMP_HZ)
                    && n < 6
                {
                    let foot = alternating(n);
                    self.sound(
                        S::Stomp,
                        if n % 2 == 0 { 1. } else { 0.72 },
                        0.96 + 0.10 * foot,
                    );
                    self.art.pop(M::Stamp, foot, 5);
                }
            }
            Sulk if at(0.13) => {
                self.sound(S::Sulk, 0.89, 1.);
                self.art.pop(M::Grumble, side, 24);
            }
            Sulk if at(1.58) && b.fringe_recovery() == 0. => {
                self.sound(S::Huff, 0.81, 0.96);
                self.art.pop(M::Steam, -side, 11);
            }
            Cry if at(0.20) => self.sound(S::Sulk, 0.48, 1.16),
            _ => {}
        }
    }
}
