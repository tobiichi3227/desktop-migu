//! Secondary motion in the final 3D actor frame. The GLB poses supply the
//! guide and cross sections. Only the two hanging panels can be deformed here.
use crate::{
    brain::{Action, Brain, DT, ease},
    contact::Contacts,
    physics::{Capsule, GRAVITY, H, Interval},
    render::{Drawing, TailTip},
    rig::{Hit, Rig, TAILS},
};
use glam::{Quat, Vec2, Vec3};

const LINKS: usize = 8;
const N: usize = LINKS + 1;
type Curve = [Vec3; N];
const FIRST: usize = 2; // root and first half-bone are sewn to the clasp

// Interleave midpoints so the thick end can curl without hinging at a joint.
fn guide(j: [Vec3; 5]) -> Curve {
    std::array::from_fn(|i| {
        let k = i / 2;
        if i % 2 == 0 {
            return j[k];
        }
        let a = j[k];
        let b = j[k + 1];
        let before = if k == 0 { a + a - b } else { j[k - 1] };
        let after = if k == 3 { b + b - a } else { j[k + 2] };
        (a + b) * 0.5 + ((a - before) - (after - b)) * 0.0625
    })
}
fn sample(p: &Curve, t: f32) -> Vec3 {
    let i = (t as usize).min(LINKS - 1);
    p[i].lerp(p[i + 1], t - i as f32)
}
fn tangent(p: &Curve, k: usize) -> Vec3 {
    (p[(k + 1).min(LINKS)] - p[k.saturating_sub(1)])
        .try_normalize()
        .unwrap_or(Vec3::NEG_Y)
}
// Transport the frame along neighbouring tangents. Computing an
// independent shortest arc at each ring flips the cloth when the tip is
// lifted through 180 degrees and the old and new tangents oppose each other.
fn frames(rest: &Curve, curve: &Curve) -> [Quat; N] {
    let mut turns = [Quat::IDENTITY; N];
    for k in FIRST..N {
        let prev = turns[k - 1];
        let from = prev * tangent(rest, k);
        let to = tangent(curve, k);
        turns[k] = (Quat::from_rotation_arc(from.normalize(), to) * prev).normalize();
    }
    turns
}
fn bend_towards(from: Vec3, to: Vec3, limit: f32) -> Vec3 {
    let dot = from.dot(to).clamp(-1., 1.);
    if dot >= limit.cos() {
        return to;
    }
    let bend = (to - dot * from)
        .try_normalize()
        .unwrap_or_else(|| from.any_orthonormal_vector());
    from * limit.cos() + bend * limit.sin()
}
struct Grip {
    t: f32,
    offset: Vec3,
    cursor: Vec2,
}
struct Tail {
    part: usize,
    joints: [usize; 5],
    // The vertex's longitudinal address never changes when the actor turns.
    along: Vec<f32>,
    // A narrow band of cloth at the bottom seam, in material coordinates.
    rim: Vec<usize>,
    base: Vec<Vec3>,
    rest: Curve,
    pos: Curve,
    shown: Curve,
    velocity: Curve,
    initialized: bool,
    recover: f32,
    tension: f32,
}
impl Tail {
    fn new(r: &Rig, side: usize) -> Self {
        let part = TAILS[side];
        let suffix = ["L", "R"][side];
        let joints: [usize; 5] = std::array::from_fn(|k| {
            let name = if k == 4 {
                format!("Tail.04.{suffix} end")
            } else {
                format!("Tail.0{}.{suffix}", k + 1)
            };
            r.id(&name)
        });
        let range = r.parts[part].vertices.clone();
        let base = vec![Vec3::ZERO; range.len()];
        // Longitudinal material coordinate of the original sewn panels.
        // Measure along the unscaled skeleton, including the unskinned tip marker.
        let mut bind_pose = r.rest.clone();
        for node in &mut bind_pose.nodes {
            node.s = Vec3::ONE;
        }
        let bind = r.globals(&bind_pose);
        let axis = guide(joints.map(|j| bind[j].w_axis.truncate()));
        let hem = r.skin[range.clone()]
            .iter()
            .map(|w| w.bind.y)
            .fold(f32::MAX, f32::min);
        let rim = range
            .clone()
            .filter(|&i| r.skin[i].bind.y < hem + 0.068)
            .collect();
        let along = r.skin[range]
            .iter()
            .map(|v| {
                let k = axis.partition_point(|x| x.y > v.bind.y).clamp(1, LINKS);
                (k - 1) as f32
                    + ((axis[k - 1].y - v.bind.y) / (axis[k - 1].y - axis[k].y)).clamp(0., 1.)
            })
            .collect();
        Self {
            part,
            joints,
            along,
            rim,
            base,
            rest: [Vec3::ZERO; N],
            pos: [Vec3::ZERO; N],
            shown: [Vec3::ZERO; N],
            velocity: [Vec3::ZERO; N],
            initialized: false,
            recover: 0.,
            tension: 0.,
        }
    }
    // Use the skinned, collision-resolved seam. Probing the whole tail
    // along a ray can jump to an unrelated fold when the tip curls back.
    fn tip(&self, points: &[Vec3], floor: f32) -> TailTip {
        let rim = || self.rim.iter().map(|&i| points[i].truncate());
        let center = rim().sum::<Vec2>() / self.rim.len() as f32;
        let mut normal = (center - self.shown[LINKS - 2].truncate())
            .try_normalize()
            .unwrap_or(Vec2::NEG_Y);
        // Near the floor the free contour is the outer side of the tuft.
        let side = (center.x - self.shown[0].x).signum();
        let ground = 1. - ease(center.y - floor, 0.065, 0.24);
        if normal.y < 0. {
            normal = normal.lerp(Vec2::X * side, ground).normalize_or_zero();
        }
        let extent = rim().map(|q| (q - center).dot(normal)).fold(0., f32::max);
        TailTip {
            edge: center + normal * extent,
            normal,
        }
    }
    fn grip(&self, r: &Rig, hit: Hit, cursor: Vec2) -> Grip {
        let start = r.parts[self.part].vertices.start;
        let mut t = 0.;
        let mut original = Vec3::ZERO;
        for i in 0..3 {
            let index = r.indices[hit.tri + i] as usize - start;
            t += self.along[index] * hit.bary[i];
            original += self.base[index] * hit.bary[i];
        }
        let t = t.min(LINKS as f32);
        Grip {
            t,
            offset: original - sample(&self.rest, t),
            cursor,
        }
    }

    // Pull the selected material point, including its distance from the
    // centreline. The available slack can bow out in depth when lifted.
    fn pull(&self, p: &mut Curve, grip: &Grip) {
        let t = grip.t;
        if t <= 1. {
            return;
        }
        let center = sample(p, t);
        let k = (t as usize).min(LINKS - 1);
        let turns = frames(&self.rest, p);
        let rotation = turns[k].lerp(turns[k + 1], t - k as f32);
        let correction = (rotation * grip.offset - grip.offset)
            .truncate()
            .clamp_length_max(0.11);
        let dest = grip.cursor - grip.offset.truncate() - correction * 0.6;
        let root = p[1];
        let original = sample(&self.rest, t) - self.rest[1];
        let reach = original.length();
        let target = (dest - root.truncate()).clamp_length_max(reach * 1.03);
        let slack = (reach * reach - target.length_squared()).max(0.).sqrt();
        let drape = ease(slack / reach.max(0.001), 0.28, 0.78);
        // A short length above a mid-panel grip has very little room to bow.
        // Keep its tangent near horizontal to let the length below hang free.
        let bow = ease(t, 3.95, 6.95) * drape;
        let z = (original.z / 0.064).clamp(-1., 1.) * slack * (1. - 0.37 * bow);
        let span = target.extend(z);
        let axis = span.normalize_or_zero();
        let down = Vec3::new(0., -1., -0.46);
        let bend = (down - axis * down.dot(axis)).normalize_or_zero();
        let sag = 0.30 * slack * bow;
        let offset = root + span - center;
        for (j, pt) in p.iter_mut().enumerate().skip(FIRST) {
            let w = (j - 1) as f32 / (t - 1.);
            let influence = if w > 1. {
                (1. - (j as f32 - t) * 0.61).max(0.)
            } else {
                w
            };
            *pt += offset * Vec3::new(0.68, 0.68, 0.53) * influence;
            if w < 1. {
                let wave = (w * std::f32::consts::PI).sin();
                let curve = root + span * w + bend * sag * wave;
                *pt = pt.lerp(curve, 0.20 * wave);
            }
        }
        // Beyond the contact there is no pull. The loose end hangs from the
        // fingers, even if the segment leading into the grip points up.
        for j in FIRST..N {
            let weight = (j as f32 - t).clamp(0., 1.);
            let length = self.rest[j].distance(self.rest[j - 1]);
            let hanging = p[j - 1] + Vec3::NEG_Y * length;
            p[j] = p[j].lerp(hanging, 0.13 * weight);
        }
    }
    fn project(
        &self,
        p: &mut Curve,
        rest: &Curve,
        caps: &[Capsule],
        grip: Option<&Grip>,
        b: &Brain,
        iterations: usize,
    ) {
        let lengths: [f32; N] =
            std::array::from_fn(|i| rest[i].distance(rest[i.saturating_sub(1)]));
        p[..FIRST].copy_from_slice(&rest[..FIRST]);
        for _ in 0..iterations {
            if let Some(grip) = grip {
                self.pull(p, grip);
            }
            for i in FIRST..LINKS {
                let bend =
                    (p[i - 1] + p[i + 1] - 2. * p[i]) - (rest[i - 1] + rest[i + 1] - 2. * rest[i]);
                p[i] += bend * if grip.is_some() { 0.14 } else { 0.023 };
            }
            // Distance constraints run in both directions so an end pull
            // redistributes tension, rather than scaling the last segment.
            for i in (FIRST..N).rev().chain(FIRST..N) {
                let edge = p[i] - p[i - 1];
                let len = edge.length();
                let delta = edge * (1. - lengths[i] / len.max(1e-6));
                if i == FIRST {
                    p[i] -= delta;
                } else {
                    p[i] -= delta * 0.5;
                    p[i - 1] += delta * 0.5;
                }
            }
            for i in FIRST..N {
                let u = i as f32 / LINKS as f32;
                let radius = 0.085 + 0.111 * ease(u, 0.18, 0.86);
                let cursor = grip.is_some();
                let clearance = if cursor { 1. } else { self.recover };
                let limit = (0.48 + 1.58 * clearance) * u;
                let mut x = rest[i] + (p[i] - rest[i]).clamp_length_max(limit);
                for (k, &c) in caps.iter().enumerate() {
                    let skin = c.radius + radius + if k == 0 { 0.106 } else { 0.039 };
                    let min = skin.min(rest[i].distance(c.closest(rest[i])));
                    let dv = x - c.closest(x);
                    if dv.length_squared() < min * min {
                        x += dv.normalize_or_zero() * (min - dv.length());
                    }
                }
                // The sole of a long panel is rounded, not a full sphere.
                let foot = if i == LINKS { 0.061 } else { radius * 0.76 };
                x.y = x.y.clamp(
                    (b.floor() + foot).min(rest[i].y),
                    (b.limits.y - radius).max(rest[i].y),
                );
                let wall = (b.limits.x - radius).max(rest[i].x.abs());
                x.x = x.x.clamp(-wall, wall);
                p[i] = x;
            }
            // Bound the bend radius and preserve arc length even on a teleport.
            for i in FIRST..N {
                let old = (p[i - 1] - p[i - 2]).normalize_or_zero();
                let dir = (p[i] - p[i - 1]).try_normalize().unwrap_or(old);
                let axis = bend_towards(old, dir, if i < 4 { 0.63 } else { 0.45 });
                p[i] = p[i - 1] + axis * lengths[i];
            }
        }
    }
    // In a sideways or upside-down carry, the neutral curve itself has to
    // sag. Otherwise the return springs would point the ends at the ceiling.
    fn drape(rest: &Curve, head: Capsule, weight: f32) -> Curve {
        let axis = (rest[LINKS] - rest[0]).normalize_or_zero();
        let weight = ease(axis.y, -0.87, 0.25) * weight;
        if weight == 0. {
            return *rest;
        }
        let away = rest[0] - head.closest(rest[0]);
        let outward = Vec3::new(away.x, 0.18 * away.y, away.z)
            .try_normalize()
            .unwrap_or(Vec3::X);
        let mut dir = (rest[1] - rest[0]).normalize();
        let mut result = *rest;
        for i in FIRST..N {
            let edge = rest[i] - rest[i - 1];
            let goal = outward
                .lerp(Vec3::NEG_Y, ease(i as f32, 1., 5.6))
                .normalize();
            let target = edge
                .normalize()
                .lerp(goal, weight)
                .try_normalize()
                .unwrap_or(outward);
            dir = bend_towards(dir, target, if i < 4 { 0.62 } else { 0.43 });
            result[i] = result[i - 1] + dir * edge.length();
        }
        result
    }
    fn advance(
        &mut self,
        old_rest: &Curve,
        caps: &[Capsule],
        grip: Option<&Grip>,
        interval: Interval<'_>,
        prev_head: Capsule,
    ) {
        let Interval { brain: b, steps } = interval;
        let dt = steps as f32 * H;
        if grip.is_some() {
            self.recover = 1.;
        } else {
            self.recover = (self.recover - 2.3 * dt).max(0.);
        }
        let mut next = self.pos;
        // Gravity is in world space, also during a spin. At speed the
        // neutral bend opens out as tension in the sewn panel increases.
        let omega = b.spin.angular_velocity().abs();
        // A sleeping panel is supported by the ground along its length.
        // Fade the suspended sag into that supported shape as the head
        // settles, and lift the constraint immediately for a fingertip tug.
        let supported = if b.act == Action::Lie {
            ease(b.t, 0.29, 1.16) * (1. - self.recover)
        } else {
            0.
        };
        let drape = (1. - supported) * GRAVITY / (GRAVITY + 0.44 * omega * omega);
        let past = Self::drape(old_rest, prev_head, drape);
        let goal = Self::drape(&self.rest, caps[0], drape);
        let mut old = past;
        let carry = ease(omega, 1.5, 11.);
        for sub in 1..=steps {
            let t = sub as f32 / steps as f32;
            let mut base = goal;
            base[0] = past[0].lerp(goal[0], t);
            for i in 1..N {
                let segment = goal[i] - goal[i - 1];
                let direction = (past[i] - past[i - 1])
                    .lerp(segment, t)
                    .try_normalize()
                    .unwrap_or_else(|| segment.normalize());
                base[i] = base[i - 1] + direction * segment.length();
            }
            let before = next;
            for i in FIRST..N {
                let w = 1. - i as f32 / LINKS as f32;
                let loose = grip.is_some_and(|g| i as f32 > g.t + 0.5);
                let spring = if loose { 4. } else { 42. + 116. * w * w };
                let drag = 6.7 + 6.4 * w;
                let gravity = Vec3::NEG_Y * GRAVITY;
                let anchor_v = (base[i] - old[i]) / H;
                // Damping follows the moving seam, never a rotation of
                // the entire loose panel. The tip keeps its world velocity.
                let relative = self.velocity[i] - anchor_v * (0.20 * w + 0.62 * carry);
                let force = (base[i] - next[i]) * spring + gravity - relative * drag;
                next[i] += (self.velocity[i] + force * H) * H;
            }
            self.project(
                &mut next,
                &base,
                caps,
                grip,
                b,
                if grip.is_some() { 6 } else { 3 },
            );
            for i in FIRST..N {
                self.velocity[i] = ((next[i] - before[i]) / H).clamp_length_max(4.6 + 1.6 * omega);
            }
            old = base;
        }
        if supported > 0. {
            // Estimate clearance from the actual rounded hem, not the
            // radius of an upright chain. Friction removes the residual
            // sliding impulse so the tips don't keep sweeping during sleep.
            let fall = self
                .base
                .iter()
                .zip(&self.along)
                .filter(|(_, t)| **t > 1.5)
                .map(|(v, t)| (v.y - b.floor()) / ease(*t, 1., LINKS as f32))
                .fold(0.36, f32::min)
                .max(0.);
            let stick = 1. - (1. - supported).powf(steps as f32 / 6.);
            for (i, point) in next.iter_mut().enumerate().skip(FIRST) {
                let ground = self.rest[i] - Vec3::Y * fall * ease(i as f32, 1., LINKS as f32);
                *point = point.lerp(ground, stick);
                self.velocity[i] *= 1. - stick;
            }
        }
        self.pos = next;
    }
    // Tension runs from the sewn root to the actual picked ring. Below
    // the fingers, turn back towards gravity with a finite bend radius.
    fn loaded(rest: &Curve, t: f32, lift: f32, down_direction: Vec3) -> Curve {
        let mut p = *rest;
        let mut last = (p[1] - p[0]).normalize();
        let side = Vec3::new(last.x, 0., last.z)
            .try_normalize()
            .unwrap_or(Vec3::X);
        for i in FIRST..N {
            let link = rest[i] - rest[i - 1];
            let free = i as f32 - t;
            let start = link.normalize();
            // Cut across the outside of the head before the turn. The
            // dangling length goes around the fingers, not through the grip.
            let angle = start.y.clamp(-1., 1.).acos();
            let swing = angle * (1. - lift);
            let down = ease(free + 1.55 - 1.48 * ease(t, 5., 7.9), 0., 3.2);
            let theta = swing + (std::f32::consts::PI - swing) * down;
            let bent = side * theta.sin() + Vec3::Y * theta.cos();
            // Only the links beyond the fingers can fall freely.
            let desired = bent
                .lerp(down_direction, 0.83 * ease(free, 0.55, 2.7))
                .try_normalize()
                .unwrap_or(bent);
            let desired = start
                .lerp(desired, ease(lift, 0., 0.28))
                .try_normalize()
                .unwrap_or(side);
            last = bend_towards(last, desired, if i < 4 { 0.56 } else { 0.45 });
            p[i] = p[i - 1] + last * link.length();
        }
        p
    }

    fn skin(&self, curve: &Curve, out: &mut [Vec3]) {
        let turns = frames(&self.rest, curve);
        for ((dst, &src), &t) in out.iter_mut().zip(&self.base).zip(&self.along) {
            if t <= 1. {
                *dst = src;
                continue;
            }
            // A quadratic B-spline blends three adjacent frames. Apply one
            // rotation to the cross section so tight bends retain their volume.
            let k = t.round() as usize;
            let u = t - k as f32;
            let next = (k + 1).min(LINKS);
            let left = 0.5 * (0.5 - u).powi(2);
            let right = 0.5 * (0.5 + u).powi(2);
            let centre = |p: &Curve| p[k - 1] * left + p[k] * (1. - left - right) + p[next] * right;
            let q = turns[k]
                .lerp(turns[k - 1], left / (1. - right))
                .lerp(turns[next], right);
            let point = centre(curve) + q * (src - centre(&self.rest));
            *dst = src.lerp(point, ease(t, 1., 1.6));
        }
    }
    fn present(
        &mut self,
        r: &Rig,
        d: &mut Drawing,
        contacts: &mut Contacts,
        target: Curve,
        b: &Brain,
    ) {
        let range = r.parts[self.part].vertices.clone();
        let mut valid = self.rest;
        let mut min = 0.;
        let mut max = 1.;
        // Validate actual curved cloth as well as the collision capsules.
        for attempt in 0..6 {
            let w = if attempt == 0 { 1. } else { (min + max) * 0.5 };
            let candidate = std::array::from_fn(|i| self.rest[i].lerp(target[i], w));
            self.skin(&candidate, &mut d.points[range.clone()]);
            let inside = d.points[range.clone()].iter().all(|p| {
                p.x.abs() <= b.limits.x && p.y >= b.floor() - 0.00001 && p.y <= b.limits.y
            });
            if inside && contacts.tail_clear(r, &d.points, self.part) {
                valid = candidate;
                min = w;
                if attempt == 0 {
                    break;
                }
            } else {
                max = w;
            }
        }
        if min < 1. {
            self.skin(&valid, &mut d.points[range]);
            contacts.refresh_tail(&d.points, self.part);
        }
        self.shown = valid;
    }
}

pub struct Tails {
    sides: [Tail; 2],
    body_bounds: (Vec2, Vec2),
    previous_head: Option<Capsule>,
}
impl Tails {
    pub fn new(r: &Rig) -> Self {
        Self {
            sides: [Tail::new(r, 0), Tail::new(r, 1)],
            body_bounds: (Vec2::ZERO, Vec2::ZERO),
            previous_head: None,
        }
    }
    fn held(&self, b: &Brain) -> Option<(usize, Hit)> {
        let hit = b.hold?;
        let index = TAILS.iter().position(|&part| part == hit.part)?;
        Some((index, hit))
    }
    pub fn clasp(&self, b: &Brain) -> Option<usize> {
        self.held(b).map(|(side, _)| self.sides[side].joints[0])
    }

    // Pose the loaded panel before translating the actor. The caller then
    // places the exact deformed triangle (not its bone) at the cursor.
    pub fn support(
        &mut self,
        r: &Rig,
        points: &mut [Vec3],
        interval: Interval<'_>,
        contacts: &mut Contacts,
        project: impl Fn(usize) -> Vec3,
    ) {
        let Interval { brain: b, steps } = interval;
        let dt = steps as f32 * H;
        let Some((index, hit)) = self.held(b) else {
            return;
        };
        let tail = &mut self.sides[index];
        let range = r.parts[hit.part].vertices.clone();
        tail.base.copy_from_slice(&points[range.clone()]);
        tail.rest = guide(tail.joints.map(project));
        let cursor = b.pointer.unwrap_or(hit.pos.truncate());
        let grip = tail.grip(r, hit, cursor);
        // Tension acts along the rotating line from the body to the pin.
        // Choosing the bend side in screen space would flip it twice per
        // revolution and move the entire doll across the gripped triangle.
        let turn = Quat::from_rotation_z(b.spin.angle - b.sway);
        let rest = tail.rest.map(|v| turn.conjugate() * v);
        let up = turn * Vec3::Y;
        let floor = points.iter().map(|p| p.dot(up)).fold(f32::MAX, f32::min);
        let y = hit.position(r, points).dot(up);
        let omega = b.spin.angular_velocity().abs();
        let spinning = omega > 1.5;
        let down = turn.conjugate()
            * (Vec3::NEG_Y * GRAVITY - b.spin.acceleration.clamp_length_max(16.).extend(0.) * 0.35)
                .normalize();
        let budget = y + (cursor.y + floor - y).max(0.) * 0.72;
        contacts.refresh(points);
        let mut best = tail.rest;
        let mut lo = 0.;
        // The pointer passes the floor twice per turn. Once the panel
        // carries the doll, hold its tension through that entire arc.
        let mut hi = if spinning {
            let radial = (0.40 + 0.25 * ease(omega, 1.5, 15.) - 0.09 * down.y).clamp(0., 1.);
            tail.tension + (radial - tail.tension) * (1. - (-4. * dt).exp())
        } else {
            ease(b.t + DT * 0.5, 0., 0.30).min(tail.tension + 3.24 * dt)
        };
        for attempt in 0..7 {
            let lift = if attempt == 0 { hi } else { (lo + hi) * 0.5 };
            let curve = Tail::loaded(&rest, grip.t, lift, down).map(|v| turn * v);
            tail.skin(&curve, &mut points[range.clone()]);
            if (spinning
                || lift <= tail.tension - 2.28 * dt
                || hit.position(r, points).dot(up) <= budget)
                && contacts.tail_clear(r, points, hit.part)
            {
                lo = lift;
                best = curve;
                if attempt == 0 {
                    break;
                }
            } else {
                hi = lift;
            }
        }
        tail.skin(&best, &mut points[range]);
        tail.shown = best;
        tail.tension = lo;
    }

    pub fn tick(
        &mut self,
        r: &Rig,
        d: &mut Drawing,
        interval: Interval<'_>,
        caps: &[Capsule],
        contacts: &mut Contacts,
        project: impl Fn(usize) -> Vec3,
    ) {
        let b = interval.brain;
        let prev_head = self.previous_head.replace(caps[0]).unwrap_or(caps[0]);
        let mut lo = Vec2::splat(f32::MAX);
        let mut hi = Vec2::splat(f32::MIN);
        for (i, part) in r.parts.iter().enumerate() {
            if TAILS.contains(&i) {
                continue;
            }
            for pt in &d.points[part.vertices.clone()] {
                lo = lo.min(pt.truncate());
                hi = hi.max(pt.truncate());
            }
        }
        self.body_bounds = (lo, hi);
        contacts.refresh(&d.points);
        for tail in &mut self.sides {
            if b.hold.is_some_and(|h| h.part == tail.part) {
                let shift = project(tail.joints[0]) - tail.shown[0];
                tail.shown = tail.shown.map(|v| v + shift);
                for i in FIRST..N {
                    tail.velocity[i] = ((tail.shown[i] - tail.pos[i])
                        / (interval.steps as f32 * H))
                        .clamp_length_max(5.);
                }
                tail.pos = tail.shown;
                tail.rest = guide(tail.joints.map(&project));
                tail.recover = 1.;
                continue;
            }
            tail.tension = 0.;
            let old_rest = tail.rest;
            tail.rest = guide(tail.joints.map(&project));
            let panel = &mut d.points[r.parts[tail.part].vertices.clone()];
            let bottom = panel.iter().map(|v| v.y - b.floor()).fold(0., f32::min);
            if bottom < 0. {
                // Distribute the pressure over the padded hem. The rest
                // curve and cloth must agree before simulation and picking.
                let span = 0.38 - 1.6 * bottom;
                for v in panel.iter_mut().chain(&mut tail.rest) {
                    v.y -= bottom * (1. - ease(v.y - b.floor() - bottom, 0., span));
                }
            }
            tail.base.copy_from_slice(panel);
            if !tail.initialized || b.clock == 0. {
                tail.initialized = true;
                tail.pos = tail.rest;
                tail.shown = tail.rest;
                if bottom < 0. {
                    contacts.refresh_tail(&d.points, tail.part);
                }
                continue;
            }
            let grip = b
                .tail_grip
                .filter(|hit| hit.part == tail.part)
                .zip(b.pointer)
                .map(|(hit, q)| tail.grip(r, hit, q));
            tail.advance(&old_rest, caps, grip.as_ref(), interval, prev_head);
            tail.present(r, d, contacts, tail.pos, b);
            tail.pos = tail.shown;
        }
        self.finish(r, d, b.floor());
    }
    pub fn drag(
        &mut self,
        r: &Rig,
        d: &mut Drawing,
        b: &Brain,
        caps: &[Capsule],
        contacts: &mut Contacts,
    ) -> bool {
        let Some((hit, cursor)) = b.tail_grip.zip(b.pointer) else {
            return false;
        };
        let tail = &mut self.sides[usize::from(hit.part == TAILS[1])];
        let grip = tail.grip(r, hit, cursor - d.shift);
        // Reproject from the last fixed simulation step. Mouse event rate
        // must not integrate gravity or advance the other tail.
        let mut next = tail.pos;
        tail.project(&mut next, &tail.rest, caps, Some(&grip), b, 18);
        tail.present(r, d, contacts, next, b);
        self.finish(r, d, b.floor());
        true
    }
    pub fn relocate(&mut self, by: Vec3) {
        for tail in &mut self.sides {
            for v in tail
                .base
                .iter_mut()
                .chain(&mut tail.rest)
                .chain(&mut tail.pos)
                .chain(&mut tail.shown)
            {
                *v += by;
            }
        }
        if let Some(head) = &mut self.previous_head {
            head.relocate(by);
        }
        self.body_bounds.0 += by.truncate();
        self.body_bounds.1 += by.truncate();
    }
    pub fn release(&mut self, part: usize) {
        for tail in &mut self.sides {
            if tail.part == part {
                tail.recover = 1.;
                tail.pos = tail.shown;
                for v in &mut tail.velocity {
                    *v = v.clamp_length_max(1.5);
                }
            }
        }
    }
    fn finish(&self, r: &Rig, d: &mut Drawing, floor: f32) {
        d.tips = self.sides.each_ref().map(|tail| tail.tip(&d.points, floor));
        let (mut lo, mut hi) = self.body_bounds;
        for part in TAILS {
            for q in &d.points[r.parts[part].vertices.clone()] {
                lo = lo.min(q.truncate());
                hi = hi.max(q.truncate());
            }
        }
        let shift = d.shift;
        d.finish_pose(lo, hi);
        d.shift = shift;
    }
}
