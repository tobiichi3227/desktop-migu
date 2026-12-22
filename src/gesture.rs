//! Pointer recognizer. A press is tentative until its path distinguishes lifting,
//! squishing, brushing and stroking.
use crate::{
    brain::{Action, Brain, Intent},
    render::Drawing,
    rig::{BANG, CAP, FACE, Hit, LOCKS, Rig, TAILS},
};
use glam::Vec2;

pub const SHAKE_SPEED: f32 = 3.15;

pub fn near(b: &Brain, p: Vec2) -> bool {
    let local = p - Vec2::new(b.x, b.y);
    local.x.abs() < 1.4 && (-0.1..2.2).contains(&local.y)
}

#[derive(PartialEq, Copy, Clone, Debug)]
enum Mode {
    Pending,
    Pat,
    Brush { left: bool },
    Press,
    Tug,
    Hold,
}
struct Contact {
    hit: Hit,
    origin: Vec2,
    radius: f32,
    at: f32,
    mode: Mode,
    peak: f32,
}
#[derive(Default)]
struct Swing {
    start: Option<Vec2>,
    dir: Vec2,
    extreme: Vec2,
    last: f32,
    since: f32,
    count: u8,
    peak_speed: f32,
}
impl Swing {
    // Measure alternate excursions on the dominant axis. Reset on travel,
    // a long dwell or loops, which otherwise look like a summons.
    fn push(&mut self, p: Vec2, t: f32, held_velocity: Option<Vec2>) -> bool {
        let (window, excursion, reversals) = if held_velocity.is_some() {
            (0.78, 0.23, 3)
        } else {
            (1.56, 0.135, 4)
        };
        if self.start.is_none() || t - self.since > window || t - self.last > 0.45 {
            *self = Self {
                start: Some(p),
                last: t,
                since: t,
                ..Default::default()
            };
            return false;
        }
        let start = self.start.unwrap();
        let d = p - start;
        if self.dir == Vec2::ZERO {
            if d.length() > 0.105 {
                self.dir = d.normalize();
                self.extreme = p;
                self.last = t;
            }
            return false;
        }
        if d.perp_dot(self.dir).abs() > 0.47 || d.length() > 1.76 {
            *self = Self::default();
            return false;
        }
        // At a reversal the cursor can be almost stationary. Judge the
        // preceding strokes, including on a low-rate pointing device.
        if let Some(v) = held_velocity {
            self.peak_speed = self.peak_speed.max(v.dot(self.dir).abs());
        }
        let along = (p - self.extreme).dot(self.dir);
        if along > 0. {
            self.extreme = p;
            self.last = t;
        }
        if along < -excursion {
            self.count += 1;
            self.last = t;
            self.dir = -self.dir;
            self.extreme = p;
            if self.count >= reversals && t - self.since > 0.17 {
                let intentional = held_velocity.is_none() || self.peak_speed > SHAKE_SPEED;
                *self = Self::default();
                return intentional;
            }
        }
        false
    }
}
/// evdev counts have no fixed conversion to pixels. Measure the same stroke
/// at overlapping sensitivities, before clamping the estimated cursor to the
/// output. The normal timing, turn count and loop rejection still apply.
#[derive(Default)]
struct RelativeSwing {
    offset: Vec2,
    samples: [Swing; 6],
    last: f32,
}

impl RelativeSwing {
    fn push(&mut self, delta: Vec2, t: f32) -> bool {
        if t - self.last > 0.45 {
            *self = Self::default();
        }
        self.last = t;
        self.offset += delta;
        let mut scale = 24.;
        for swing in &mut self.samples {
            if swing.push(self.offset / scale, t, None) {
                *self = Self::default();
                return true;
            }
            scale *= 4.;
        }
        false
    }
}

#[derive(Default)]
pub struct Gesture {
    relative: RelativeSwing,
    down: Option<Contact>,
    last: Option<(Vec2, f32)>,
    v: Vec2,
    swing: Swing,
    pat_length: f32,
    pat_start: f32,
    pat_last: f32,
    shaking: Swing,
    last_call: f32,
}
fn hair(part: usize) -> bool {
    part == BANG || part == CAP || LOCKS.contains(&part)
}
fn crown(hit: Hit) -> bool {
    hair(hit.part) || hit.part == FACE
}
impl Gesture {
    pub fn cancel(&mut self, b: &mut Brain) {
        *self = Self::default();
        b.lost_pointer();
    }
    pub fn relocate(&mut self, by: Vec2) {
        self.reset_strokes();
        if let Some((p, _)) = &mut self.last {
            *p += by;
        }
        if let Some(c) = &mut self.down {
            c.origin += by;
            c.hit.pos += by.extend(0.);
        }
    }
    fn reset_strokes(&mut self) {
        self.relative = RelativeSwing::default();
        self.swing = Swing::default();
        self.shaking = Swing::default();
        self.pat_length = 0.;
    }
    pub fn press(&mut self, t: f32, b: &mut Brain, hit: Option<Hit>, radius: f32) {
        self.reset_strokes();
        if b.act == Action::Hang {
            b.respond(Intent::Release(Vec2::ZERO));
            return;
        }
        self.down = hit.map(|hit| Contact {
            hit,
            origin: hit.pos.truncate(),
            radius,
            at: t,
            mode: Mode::Pending,
            peak: 0.,
        });
        self.v = Vec2::ZERO;
    }
    pub fn release(&mut self, t: f32, b: &mut Brain) {
        self.reset_strokes();
        if let Some(c) = self.down.take() {
            if c.mode == Mode::Pending {
                b.respond(Intent::Poke(c.hit));
            } else {
                let age = self.last.map_or(1., |(_, last)| t - last);
                b.respond(Intent::Release(self.v * (1. - age * 10.).clamp(0., 1.)));
            }
        }
    }
    // A one-way stroke ending on the crown can be shorter than the
    // distance needed to recognise a drag in flight. Commit on a pause
    // or on release, before the release velocity is handed to the brain.
    pub fn settle(&mut self, t: f32, b: &mut Brain, releasing: bool) -> Option<Vec2> {
        let c = self.down.as_mut()?;
        if c.mode != Mode::Pending {
            return None;
        }
        let (p, last) = self.last?;
        if crown(c.hit) && (p.x - c.origin.x).abs() > 0.070 && (releasing || t - last > 0.14) {
            if b.settled {
                c.mode = Mode::Pat;
                b.respond(Intent::Pat);
                return None;
            }
            c.mode = Mode::Hold;
            b.respond(Intent::Grab(c.hit));
            return Some(p);
        }
        if !releasing && hair(c.hit.part) && c.peak.abs() < 0.028 && t - c.at > 0.32 {
            c.mode = Mode::Press;
            b.respond(Intent::Press(c.hit, 0.24));
        }
        None
    }
    fn track(&mut self, p: Vec2, t: f32, b: &mut Brain) -> Vec2 {
        let (last, at) = self.last.replace((p, t)).unwrap_or((p, t));
        let d = p - last;
        let dt = (t - at).clamp(0.003, 0.18);
        self.v = self
            .v
            .lerp((d / dt).clamp_length_max(18.), 1. - (-dt * 31.).exp());
        b.pointer_event(p, self.v);
        if matches!(b.act, Action::Hang | Action::Hold)
            && self.shaking.push(p, t, Some(self.v))
            && !b.spin.circling()
        {
            b.respond(Intent::Shake(1.));
        }
        d
    }
    /// Extrapolated global motion from evdev. It can drive the empty-space
    /// call gesture and chase, but never hovers or pats her body because its
    /// position is approximate and not delivered by the compositor.
    pub fn moved_remote(&mut self, p: Vec2, delta: Vec2, t: f32, b: &mut Brain) {
        self.track(p, t, b);
        self.swing = Swing::default();
        if self.down.is_some() || matches!(b.act, Action::Hang | Action::Hold | Action::Drop) {
            return;
        }
        if (self.last_call == 0. || t - self.last_call > 1.2) && self.relative.push(delta, t) {
            b.respond(Intent::Call);
            self.last_call = t;
        }
    }

    pub fn moved(&mut self, p: Vec2, t: f32, b: &mut Brain, r: &Rig, drawing: &Drawing) {
        self.relative = RelativeSwing::default();
        let d = self.track(p, t, b);
        if let Some(c) = &mut self.down {
            // A single downstroke can outlast the whole sit-down. Wait for
            // a fresh contact before it can squeeze or lift her again.
            if c.mode == Mode::Press && b.act != Action::Press {
                return;
            }
            let delta = p - c.origin;
            let fringe = c.hit.on_fringe(r);
            // Keep the initial lean even if the pointer crosses the centre.
            let brush = Mode::Brush {
                left: if delta.x.abs() > 0.04 {
                    delta.x < 0.
                } else {
                    c.origin.x < b.x
                },
            };
            let head = crown(c.hit);
            let age = (t - c.at).max(0.);
            let dx = delta.x.abs();
            let dy = delta.y.abs();
            let tail = TAILS.contains(&c.hit.part);
            let before = c.mode;
            if matches!(before, Mode::Pending | Mode::Tug) && tail {
                // Distance to the clasp determines how much fabric can give
                // before the rest of the doll starts travelling with it.
                let bind = c.hit.bind_position(r);
                let loose = ((1.36 - bind.y) / 0.91).clamp(0., 1.);
                if delta.length() > 0.064 + 0.32 * loose || delta.y > 0.057 + 0.24 * loose {
                    c.mode = Mode::Hold;
                } else if delta.length() > 0.014 {
                    c.mode = Mode::Tug;
                }
            } else if matches!(before, Mode::Pending | Mode::Press | Mode::Pat) {
                let reverse = (c.peak - delta.x) * c.peak.signum();
                if dx > c.peak.abs() {
                    c.peak = delta.x;
                }
                // A pressed stroke needs a real turn back across the crown.
                // Pausing after pressing or travelling off it can still lift.
                if before != Mode::Pat && fringe && delta.y > 0.065 && delta.y > dx * 1.35 {
                    c.mode = brush;
                } else if before == Mode::Pending && head && delta.y < -0.064 && dy > dx * 1.35 {
                    c.mode = Mode::Press;
                } else if before == Mode::Pending
                    && head
                    && age > 0.095
                    && dy < 0.096
                    && c.peak.abs() > 0.071
                    && reverse > 0.052
                {
                    c.mode = Mode::Pat;
                } else {
                    let leave = match before {
                        Mode::Press => dx > 0.135 || delta.y > 0.078,
                        Mode::Pat => dy > 0.155 || dx > 0.44,
                        _ if !head => delta.length() > 0.043,
                        _ => {
                            dy > 0.085
                                || dx > 0.295
                                || (dx > 0.115 && age < 0.087)
                                || (dx > 0.082
                                    && !drawing.pick_near(r, p, c.radius).is_some_and(crown))
                        }
                    };
                    if leave {
                        // Without a lift to turn into, it is still a stroke.
                        c.mode = if b.settled && head {
                            Mode::Pat
                        } else {
                            Mode::Hold
                        };
                    }
                }
            }
            if before != c.mode {
                match c.mode {
                    Mode::Tug => b.respond(Intent::Tug(c.hit)),
                    Mode::Hold => b.respond(Intent::Grab(c.hit)),
                    _ => {}
                }
            }
            match c.mode {
                Mode::Brush { left } => {
                    let sign = if left { -1. } else { 1. };
                    b.respond(Intent::Brush(
                        sign * (delta.y + delta.x.abs() * 0.3).max(0.) / 0.44,
                    ));
                }
                Mode::Pat
                    if !b.settled || drawing.pick_near(r, p, c.radius.max(0.05)).is_some() =>
                {
                    b.respond(Intent::Pat)
                }
                Mode::Press => b.respond(Intent::Press(c.hit, (-delta.y / 0.37).max(0.18))),
                _ => {}
            }
            return;
        }
        if matches!(b.act, Action::Hang | Action::Hold | Action::Drop) {
            return;
        }
        let hit = if near(b, p) { drawing.pick(r, p) } else { None };
        if let Some(h) = hit {
            self.swing = Swing::default();
            if hair(h.part) || TAILS.contains(&h.part) {
                if t - self.pat_last > 0.16 || t - self.pat_start > 0.84 {
                    self.pat_length = 0.;
                    self.pat_start = t;
                }
                self.pat_last = t;
                if self.v.length() < 2.2 && d.x.abs() > d.y.abs() * 1.3 {
                    self.pat_length += d.length();
                    if self.pat_length > 0.18 && t - self.pat_start > 0.16 {
                        b.respond(Intent::Pat);
                        self.pat_length = 0.;
                        self.pat_start = t;
                    }
                }
            }
        } else if (self.last_call == 0. || t - self.last_call > 1.2) && self.swing.push(p, t, None)
        {
            b.respond(Intent::Call);
            self.last_call = t;
        }
    }
}
