//! View-dependent posing. Keep corrections local to this drawing, out of spring history.
use crate::{
    acting::{Acting, x, y},
    brain::{Action::*, Brain, ease},
    rig::{BODY_SCALE, BOOTS, CAP, FACE, LEGS, Rig, SKIRT, TAILS, VEST, WAIST_RIBBON},
};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::TAU;

pub struct Direction {
    head: f32,
    head_turn: Quat,
    chest: f32,
    arms: f32,
    tails: f32,
    feet: f32,
    pivot: f32,
    yaw_sin: f32,
}
fn profile(angle: f32, keys: [f32; 5]) -> f32 {
    let k = angle.abs() * 4. / std::f32::consts::PI;
    let i = (k as usize).min(3);
    keys[i] + (keys[i + 1] - keys[i]) * crate::brain::smooth(k - i as f32)
}
impl Direction {
    pub fn for_pose(r: &Rig, g: &[Mat4], a: &Acting, b: &Brain) -> Self {
        let rot = camera() * a.rotation(b.yaw);
        let axis = rot.inverse() * Vec3::Z;
        let yaw = (-axis.x).atan2(axis.z);
        let head = g[r.id("Head")];
        let view = head.to_scale_rotation_translation().1.inverse() * axis;
        let hy = (-view.x).atan2(view.z);
        let hidden = |l: &str, h: &str, width: f32| {
            let a = rot * g[r.id(l)].w_axis.truncate();
            let b = rot * g[r.id(h)].w_axis.truncate();
            1. - ease((a - b).truncate().length(), width * 0.35, width)
        };
        let hands = hidden("Hand.L", "Hand.R", 0.193 * BODY_SCALE);
        let feet = hidden("Foot.L", "Foot.R", 0.19 * BODY_SCALE);
        let rest = a.pitch.abs().cos().abs();
        let conceal = if matches!(b.act, Sulk | Flop) { 0. } else { 1. };
        let head_amt = if b.act.travels() {
            1.
        } else if matches!(b.act, Wave | Watch | Notice) {
            0.75
        } else {
            0.47
        };
        let k = (0.24 + 0.76 * rest) * Vec3::new(view.x, 0., view.z).length();
        let spread = profile(yaw, [0.018, 0.021, 0.061, 0.034, 0.052]);
        let travel = if b.act.travels() { 1. } else { 0. };
        let head_angle =
            -hy.signum() * profile(hy, [0., 0.093, 0.31, 0.042, 0.]) * k * head_amt * conceal;
        Self {
            head: head_angle,
            head_turn: y(head_angle),
            chest: -yaw.signum()
                * profile(yaw, [0., 0.041, 0.116, 0.044, 0.])
                * k
                * conceal
                * (1. - a.reach),
            arms: (0.027 + 0.14 * hands) * (1. - a.reach) * rest,
            tails: spread * (1. + hands * 0.4),
            feet: feet * travel * 0.046,
            pivot: head.w_axis.y,
            yaw_sin: yaw.sin(),
        }
    }
    pub fn apply(&self, p: Vec3) -> Vec3 {
        // Twist continuously across the neck, avoiding a hinge at the collar.
        // Shear the far side in depth to separate hands and swinging feet.
        let h = p.y - self.pivot;
        let head = ease(h, -0.048, 0.185);
        let chest = ease(h / BODY_SCALE, -0.48, -0.22);
        // Vertices above the blend share one rotation. Below it, an
        // untwisted vertex can skip the quaternion entirely.
        let mut v = if head == 1. {
            self.head_turn * p
        } else {
            let angle = self.chest * chest * (1. - head) + self.head * head;
            if angle == 0. { p } else { y(angle) * p }
        };
        let ends = ease(p.x.abs(), 0.32, 0.65);
        v.x += p.x.signum() * self.tails * ends * (1. - ease(h, 0.12, 0.66));
        v.z += p.x * self.arms * chest * (1. - head) * self.yaw_sin;
        v
    }
    pub fn stage_mesh(&self, r: &Rig, points: &mut [Vec3]) {
        for (i, part) in r.parts.iter().enumerate() {
            if let Some(side) = BOOTS.iter().position(|&id| id == i) {
                // Separate overlapping steps by translating a whole shoe.
                let shift = if side == 0 { self.feet } else { -self.feet } * 0.112;
                for pt in &mut points[part.vertices.clone()] {
                    pt.z += shift;
                }
            } else if let Some(side) = LEGS.iter().position(|&id| id == i) {
                let shift = if side == 0 { self.feet } else { -self.feet } * 0.112;
                for j in part.vertices.clone() {
                    points[j].z += shift * (1. - ease(r.skin[j].stocking_height, 0.185, 0.4));
                }
            } else if i == SKIRT || i == WAIST_RIBBON {
                // Keep the lower pleats in the same frame as the shoes when
                // seated. Only the waistband follows the chest correction.
                for j in part.vertices.clone() {
                    let follow = ease(r.skin[j].bind.y, 0.46, 0.57);
                    points[j] = points[j].lerp(self.apply(points[j]), follow);
                }
            } else {
                for pt in &mut points[part.vertices.clone()] {
                    *pt = self.apply(*pt);
                }
            }
        }
    }
}
pub fn camera() -> Quat {
    x(0.097)
}

// Align the head and hip supports in 3D. The side of the head that touches
// depends on the view and the live pose, particularly while turning over.
pub fn recline_angle(r: &Rig, points: &[Vec3], rotation: Quat, weight: f32) -> f32 {
    if weight <= 0. {
        return 0.;
    }
    let local_up = rotation.inverse() * Vec3::Y;
    let contact = |parts: [usize; 2], up: Vec3| {
        parts
            .into_iter()
            .flat_map(|part| &points[r.parts[part].vertices.clone()])
            .copied()
            .min_by(|u, v| u.dot(up).total_cmp(&v.dot(up)))
            .unwrap()
    };
    // Tilting rolls the point of contact around the head. Recheck it after
    // the first pitch adjustment, before applying either change to the rig.
    let mut angle = 0.;
    for _ in 0..2 {
        let up = x(-angle) * local_up;
        let span = contact([CAP, FACE], up) - contact([VEST, SKIRT], up);
        let slope = up.dot(Vec3::X.cross(span));
        if slope.abs() < 0.28 {
            break;
        }
        angle = (angle - up.dot(span) / slope).clamp(-0.24, 0.24);
    }
    angle * weight
}

// The sides and back of a seated skirt rest on the ground around her, while
// the front stays draped over the thighs. Lower each part of the hem by its own
// clearance, which keeps the pleats and the trim instead of flattening them.
fn settle_hem(r: &Rig, points: &mut [Vec3], floor: f32, sit: f32) {
    const SECTORS: usize = 72;
    let place = |bind: Vec3| (bind.x.atan2(bind.z) / TAU).rem_euclid(1.) * SECTORS as f32;
    let mut lowest = [f32::MAX; SECTORS];
    for i in r.parts[SKIRT].vertices.clone() {
        let k = place(r.skin[i].bind) as usize % SECTORS;
        lowest[k] = lowest[k].min(points[i].y);
    }
    // Neighbours share their lowest fold, so none is pushed into the ground.
    let clearance: [f32; SECTORS] = std::array::from_fn(|k| {
        let near = [SECTORS - 1, 0, 1].map(|n| lowest[(k + n) % SECTORS]);
        (near.into_iter().fold(f32::MAX, f32::min) - floor).max(0.)
    });
    for id in [SKIRT, WAIST_RIBBON] {
        for i in r.parts[id].vertices.clone() {
            let bind = r.skin[i].bind;
            let slack =
                (1. - ease(bind.y, 0.385, 0.50)) * ease(bind.x.abs().atan2(bind.z), 1., 1.35);
            let at = place(bind) - 0.5;
            let k = at.rem_euclid(SECTORS as f32) as usize % SECTORS;
            let u = at - at.floor();
            let drop = clearance[k] * (1. - u) + clearance[(k + 1) % SECTORS] * u;
            let p = &mut points[i];
            // Folds on the far side, seen from inside under her legs, sink
            // a little further. The near side keeps its whole mint trim.
            let rest = (p.y - drop - floor).max(0.);
            let tuck = rest.min(0.022 * (1. - ease(p.z, -0.08, 0.02)));
            p.y -= (drop + tuck) * slack * sit;
        }
    }
}

/// Work in projected world coordinates. Return the support height for placement
/// and the clearance below it occupied by feet hanging over a window edge.
pub fn ground(
    r: &Rig,
    points: &mut [Vec3],
    bottom: &[f32; WAIST_RIBBON + 1],
    a: &Acting,
    b: &Brain,
    recline: f32,
) -> (f32, f32) {
    let soles = bottom[BOOTS[0]].min(bottom[BOOTS[1]]);
    let seat = bottom[SKIRT].min(bottom[VEST]);
    let head = bottom[CAP].min(bottom[FACE]);
    let rest = seat.min(head).min(soles);
    let sit = ease(a.pose.keys[5], 0.82, 0.995)
        * (1. - ease(seat - rest, 0.07, 0.15))
        * (1. - ease(a.pitch.abs(), 0.18, 0.50));
    // Only a raised edge has room for the shoes in front of the hips.
    // On a flat floor let the lower drape settle between the heels instead.
    let gap = (seat - rest) * sit;
    let overhang = gap.min(b.floor());
    let floor = rest + overhang + (seat.min(head) - rest) * recline;
    if gap > overhang {
        for id in [SKIRT, VEST, WAIST_RIBBON] {
            for p in &mut points[r.parts[id].vertices.clone()] {
                p.y -= (gap - overhang) * (1. - ease(p.y - seat, 0., 0.08));
            }
        }
    }
    if sit > 0. {
        settle_hem(r, points, floor, sit);
    }
    // Let the swing foot clear the ground during a stride. At rest, take up
    // small gaps through the knee, translating the whole shoe as one piece.
    let plant = if b.act.travels() || matches!(b.act, Stamp | Hop | Leap | Fix | Trip) {
        0.
    } else {
        1. - ease(a.pitch.abs(), 0.12, 0.5)
    };
    for (side, boot) in BOOTS.into_iter().enumerate() {
        let gap = floor - bottom[boot];
        let shift = if gap > 0. {
            (gap - overhang).max(0.)
        } else {
            gap * (recline + plant * (1. - ease(-gap, 0.025, 0.065)))
        };
        if shift.abs() < 1e-6 {
            continue;
        }
        for p in &mut points[r.parts[boot].vertices.clone()] {
            p.y += shift;
        }
        for i in r.parts[LEGS[side]].vertices.clone() {
            points[i].y += shift * (1. - ease(r.skin[i].stocking_height, 0.17, 0.43));
        }
    }
    // Loose details yield at contact instead of propping the body up.
    // The long tails have their own floor constraint after placement.
    for (id, &min) in bottom.iter().enumerate() {
        if min < floor && !TAILS.contains(&id) && !BOOTS.contains(&id) && !LEGS.contains(&id) {
            let depth = floor - min;
            for p in &mut points[r.parts[id].vertices.clone()] {
                p.y += depth * (1. - ease(p.y - min, 0., 0.035 + 2. * depth));
            }
        }
    }
    (floor, overhang)
}
