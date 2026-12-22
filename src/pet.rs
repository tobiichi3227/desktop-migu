#[cfg(target_os = "linux")]
#[path = "ambient.rs"]
pub mod ambient;

use crate::{
    acting::{Acting, Animator},
    brain::{Action::*, Brain, DT, beat, ease},
    contact::Contacts,
    gesture::Gesture,
    physics::{Capsule, H, Physics, SUBSTEPS},
    render::Drawing,
    rig::*,
    staging::{Direction, camera},
    voice::Voice,
};
use glam::{Mat4, Vec2, Vec3};

pub struct Pet {
    pub brain: Brain,
    #[cfg(target_os = "linux")]
    playback: Option<ambient::Playback>,
    #[cfg(target_os = "linux")]
    pub cached: Option<ambient::Frame>,
    pub voice: Voice,
    pub effects: crate::effects::Effects,
    pub pointer: Gesture,
    // Only published drawings are painted or picked. The working mesh
    // follows input between exposures, including a grab and release that
    // both happen before the next drawing.
    pub drawing: Drawing,
    live: Drawing,
    // The last hand movement can arrive in the same event as the release.
    pending_drag: Vec2,
    live_capsules: Vec<Capsule>,
    animator: Animator,
    cel: Option<(u64, Acting)>,
    // Number of 120 Hz steps already integrated in this drawing.
    simulated: usize,
    fall_base: Option<f32>,
    suspension: crate::suspension::Suspension,
    physics: Physics,
    tails: crate::tails::Tails,
    contacts: Contacts,
    pub collisions: Vec<(usize, usize)>,
    pub frame: u64,
    pub dropped: u64,
    bank: f32,
    // Anchor and root of the last posed frame, before any live translation.
    posed_origin: Vec2,
    posed_turn: f32,
    scratch: Vec<Vec3>,
}
impl Pet {
    pub fn new(r: &Rig, seed: u64, limits: Vec2) -> Self {
        let mut p = Self {
            brain: Brain::new(seed, limits),
            #[cfg(target_os = "linux")]
            playback: None,
            #[cfg(target_os = "linux")]
            cached: None,
            voice: Voice::new(seed),
            effects: Default::default(),
            pointer: Gesture::default(),
            drawing: Drawing::new(r),
            live: Drawing::new(r),
            pending_drag: Vec2::ZERO,
            live_capsules: vec![],
            animator: Animator::default(),
            cel: None,
            simulated: 0,
            fall_base: None,
            suspension: Default::default(),
            physics: Physics::new(r),
            tails: crate::tails::Tails::new(r),
            contacts: Contacts::new(r),
            collisions: vec![],
            frame: 0,
            dropped: 0,
            bank: 0.,
            posed_origin: Vec2::ZERO,
            posed_turn: 0.,
            scratch: vec![Vec3::ZERO; r.skin.len()],
        };
        p.pose(r);
        p
    }
    #[cfg(test)]
    pub fn physics_drawing(&self) -> &Drawing {
        &self.live
    }
    #[cfg(target_os = "linux")]
    pub fn enable_playback(&mut self, r: &Rig, enabled: bool) {
        if enabled {
            self.playback.get_or_insert_default();
        } else {
            self.playback = None;
            if self.cached.is_some() {
                self.pose(r);
            }
        }
    }
    pub fn playing_cached(&self) -> bool {
        #[cfg(target_os = "linux")]
        return self.cached.is_some();
        #[cfg(not(target_os = "linux"))]
        false
    }
    /// Process every input, but only expose the result on the drawing clock.
    pub fn moved(&mut self, r: &Rig, q: Vec2, t: f32) -> bool {
        #[cfg(target_os = "linux")]
        if self.cached.is_some() && crate::gesture::near(&self.brain, q) {
            self.enable_playback(r, false);
        }
        let b = &mut self.brain;
        let d = &mut self.live;
        self.pointer.moved(q, t, b, r, &self.drawing);
        if self
            .tails
            .drag(r, d, b, &self.live_capsules, &mut self.contacts)
        {
            return true;
        }
        self.follow(r, q)
    }
    /// Same, for pointer motion extrapolated from a global device rather
    /// than delivered over a surface.
    pub fn moved_remote(&mut self, r: &Rig, q: Vec2, delta: Vec2, t: f32) -> bool {
        let b = &mut self.brain;
        let d = &mut self.live;
        self.pointer.moved_remote(q, delta, t, b);
        if self
            .tails
            .drag(r, d, b, &self.live_capsules, &mut self.contacts)
        {
            return true;
        }
        self.follow(r, q)
    }
    fn follow(&mut self, r: &Rig, q: Vec2) -> bool {
        let b = &mut self.brain;
        let d = &mut self.live;
        let grip = |drawing: &Drawing| match b.act {
            Hold => b
                .hold
                .map(|hit| hit.position(r, &drawing.points).truncate()),
            Hang => drawing.pin,
            _ => None,
        };
        let Some(anchor) = grip(d) else {
            return false;
        };
        let (lo, hi) = d.rotated_bounds();
        let shift = confine(q - (d.screen_point(anchor) - d.shift), lo, hi, b.limits);
        // Record the new root immediately. A release can arrive before the
        // next pose, even in the same frame as the initial grab.
        b.x = d.screen_point(self.posed_origin).x - d.shift.x + shift.x;
        b.y = (lo.y + shift.y).max(0.);
        let changed = d.shift != shift;
        d.shift = shift;
        if let Some(shown) = grip(&self.drawing) {
            self.pending_drag = d.screen_point(anchor) - self.drawing.screen_point(shown);
        }
        changed
    }
    /// Slide the current drawing along with the window she sits on. The next
    /// drawing starts from the brain, which has already moved.
    pub fn ride(&mut self, by: Vec2) {
        self.drawing.shift += by;
    }
    /// Apply the latest hand movement once, even if the grip has since ended.
    pub fn stick(&mut self) -> Vec2 {
        let by = std::mem::take(&mut self.pending_drag);
        if by == Vec2::ZERO {
            return Vec2::ZERO;
        }
        // The displayed pose can extend further than the live mesh.
        let (lo, hi) = self.drawing.rotated_bounds();
        let before = self.drawing.shift;
        self.drawing.shift = confine(before + by, lo, hi, self.brain.limits);
        self.drawing.shift - before
    }
    pub fn button(&mut self, r: &Rig, down: bool, t: f32) {
        if down {
            #[cfg(target_os = "linux")]
            self.enable_playback(r, false);
            let hit = self.brain.pointer.and_then(|q| self.drawing.pick(r, q));
            self.pointer.press(t, &mut self.brain, hit, 0.);
        } else {
            if let Some(hit) = self.brain.tail_grip {
                self.tails.release(hit.part);
            }
            if let Some(q) = self.pointer.settle(t, &mut self.brain, true) {
                self.follow(r, q);
            }
            self.pointer.release(t, &mut self.brain);
        }
    }
    pub fn cancel(&mut self) {
        if let Some(hit) = self.brain.tail_grip {
            self.tails.release(hit.part);
        }
        self.pointer.cancel(&mut self.brain);
    }
    /// Carry every world-space position to a new origin. Velocities, the pose
    /// and the grip are untouched, so nothing moves on screen.
    pub fn relocate(&mut self, by: Vec2) {
        let offset = by.extend(0.);
        self.brain.relocate(by);
        self.pointer.relocate(by);
        self.drawing.relocate(by);
        self.live.relocate(by);
        self.contacts.refresh(&self.live.points);
        for capsule in &mut self.live_capsules {
            capsule.relocate(offset);
        }
        self.posed_origin += by;
        self.physics.relocate(offset);
        self.tails.relocate(offset);
        self.effects.relocate(by.x);
    }
    // Physics can wake up between exposures without requesting a redraw.
    fn active_physics(&self) -> bool {
        let b = &self.brain;
        b.spin.orbiting()
            || b.sway.abs() > 0.001
            || self.suspension.moving()
            || b.tail_grip.is_some()
            // Between two drawings an ordinary pose only moves in a straight
            // line, which the next drawing integrates just as finely.
            || matches!(b.act, Hold | Hang | Drop | Press | Brush)
    }
    pub fn until_next(&self) -> f32 {
        let next = (DT - self.bank).max(0.);
        if self.active_physics()
            && self
                .cel
                .as_ref()
                .is_some_and(|(serial, _)| *serial == self.brain.serial)
        {
            next.min(((self.simulated + 1) as f32 * H - self.bank).max(0.))
        } else {
            next
        }
    }
    pub fn advance(&mut self, r: &Rig, elapsed: f32, now: f32) {
        if let Some(q) = self.pointer.settle(now, &mut self.brain, false) {
            self.follow(r, q);
        }
        let mut dt = elapsed.min(0.21);
        if elapsed > 0.21 {
            self.dropped += ((elapsed - 0.21) / DT) as u64;
        }
        // Feed long frames through the same pose boundaries as short
        // frames. Never integrate again for a redraw with zero elapsed time.
        while self.bank + dt >= DT - 1e-6 {
            let interval = (DT - self.bank).min(dt);
            self.motion(interval);
            dt -= interval;
            self.bank = 0.;
            self.draw_step(r, SUBSTEPS - self.simulated);
            self.simulated = 0;
        }
        if dt <= 0. {
            return;
        }
        self.motion(dt);
        self.bank += dt;
        let n = (((self.bank + 1e-6) / H) as usize).min(SUBSTEPS - 1);
        if n > self.simulated
            && self.active_physics()
            && self
                .cel
                .as_ref()
                .is_some_and(|(serial, _)| *serial == self.brain.serial)
        {
            self.simulate(r, n - self.simulated);
            self.simulated = n;
        } else {
            self.present_roll(r);
        }
    }
    fn roll(&self) -> f32 {
        self.suspension.angle + self.brain.spin.angle - self.brain.sway
    }
    fn motion(&mut self, dt: f32) {
        if dt <= 0. {
            return;
        }
        if self.brain.act == Drop && !self.brain.manual && !self.playing_cached() {
            let origin = self.live.screen_point(self.posed_origin);
            self.fall_base.get_or_insert(origin.y - self.brain.y);
        } else {
            self.fall_base = None;
        }
        let lever = Vec2::from_angle(self.roll()).rotate(self.suspension.lever);
        self.brain.move_pin(lever, dt);
        let steps = (dt * 144.).ceil().max(1.) as usize;
        for _ in 0..steps {
            self.suspension.advance(&self.brain, dt / steps as f32);
        }
    }
    fn present_roll(&mut self, r: &Rig) {
        let angle = crate::brain::wrap(self.roll() - self.posed_turn);
        if angle.abs() < 1e-6 && self.live.rotation == Vec2::X {
            return;
        }
        let d = &mut self.live;
        let (lo, hi) = d.pose_bounds();
        let b = &self.brain;
        let anchor = match b.act {
            Hold => b.hold.map(|h| h.position(r, &d.points).truncate()),
            Hang => d.pin,
            _ => None,
        };
        d.turn(angle, anchor.unwrap_or((lo + hi) * 0.5));
        if let (Some(_), Some(q)) = (anchor, b.pointer) {
            self.follow(r, q);
        } else {
            let (a, z) = d.rotated_bounds();
            d.shift = confine(d.shift, a, z, b.limits);
        }
    }
    #[cfg(any(test, target_os = "linux"))]
    pub fn step(&mut self, r: &Rig) {
        self.motion(DT - self.bank);
        self.draw_step(r, SUBSTEPS - self.simulated);
        self.bank = 0.;
        self.simulated = 0;
    }
    fn draw_step(&mut self, r: &Rig, steps: usize) {
        self.brain.tick();
        self.voice.tick(&self.brain);
        self.frame += 1;
        self.effects
            .tick(&self.brain, self.voice.chatter || self.voice.requested_hop);
        // The recorded pose includes the doodles. Keep the clocks above live
        // and retain a recent blend source in case a gesture interrupts it.
        #[cfg(target_os = "linux")]
        if !self.active_physics()
            && let Some(player) = &mut self.playback
            && let Some(frame) = player.frame(&self.brain)
        {
            self.cached = Some(frame);
            if self.frame.is_multiple_of(8) {
                self.sample(r);
            }
            return;
        }
        self.pose_steps(r, steps);
    }
    pub fn pose(&mut self, r: &Rig) {
        self.pose_steps(r, SUBSTEPS);
    }
    fn pose_steps(&mut self, r: &Rig, steps: usize) {
        self.sample(r);
        self.simulate(r, steps);
        self.publish();
        self.effects.reposition(&self.brain, r, &mut self.drawing);
    }
    fn publish(&mut self) {
        let comics = self.drawing.comics;
        let sprites = std::mem::take(&mut self.drawing.sprites);
        self.drawing = self.live.clone();
        self.pending_drag = Vec2::ZERO;
        self.drawing.comics = comics;
        self.drawing.sprites = sprites;
    }
    fn sample(&mut self, r: &Rig) {
        let b = &self.brain;
        self.cel = Some((b.serial, self.animator.act(r, b, self.suspension.angle)));
    }
    fn simulate(&mut self, r: &Rig, steps: usize) {
        // World-space springs must not interpret the entire cached journey
        // as a single frame of acceleration when the hand approaches.
        #[cfg(target_os = "linux")]
        if self.cached.take().is_some() {
            self.physics = Physics::new(r);
            self.tails = crate::tails::Tails::new(r);
        }
        let turn = self.roll();
        let b = &mut self.brain;
        let a = &self.cel.as_ref().unwrap().1;
        let body = camera() * a.rotation(b.yaw);
        let pivot = Vec3::Y * (0.66 - 0.32 * a.pose.keys[5]);
        let delta = Vec2::from_angle(turn - self.posed_turn);
        let origin = if let Some(pin) = self.live.pin.filter(|_| matches!(b.act, Hold | Hang)) {
            pin + self.live.shift + delta.rotate(self.posed_origin - pin)
        } else {
            Vec2::new(
                b.x,
                b.y + a.height + self.fall_base.filter(|_| b.act == Drop).unwrap_or(pivot.y),
            )
        };
        self.posed_turn = turn;
        let rotation = glam::Quat::from_rotation_z(turn) * body;
        let interval = crate::physics::Interval { brain: b, steps };
        let mut moving = self
            .physics
            .solve(r, a, origin.extend(0.), rotation, pivot, interval);
        // A blink belongs to the print, not the face fabric. Preserve the
        // separate authored lid weights but never squash a cheek with them.
        self.live.blink = [moving.keys[0], moving.keys[1]];
        moving.keys[..2].fill(0.);
        let mut g = r.globals(&moving);
        let points = &mut self.live.points;
        r.deform(&moving, &g, points);
        r.bend_knees(&g, points);
        r.fit_capsules(&mut g);
        let view = Direction::for_pose(r, &g, a, b);
        self.live.face = a.face;
        self.live.speech = self.voice.mouth();
        self.live.fringe = moving.keys[3] + moving.keys[4];
        let mitts = if a.reach > 0.001 {
            let palm = |name: &str| view.apply(g[r.id(name)].transform_point3(Vec3::Y * 0.025));
            Some((palm("Hand.L") + palm("Hand.R")) * 0.5)
        } else {
            None
        };
        let stage = |mesh: &mut [Vec3]| {
            view.stage_mesh(r, mesh);
            if let Some(pin) = mitts {
                crate::contact::cuffs(r, mesh, pin.x);
            }
            crate::contact::dress(r, mesh, moving.keys[5]);
        };
        stage(points);
        // The check includes the rendered pose. Reduce just the secondary deformation
        // of a touching panel, keeping unaffected hair and cloth moving.
        let mut bad = self.contacts.posed_conflicts(r, points);
        if !bad.is_empty() {
            let base = r.globals(&a.pose);
            r.deform(&a.pose, &base, &mut self.scratch);
            r.bend_knees(&base, &mut self.scratch);
            stage(&mut self.scratch);
            // Restore the whole pressure field together, including the sewn tabs.
            let mut restore = |id: usize| {
                let range = r.parts[id].vertices.clone();
                points[range.clone()].copy_from_slice(&self.scratch[range]);
            };
            if bad.iter().any(|&(a, b)| {
                matches!(a, SKIRT | WAIST_RIBBON) || matches!(b, SKIRT | WAIST_RIBBON)
            }) {
                for id in [SLEEVES[0], SLEEVES[1], SKIN, SKIRT, VEST, WAIST_RIBBON] {
                    restore(id);
                }
            }
            for &(u, v) in &bad {
                for part in [u, v] {
                    if [TIE, BANG, 3, 4, 5, 6].contains(&part) {
                        restore(part);
                    }
                }
            }
            bad = self.contacts.posed_conflicts(r, points);
        }
        if !bad.is_empty() {
            resolve(r, points, &bad);
            if bad.iter().any(|&(a, b)| a == SKIRT || b == SKIRT) {
                crate::contact::dress(r, points, moving.keys[5]);
            }
            bad = self.contacts.posed_conflicts(r, points);
        }
        self.collisions = bad;
        let s = (1. - a.squash).clamp(0.79, 1.13);
        let scale = Vec3::new(s.sqrt().recip(), s, s.sqrt().recip());
        let free = matches!(b.act, Hold | Hang | Drop);
        let recline = if free {
            0.
        } else {
            ease(a.pitch.abs(), 0.96, 1.126)
        };
        let angle = crate::staging::recline_angle(r, points, rotation, recline);
        let actor = Mat4::from_scale_rotation_translation(
            scale,
            body * crate::acting::x(angle),
            Vec3::ZERO,
        ) * Mat4::from_translation(-pivot);
        let clasp = self
            .tails
            .clasp(b)
            .map(|id| view.apply(g[id].w_axis.truncate()));
        self.suspension.aim(r, b, points, actor, clasp);
        let actor = Mat4::from_rotation_z(self.posed_turn) * actor;
        let dent = b.dent.map(|h| {
            let pressure = if b.act == Press {
                b.compression()
            } else {
                beat(b.t, 0., 0.095, 0.38)
            };
            (actor.transform_point3(h.position(r, points)), pressure)
        });
        let pressing = b.act == Press;
        let dent_side = b.side;
        // Keep the contact on the wall as the plush recoils. A tumbling
        // throw can be moving in the opposite direction to her gaze.
        let wall = if b.act == Bump && b.t < 0.24 && b.view_angle.is_none() {
            Some((
                b.side,
                (b.bump_x - b.x) * b.side + crate::brain::BUMP_REACH,
                1.,
            ))
        } else {
            b.rebound.filter(|hit| b.t - hit.at < 0.22).map(|hit| {
                (
                    hit.side,
                    (hit.point.x - b.x) * hit.side,
                    1. - ease(b.t - hit.at, 0.06, 0.22),
                )
            })
        };
        let deform = |pt: Vec3| {
            let mut q = actor.transform_point3(pt);
            if let Some((side, edge, pressure)) = wall {
                let depth = q.x * side - edge;
                if depth > -0.025 {
                    let press = if depth < 0.025 {
                        (depth + 0.025).powi(2) / 0.1
                    } else {
                        depth
                    } * pressure;
                    q.x -= side * press;
                    q.z *= 1. + 0.7 * press;
                }
            }
            if let Some((center, w)) = dent {
                let d = q - center;
                let dist = d.length_squared();
                if pressing {
                    q.y -= 0.069 * w * (-dist / 0.044).exp();
                    q.x += d.x * 0.096 * w * (-dist / 0.14).exp();
                } else {
                    let softness = (-dist / 0.012).exp() * w;
                    q.z -= 0.044 * softness;
                    q.x -= 0.028 * softness * dent_side;
                }
            }
            q
        };
        let mut low = Vec3::splat(f32::MAX);
        let mut high = Vec3::splat(f32::MIN);
        let mut bottoms = [f32::MAX; WAIST_RIBBON + 1];
        for (id, part) in r.parts.iter().enumerate() {
            let mut bottom = f32::MAX;
            for v in &mut points[part.vertices.clone()] {
                *v = deform(*v);
                bottom = bottom.min(v.y);
                low = low.min(*v);
                high = high.max(*v);
            }
            bottoms[id] = bottom;
        }
        let support = if free {
            low.y
        } else {
            let (support, overhang) = crate::staging::ground(r, points, &bottoms, a, b, recline);
            low.y = support - overhang;
            support
        };
        if self.tails.clasp(b).is_some() {
            self.tails
                .support(r, points, interval, &mut self.contacts, |id| {
                    deform(view.apply(g[id].w_axis.truncate()))
                });
            low = Vec3::splat(f32::MAX);
            high = Vec3::splat(f32::MIN);
            for &v in points.iter() {
                low = low.min(v);
                high = high.max(v);
            }
        }
        let mut offset = Vec2::new(
            b.x,
            b.y + a.height + self.fall_base.filter(|_| b.act == Drop).unwrap_or(-support),
        );
        // The caught pixel keeps its barycentric address while bones turn below it.
        let held = if b.act == Hold {
            b.hold.map(|h| h.position(r, points).truncate())
        } else if b.act == Hang {
            mitts.map(|pin| deform(pin).truncate())
        } else {
            None
        };
        if let (Some(anchor), Some(dest)) = (held, b.pointer) {
            offset = dest - anchor;
        }
        offset = confine(offset, low.truncate(), high.truncate(), b.limits);
        // A turn or an unfolding leg can move the lowest point past an
        // edge between gravity steps. Sweep that change in pose as well.
        if b.act == Drop
            && b.catch_ledge(Vec2::new(b.x, b.y), Vec2::new(offset.x, offset.y + low.y))
        {
            offset = Vec2::new(b.x, b.y - low.y);
        }
        if free {
            // Spinning moves the head off the root. The next motion sweep
            // should follow the cap, without counting the long twin tails.
            let (lo, hi) = bounds(&points[r.parts[CAP].vertices.clone()]);
            b.pose_head((lo + hi) * 0.5 - Vec2::Y * low.y, offset + Vec2::Y * low.y);
        }
        self.posed_origin = offset;
        self.live.pin = held.map(|anchor| anchor + offset);
        if held.is_some() {
            b.x = offset.x;
            b.y = (offset.y + low.y).max(0.);
        } else if b.act == Drop && !b.manual {
            self.fall_base = Some(-low.y);
            b.x = offset.x;
            b.y = (offset.y + low.y).max(0.);
        }
        for p in points.iter_mut() {
            *p += offset.extend(0.);
        }
        self.live.shift = Vec2::ZERO;
        let project = |pt| deform(view.apply(pt)) + offset.extend(0.);
        self.live_capsules = self
            .physics
            .shapes(&g)
            .into_iter()
            .map(|c| Capsule {
                a: project(c.a),
                b: project(c.b),
                radius: c.radius,
            })
            .collect();
        self.tails.tick(
            r,
            &mut self.live,
            crate::physics::Interval { brain: b, steps },
            &self.live_capsules,
            &mut self.contacts,
            |i| project(g[i].w_axis.truncate()),
        );
        // A loose panel can fold inwards against a window edge. Re-evaluate
        // the grip using its final extent, just as on an in-between frame.
        if held.is_some()
            && let Some(q) = b.pointer
        {
            self.follow(r, q);
        }
    }
}
// The same limits apply to a full animation pose and an inter-frame drag.
fn confine(offset: Vec2, lo: Vec2, hi: Vec2, limits: Vec2) -> Vec2 {
    let margin = crate::brain::SCREEN_MARGIN;
    let min = Vec2::new(-limits.x + margin, 0.) - lo;
    let max = limits - hi - Vec2::splat(margin);
    offset.clamp(min, max.max(min))
}
fn resolve(r: &Rig, p: &mut [Vec3], bad: &[(usize, usize)]) {
    for &(a, b) in bad {
        if a == SKIRT {
            let side = if b == 14 || b == 16 { 1. } else { -1. };
            for i in r.parts[SKIRT]
                .vertices
                .clone()
                .chain(r.parts[WAIST_RIBBON].vertices.clone())
            {
                let q = &mut p[i];
                let h = ease(q.x * side, -0.12, 0.10);
                q.x += 0.017 * h * side;
                q.z += 0.019 * h * q.z.signum();
            }
        } else if SLEEVES.contains(&a) {
            let side = if a == 19 { 1. } else { -1. };
            for i in r.parts[a]
                .vertices
                .clone()
                .chain(r.parts[SKIN].vertices.clone())
            {
                let h = ease(r.skin[i].bind.x * side, 0.16, 0.27);
                p[i].x += side * 0.018 * h;
                p[i].y -= if b == FACE { 0.036 * h } else { 0. };
            }
        } else if a == TIE {
            for i in r.parts[a].vertices.clone() {
                p[i].z += 0.006 * ease(0.83 - r.skin[i].bind.y, 0., 0.075);
            }
        } else if TAILS.contains(&a) || LOCKS.contains(&a) {
            let side = if a == 3 || a == 5 { 1. } else { -1. };
            for i in r.parts[a].vertices.clone() {
                let h = ease(1.3 - r.skin[i].bind.y, 0., 0.33);
                p[i].x += side * 0.02 * h;
            }
        }
    }
}
