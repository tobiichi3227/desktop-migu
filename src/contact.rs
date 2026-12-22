//! Refit triangle trees on the final mesh. Excludes sewn seams (for example
//! the neck and the vest) which are intentionally embedded in each other.
use crate::rig::*;
use glam::{Vec3, Vec3A};
use std::ops::Range;

// The sleeve presses the skirt against the leg. Use a curved contact patch
// in posed coordinates, so only the touched pleats yield. Moving along the
// normal by x changes the support function by exactly x. It therefore also
// gives a lower stop from the real stockings, independent of pose and view.
pub fn dress(r: &Rig, p: &mut [Vec3], seated: f32) {
    let skirt = &p[r.parts[SKIRT].vertices.clone()];
    let hip = skirt.iter().copied().sum::<Vec3>() / skirt.len() as f32;
    for (side, sleeve) in SLEEVES.into_iter().enumerate() {
        let sign = if side == 0 { 1. } else { -1. };
        let arm = r.parts[sleeve].vertices.clone();
        let cloth = r.parts[SKIRT].vertices.clone();
        let center = p[arm.clone()].iter().copied().sum::<Vec3>() / arm.len() as f32;
        let mut axis = center - hip + Vec3::Y * BODY_SCALE * (0.044 + 0.021 * seated);
        axis.x *= 1. - 0.85 * seated;
        axis.z *= 1. - 0.85 * seated;
        let n = axis.normalize_or(Vec3::X * sign);
        let height = |q: Vec3| {
            let v = q - center;
            let h = v.dot(n);
            h - (2.25 / BODY_SCALE) * (v.length_squared() - h * h)
        };
        let maximum = |pts: &[Vec3]| pts.iter().copied().map(height).fold(f32::MIN, f32::max);
        let ribbon = r.parts[WAIST_RIBBON].vertices.clone();
        let skirt_edge = maximum(&p[cloth.clone()]);
        let outer = skirt_edge.max(maximum(&p[ribbon.clone()]));
        let inner = p[arm.clone()]
            .iter()
            .copied()
            .map(height)
            .fold(f32::MAX, f32::min);
        const GAP: f32 = 0.005 * BODY_SCALE;
        let overlap = outer - inner + GAP;
        if overlap <= 0. {
            continue;
        }
        let stop = LEGS
            .into_iter()
            .chain(BOOTS)
            .map(|id| maximum(&p[r.parts[id].vertices.clone()]))
            .fold(f32::MIN, f32::max)
            + 0.009 * BODY_SCALE;
        // Leave some thickness in the gathered cloth. When the thigh
        // takes the pressure, the padded inside of the cuff gives instead.
        let tuck = (overlap * 0.62)
            .min(0.055 * BODY_SCALE)
            .min((skirt_edge - stop).max(0.));
        let give = overlap - tuck;
        let compress = |depth: f32, depth_from_edge: f32| {
            depth
                * (1. - depth_from_edge / (0.045 * BODY_SCALE + 2. * depth))
                    .max(0.)
                    .powi(2)
        };
        // Both layers feel the same smooth pressure field. Neighbouring
        // stitches move together, but the span keeps its own unpleated shape.
        for i in cloth.chain(ribbon) {
            p[i] -= n * compress(tuck, outer - height(p[i]));
        }
        for q in &mut p[arm] {
            *q += n * compress(give, height(*q) - inner);
        }
        for i in r.parts[VEST].vertices.clone() {
            if r.fabric[i].mat == 8 {
                p[i] -= n * compress(tuck, (outer - height(p[i])).max(0.));
            }
        }
        // The mitt and the forearm share the same skin mesh as the chest.
        // Keep them attached inside their cuff and leave the shoulder seam fixed.
        for i in r.parts[SKIN].vertices.clone() {
            let a = r.skin[i].bind;
            if sign * a.x > 0.178 {
                let weight = crate::brain::ease(a.x.abs(), 0.178, 0.225);
                p[i] += n * weight * compress(give, (height(p[i]) - inner).max(0.));
            } else if a.x.abs() <= 0.178 && a.y < 0.69 {
                let waist = 1. - crate::brain::ease(a.y, 0.625, 0.69);
                p[i] -= n * waist * compress(tuck, (outer - height(p[i])).max(0.));
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    lo: Vec3A,
    hi: Vec3A,
}
impl Bounds {
    fn empty() -> Self {
        Self {
            lo: Vec3A::splat(f32::MAX),
            hi: Vec3A::splat(f32::MIN),
        }
    }
    fn around([a, b, c]: [Vec3; 3]) -> Self {
        // Rounding must never hide a touch that the exact test would find.
        let [a, b, c] = [a, b, c].map(Vec3A::from);
        let slack = Vec3A::splat(1e-5);
        Self {
            lo: a.min(b).min(c) - slack,
            hi: a.max(b).max(c) + slack,
        }
    }
    fn point(&mut self, p: Vec3) {
        let p = Vec3A::from(p);
        self.lo = self.lo.min(p);
        self.hi = self.hi.max(p);
    }
    fn union(self, o: Self) -> Self {
        Self {
            lo: self.lo.min(o.lo),
            hi: self.hi.max(o.hi),
        }
    }
    fn overlaps(self, other: Self) -> bool {
        (self.lo.cmple(other.hi) & other.lo.cmple(self.hi)).all()
    }
}
struct Branch {
    bounds: Bounds,
    group: Range<usize>,
    first: usize,
    second: usize,
    vertices: Range<usize>,
}
const LEAF_TRIANGLES: usize = 7;

struct Tree {
    nodes: Vec<Branch>,
    tris: Vec<usize>,
    vertices: Vec<u32>,
    part: Range<usize>,
    bounds: Bounds,
    fitted: bool,
}
impl Tree {
    fn build(r: &Rig, part: usize) -> Self {
        let mut tree = Self {
            nodes: vec![],
            tris: r.parts[part].indices.clone().step_by(3).collect(),
            vertices: vec![],
            part: r.parts[part].vertices.clone(),
            bounds: Bounds::empty(),
            fitted: false,
        };
        tree.split(r, 0..tree.tris.len());
        tree
    }
    fn split(&mut self, r: &Rig, range: Range<usize>) -> usize {
        let k = self.nodes.len();
        self.nodes.push(Branch {
            bounds: Bounds::empty(),
            group: range.clone(),
            first: 0,
            second: 0,
            vertices: 0..0,
        });
        if range.len() > LEAF_TRIANGLES {
            let center = |i: usize| {
                r.indices[i..i + 3]
                    .iter()
                    .map(|&n| r.skin[n as usize].bind)
                    .sum::<Vec3>()
            };
            let mut box3 = Bounds::empty();
            for &i in &self.tris[range.clone()] {
                box3.point(center(i));
            }
            let axis = (box3.hi - box3.lo).max_position();
            let mid = range.len() / 2;
            self.tris[range.clone()]
                .select_nth_unstable_by(mid, |&a, &b| center(a)[axis].total_cmp(&center(b)[axis]));
            self.nodes[k].first = self.split(r, range.start..range.start + mid);
            self.nodes[k].second = self.split(r, range.start + mid..range.end);
        } else {
            // Adjacent triangles share vertices. Gather them once for every
            // refit, keeping the triangles for the exact intersection tests.
            let mut vertices = [0; 3 * LEAF_TRIANGLES];
            let vertices = &mut vertices[..range.len() * 3];
            for (dst, &tri) in vertices.chunks_exact_mut(3).zip(&self.tris[range]) {
                dst.copy_from_slice(&r.indices[tri..tri + 3]);
            }
            vertices.sort_unstable();
            let start = self.vertices.len();
            self.vertices.extend(vertices.first().copied());
            for pair in vertices.windows(2) {
                if pair[0] != pair[1] {
                    self.vertices.push(pair[1]);
                }
            }
            self.nodes[k].vertices = start..self.vertices.len();
        }
        k
    }
    fn refresh(&mut self, p: &[Vec3]) {
        let mut bounds = Bounds::empty();
        for &point in &p[self.part.clone()] {
            bounds.point(point);
        }
        self.bounds = bounds;
        self.fitted = false;
    }
    fn fit(&mut self, p: &[Vec3]) {
        if self.fitted {
            return;
        }
        for i in (0..self.nodes.len()).rev() {
            let node = &self.nodes[i];
            self.nodes[i].bounds = if node.first == 0 {
                let mut bounds = Bounds::empty();
                for &vertex in &self.vertices[node.vertices.clone()] {
                    bounds.point(p[vertex as usize]);
                }
                bounds
            } else {
                self.nodes[node.first]
                    .bounds
                    .union(self.nodes[node.second].bounds)
            };
        }
        self.fitted = true;
    }
}
fn pierced(s: Vec3, e: Vec3, [a, b, c]: [Vec3; 3]) -> bool {
    let d = e - s;
    let u = b - a;
    let v = c - a;
    let h = d.cross(v);
    let det = u.dot(h);
    if det.abs() < 1e-12 {
        return false;
    }
    let o = s - a;
    let p = o.dot(h) / det;
    if !(0.0..=1.0).contains(&p) {
        return false;
    }
    let q = o.cross(u);
    let w = d.dot(q) / det;
    if w < 0. || p + w > 1. {
        return false;
    }
    let t = v.dot(q) / det;
    t > 0.0001 && t < 0.9999
}
fn crosses(a: [Vec3; 3], b: [Vec3; 3]) -> bool {
    let n = (a[1] - a[0]).cross(a[2] - a[0]);
    let sides = b.map(|v| n.dot(v - a[0]));
    if sides.iter().all(|&s| s > 0.) || sides.iter().all(|&s| s < 0.) {
        return false;
    }
    (0..3).any(|k| pierced(a[k], a[(k + 1) % 3], b) || pierced(b[k], b[(k + 1) % 3], a))
}
pub struct Contacts {
    trees: Vec<Tree>,
    pairs: Vec<(usize, usize)>,
}
impl Contacts {
    pub fn new(r: &Rig) -> Self {
        let trees = (0..r.parts.len()).map(|i| Tree::build(r, i)).collect();
        let mut pairs = vec![(TIE, VEST), (BANG, FACE)];
        for side in 0..2 {
            let sleeve = SLEEVES[side];
            let tail = TAILS[side];
            let lock = LOCKS[side];
            for leg in [LEGS[side], BOOTS[side]] {
                pairs.push((SKIRT, leg));
            }
            // The upper arm is sewn into the vest. At the hem we check
            // the deformed panels separately, after staging and skinning.
            for part in [FACE, TIE, lock, 7 + side, tail] {
                pairs.push((sleeve, part));
            }
            for part in [SKIRT, VEST, LEGS[side], BOOTS[side]] {
                pairs.push((tail, part));
            }
            pairs.extend([(lock, FACE), (lock, 7 + side), (tail, 7 + side)]);
        }
        pairs.extend([(19, 20), (14, 15), (16, 17)]);
        Self { trees, pairs }
    }
    pub fn refresh(&mut self, p: &[Vec3]) {
        for (i, tree) in self.trees.iter_mut().enumerate() {
            if ![SKIN, 9, 10].contains(&i) {
                tree.refresh(p);
            }
        }
    }
    pub fn overlaps(&mut self, r: &Rig, p: &[Vec3], a: usize, b: usize) -> bool {
        let [u, v] = self.trees.get_disjoint_mut([a, b]).unwrap();
        // Most parts stay apart. Fit their triangle trees only when a
        // candidate pair's whole-part boxes overlap.
        if !u.bounds.overlaps(v.bounds) {
            return false;
        }
        u.fit(p);
        v.fit(p);
        let mut stack = [(0usize, 0usize); 64];
        let mut len = 1;
        while len > 0 {
            len -= 1;
            let (i, j) = stack[len];
            let (s, t) = (&u.nodes[i], &v.nodes[j]);
            if !s.bounds.overlaps(t.bounds) {
                continue;
            }
            if s.first != 0 && (t.first == 0 || s.group.len() >= t.group.len()) {
                stack[len] = (s.first, j);
                stack[len + 1] = (s.second, j);
                len += 2;
            } else if t.first != 0 {
                stack[len] = (i, t.first);
                stack[len + 1] = (i, t.second);
                len += 2;
            } else {
                let mut right_triangles = None;
                for &left in &u.tris[s.group.clone()] {
                    // The two ends of the ribbon are stitched into the waistband.
                    if a == WAIST_RIBBON && b == SKIRT {
                        let u = r.indices[left..left + 3]
                            .iter()
                            .map(|&k| r.fabric[k as usize].uv[0])
                            .sum::<f32>()
                            / 3.;
                        if !(0.055..=0.945).contains(&u) {
                            continue;
                        }
                    }
                    // The cap encloses the sewn roots of both tails. Only
                    // allow that seam, never the free end of the panel.
                    if ((LOCKS.contains(&a) && b == FACE) || (TAILS.contains(&a) && b == CAP))
                        && r.indices[left..left + 3]
                            .iter()
                            .all(|&k| r.skin[k as usize].bind.y > 1.2)
                    {
                        continue;
                    }
                    // Most triangles in two touching groups are apart. Their
                    // boxes tell that much sooner than the exact test.
                    let aa = r.triangle(p, left);
                    let near = Bounds::around(aa);
                    if !near.overlaps(t.bounds) {
                        continue;
                    }
                    // Load the second leaf only if a triangle reaches it,
                    // then reuse its padded boxes for the rest of this pair.
                    let right_triangles = right_triangles.get_or_insert_with(|| {
                        let mut triangles = [([Vec3::ZERO; 3], Bounds::empty()); LEAF_TRIANGLES];
                        for (entry, &right) in triangles.iter_mut().zip(&v.tris[t.group.clone()]) {
                            let bb = r.triangle(p, right);
                            *entry = (bb, Bounds::around(bb));
                        }
                        triangles
                    });
                    for &(bb, bounds) in &right_triangles[..t.group.len()] {
                        if near.overlaps(bounds) && crosses(aa, bb) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
    pub fn refresh_tail(&mut self, p: &[Vec3], tail: usize) {
        self.trees[tail].refresh(p);
    }
    pub fn tail_clear(&mut self, r: &Rig, p: &[Vec3], tail: usize) -> bool {
        self.refresh_tail(p, tail);
        // A user can pull a loose tail across to the opposite side.
        // Check both sleeves and both legs even in a three-quarter view.
        !(0..r.parts.len()).any(|other| {
            other != tail && ![SKIN, 9, 10].contains(&other) && self.overlaps(r, p, tail, other)
        })
    }
    pub fn conflicts(&mut self, r: &Rig, p: &[Vec3]) -> Vec<(usize, usize)> {
        self.refresh(p);
        let mut bad = Vec::new();
        for i in 0..self.pairs.len() {
            let (a, b) = self.pairs[i];
            if self.overlaps(r, p, a, b) {
                bad.push((a, b));
            }
        }
        bad
    }
    pub fn posed_conflicts(&mut self, r: &Rig, p: &[Vec3]) -> Vec<(usize, usize)> {
        let mut bad = self.conflicts(r, p);
        for panel in [
            SKIRT, VEST, TIE, SLEEVES[0], SLEEVES[1], LEGS[0], BOOTS[0], TAILS[0],
        ] {
            if self.overlaps(r, p, WAIST_RIBBON, panel) {
                bad.push((WAIST_RIBBON, panel));
            }
        }
        for sleeve in SLEEVES {
            if self.overlaps(r, p, sleeve, SKIRT) {
                bad.push((sleeve, SKIRT));
            }
        }
        bad
    }
}

// The padded cuffs are wider than the hands. Let their facing surfaces
// flatten together at the common grip without crossing the opposite sleeve.
pub fn cuffs(r: &Rig, p: &mut [Vec3], center: f32) {
    let flatten = |v: &mut Vec3, side: f32, thickness: f32| {
        let h = side * (v.x - center);
        if h < thickness {
            v.x = center + side * thickness * thickness / (2. * thickness - h);
        }
    };
    for (id, side) in [(SLEEVES[0], 1.), (SLEEVES[1], -1.)] {
        for v in &mut p[r.parts[id].vertices.clone()] {
            flatten(v, side, 0.026);
        }
    }
    for i in r.parts[SKIN].vertices.clone() {
        let a = r.skin[i].bind;
        if a.x.abs() > 0.23 && a.y < 0.58 {
            flatten(&mut p[i], a.x.signum(), 0.006);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_never_hide_a_crossing() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut hits = 0;
        for _ in 0..200_000 {
            let [a, b] = [0, 1].map(|_| {
                let center = Vec3::new(random(), random(), random()) * 0.12;
                [0, 1, 2].map(|_| center + Vec3::new(random(), random(), random()) * 0.06)
            });
            if crosses(a, b) {
                hits += 1;
                assert!(Bounds::around(a).overlaps(Bounds::around(b)));
            }
        }
        assert!(hits > 1_000, "{hits}");
    }
}
