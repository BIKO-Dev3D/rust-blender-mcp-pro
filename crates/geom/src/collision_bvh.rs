//! Surface queries on snapshots in one common coordinate system.

use super::{V3, cross, dot, sub};
use std::ops::Range;

type Tri = [V3; 3];

pub struct Tree {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
}

struct Node {
    lo: V3,
    hi: V3,
    range: Range<usize>,
    children: Option<[usize; 2]>,
}

impl Node {
    fn distance2(&self, p: V3) -> f64 {
        let delta = sub(
            p,
            std::array::from_fn(|i| p[i].clamp(self.lo[i], self.hi[i])),
        );
        dot(delta, delta)
    }

    fn over_xy(&self, p: V3) -> bool {
        (0..2).all(|i| self.lo[i] <= p[i] && p[i] <= self.hi[i])
    }
}

impl Tree {
    /// Branch and bound over pairs of triangle boxes. Include edge/edge minima.
    pub fn surface_gap(&self, b: &Self) -> f64 {
        if self.nodes.is_empty() || b.nodes.is_empty() {
            return f64::INFINITY;
        }
        let mut best = f64::INFINITY;
        self.surface_pair(0, b, 0, &mut best);
        best.sqrt()
    }
    fn surface_pair(&self, i: usize, b: &Self, j: usize, best: &mut f64) {
        let (x, y) = (&self.nodes[i], &b.nodes[j]);
        let delta: V3 = std::array::from_fn(|k| (x.lo[k] - y.hi[k]).max(y.lo[k] - x.hi[k]).max(0.));
        if dot(delta, delta) >= *best {
            return;
        }
        if let Some(ids) = x.children
            && x.range.len() >= y.range.len()
        {
            for id in ids {
                self.surface_pair(id, b, j, best)
            }
        } else if let Some(ids) = y.children {
            for id in ids {
                self.surface_pair(i, b, id, best)
            }
        } else {
            for &a in &self.tris[x.range.clone()] {
                for &t in &b.tris[y.range.clone()] {
                    if contact(a, t) {
                        *best = 0.;
                        return;
                    }
                    for k in 0..3 {
                        *best = best.min(distance2(a, t[k])).min(distance2(t, a[k]));
                        let u = sub(a[(k + 1) % 3], a[k]);
                        for l in 0..3 {
                            let v = sub(t[(l + 1) % 3], t[l]);
                            let n = cross(u, v);
                            let d = dot(n, n);
                            if d == 0. {
                                continue;
                            }
                            let w = sub(t[l], a[k]);
                            if (0.0..=d).contains(&dot(cross(w, v), n))
                                && (0.0..=d).contains(&dot(cross(w, u), n))
                            {
                                *best = best.min(dot(w, n).powi(2) / d);
                            }
                        }
                    }
                }
            }
        }
    }
    /// Skip non-finite vertices and triangles of zero area.
    pub fn new(mut triangles: Vec<Tri>) -> Self {
        triangles.retain(|&[a, b, c]| {
            [a, b, c].iter().flatten().all(|v| v.is_finite())
                && cross(sub(b, a), sub(c, a)) != [0.; 3]
        });
        let mut tree = Self {
            tris: triangles,
            nodes: Vec::new(),
        };
        if !tree.tris.is_empty() {
            tree.build(0..tree.tris.len());
        }
        tree
    }

    fn build(&mut self, range: Range<usize>) -> usize {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for v in self.tris[range.clone()].iter().flatten() {
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            lo,
            hi,
            range: range.clone(),
            children: None,
        });
        if range.len() > 6 {
            let span = sub(hi, lo);
            let axis = (0..3).max_by(|&i, &j| span[i].total_cmp(&span[j])).unwrap();
            let key = |t: &Tri| t[0][axis] + t[1][axis] + t[2][axis];
            let half = range.len() / 2;
            self.tris[range.clone()].select_nth_unstable_by(half, |a, b| key(a).total_cmp(&key(b)));
            let mid = range.start + half;
            let children = [self.build(range.start..mid), self.build(mid..range.end)];
            self.nodes[id].children = Some(children);
        }
        id
    }

    /// Surface contact only. A fully enclosed, disjoint shell has no contact.
    pub fn intersects(&self, other: &Tree) -> bool {
        !self.nodes.is_empty() && !other.nodes.is_empty() && self.pair(0, other, 0)
    }

    fn pair(&self, i: usize, other: &Tree, j: usize) -> bool {
        let a = &self.nodes[i];
        let b = &other.nodes[j];
        if (0..3).any(|k| a.hi[k] < b.lo[k] || b.hi[k] < a.lo[k]) {
            return false;
        }
        if let Some(children) = a.children
            && a.range.len() >= b.range.len()
        {
            return children.iter().any(|&k| self.pair(k, other, j));
        }
        if let Some(children) = b.children {
            return children.iter().any(|&k| self.pair(i, other, k));
        }
        self.tris[a.range.clone()]
            .iter()
            .any(|&t| other.tris[b.range.clone()].iter().any(|&s| contact(t, s)))
    }

    /// Unsigned Euclidean surface distance, or infinity if no surface exists.
    pub fn nearest(&self, p: V3) -> f64 {
        if self.nodes.is_empty() || !p.iter().all(|x| x.is_finite()) {
            return f64::INFINITY;
        }
        self.closest(0, p, f64::INFINITY).sqrt()
    }

    fn closest(&self, id: usize, p: V3, best: f64) -> f64 {
        let node = &self.nodes[id];
        if node.distance2(p) >= best {
            return best;
        }
        if let Some([mut a, mut b]) = node.children {
            if self.nodes[a].distance2(p) > self.nodes[b].distance2(p) {
                std::mem::swap(&mut a, &mut b);
            }
            return self.closest(b, p, self.closest(a, p, best));
        }
        self.tris[node.range.clone()]
            .iter()
            .fold(best, |d, &t| d.min(distance2(t, p)))
    }

    /// Odd-even membership for closed meshes. Boundary points use the
    /// half-open convention. Use nearest for an explicit boundary tolerance.
    pub fn contains(&self, p: V3) -> bool {
        let Some(root) = self.nodes.first() else {
            return false;
        };
        root.lo[2] <= p[2] && p[2] <= root.hi[2] && self.parity(0, p)
    }

    fn parity(&self, id: usize, p: V3) -> bool {
        let n = &self.nodes[id];
        if !n.over_xy(p) || n.lo[2] >= p[2] {
            return false;
        }
        if let Some([a, b]) = n.children {
            return self.parity(a, p) ^ self.parity(b, p);
        }
        self.tris[n.range.clone()].iter().fold(false, |odd, &t| {
            odd ^ vertical(t, p, true).is_some_and(|d| d > 0.)
        })
    }

    /// Minimum downward translation to another disjoint surface, if any.
    pub fn gap(&self, ground: &Tree, seed: Option<f64>) -> Option<f64> {
        if self.nodes.is_empty() || ground.nodes.is_empty() {
            return None;
        }
        let d = self.gap_pair(0, ground, 0, seed.unwrap_or(f64::INFINITY));
        d.is_finite().then_some(d)
    }

    fn gap_pair(&self, i: usize, ground: &Tree, j: usize, mut best: f64) -> f64 {
        let a = &self.nodes[i];
        let b = &ground.nodes[j];
        if a.lo[2] - b.hi[2] >= best
            || a.hi[2] < b.lo[2]
            || (0..2).any(|k| a.hi[k] < b.lo[k] || b.hi[k] < a.lo[k])
        {
            return best;
        }
        if let Some(children) = a.children
            && a.range.len() >= b.range.len()
        {
            return children
                .into_iter()
                .fold(best, |d, k| self.gap_pair(k, ground, j, d));
        }
        if let Some(children) = b.children {
            return children
                .into_iter()
                .fold(best, |d, k| self.gap_pair(i, ground, k, d));
        }
        for &top in &self.tris[a.range.clone()] {
            for &bottom in &ground.tris[b.range.clone()] {
                best = projected_gap(top, bottom, best);
            }
        }
        best
    }

    /// First contact along negative Z, including a point on the surface.
    pub fn down(&self, p: V3) -> Option<f64> {
        if self.nodes.is_empty() || !p.iter().all(|x| x.is_finite()) {
            return None;
        }
        let best = self.below(0, p, f64::INFINITY);
        best.is_finite().then_some(best)
    }

    fn below(&self, id: usize, p: V3, best: f64) -> f64 {
        let n = &self.nodes[id];
        if !n.over_xy(p) || n.lo[2] > p[2] || p[2] - n.hi[2] >= best {
            return best;
        }
        if let Some([mut a, mut b]) = n.children {
            if self.nodes[a].hi[2] < self.nodes[b].hi[2] {
                std::mem::swap(&mut a, &mut b);
            }
            return self.below(b, p, self.below(a, p, best));
        }
        self.tris[n.range.clone()]
            .iter()
            .filter_map(|&t| vertical(t, p, false))
            .fold(best, f64::min)
    }
}

fn edges([a, b, c]: Tri) -> Tri {
    [sub(b, a), sub(c, b), sub(a, c)]
}

// Over a projected overlap polygon, height difference is affine. Its
// minimum occurs at a projected vertex or a crossing of two projected edges.
fn projected_gap(a: Tri, b: Tri, mut best: f64) -> f64 {
    let reflect = |p: V3| [p[0], p[1], -p[2]];
    for p in a {
        if let Some(d) = vertical(b, p, false) {
            best = best.min(d)
        }
    }
    let flipped = a.map(reflect);
    for p in b {
        if let Some(d) = vertical(flipped, reflect(p), false) {
            best = best.min(d)
        }
    }
    let det = |u: V3, v: V3| u[0] * v[1] - u[1] * v[0];
    for (p, u) in a.into_iter().zip(edges(a)) {
        for (q, v) in b.into_iter().zip(edges(b)) {
            let denom = det(u, v);
            if denom == 0. {
                continue;
            }
            let delta = sub(q, p);
            let s = det(delta, v) / denom;
            let t = det(delta, u) / denom;
            if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
                let d = s * u[2] - t * v[2] - delta[2];
                if d >= 0. {
                    best = best.min(d)
                }
            }
        }
    }
    best
}

// Separating axes for two triangles, plus in-plane edge normals for coplanar pairs.
fn contact(a: Tri, b: Tri) -> bool {
    let ea = edges(a);
    let eb = edges(b);
    let na = cross(ea[0], ea[1]);
    let nb = cross(eb[0], eb[1]);
    let origin = a[0];
    let a = a.map(|p| sub(p, origin));
    let b = b.map(|p| sub(p, origin));
    let separated = |axis: V3| {
        let mut error = 0.0_f64;
        let mut interval = |t: Tri| {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for p in t {
                error = error.max(dot(p.map(f64::abs), axis.map(f64::abs)));
                let d = dot(p, axis);
                lo = lo.min(d);
                hi = hi.max(d);
            }
            (lo, hi)
        };
        let (amin, amax) = interval(a);
        let (bmin, bmax) = interval(b);
        let eps = 32. * f64::EPSILON * error;
        amax + eps < bmin || bmax + eps < amin
    };
    !separated(na)
        && !separated(nb)
        && !ea
            .iter()
            .any(|&u| eb.iter().any(|&v| separated(cross(u, v))))
        && !ea.iter().any(|&u| separated(cross(na, u)))
        && !eb.iter().any(|&v| separated(cross(nb, v)))
}

fn distance2(t: Tri, p: V3) -> f64 {
    let e = edges(t);
    let n = cross(e[0], e[1]);
    let mut best = f64::INFINITY;
    for (a, v) in t.into_iter().zip(e) {
        let delta = sub(p, a);
        if dot(cross(v, delta), n) < 0. {
            let f = (dot(delta, v) / dot(v, v)).clamp(0., 1.);
            let r = sub(delta, v.map(|x| x * f));
            best = best.min(dot(r, r));
        }
    }
    if best.is_finite() {
        best
    } else {
        dot(sub(p, t[0]), n).powi(2) / dot(n, n)
    }
}

fn vertical(t: Tri, p: V3, parity: bool) -> Option<f64> {
    let [a, mut b, mut c] = t.map(|v| sub(v, p));
    let det = |u: V3, v: V3| u[0] * v[1] - u[1] * v[0];
    let area = det(sub(t[1], t[0]), sub(t[2], t[0]));
    if area == 0. {
        return if parity {
            None
        } else {
            vertical_wall([a, b, c])
        };
    }
    if area < 0. {
        std::mem::swap(&mut b, &mut c);
    }
    let mut sum = 0.;
    let mut height = 0.;
    for (u, v, w) in [(a, b, c), (b, c, a), (c, a, b)] {
        let weight = det(u, v);
        // A shared edge belongs to exactly one projected face. At silhouettes
        // the overlapping projections instead count twice or not at all.
        if weight < 0.
            || (parity && weight == 0. && (u[1] > v[1] || (u[1] == v[1] && u[0] >= v[0])))
        {
            return None;
        }
        sum += weight;
        height += weight * w[2];
    }
    let distance = -height / sum;
    (distance >= 0.).then_some(distance.max(0.))
}

// If the ray lies in a vertical triangle's plane, its intersection can be
// an interval. Clip that interval against the downward half-line.
fn vertical_wall(t: Tri) -> Option<f64> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for (a, v) in t.into_iter().zip(edges(t)) {
        let k = usize::from(v[1].abs() > v[0].abs());
        if v[k] == 0. || a[0] * v[1] != a[1] * v[0] {
            continue;
        }
        let f = -a[k] / v[k];
        if (0.0..=1.0).contains(&f) {
            let z = a[2] + f * v[2];
            lo = lo.min(z);
            hi = hi.max(z);
        }
    }
    (lo <= 0.).then_some((-hi).max(0.))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: Tri = [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]];

    fn cube(r: f64) -> Tree {
        let mut tris = Vec::new();
        for axis in 0..3 {
            for sign in [-1., 1.] {
                let [a, b, c, d] = [[-r, -r], [r, -r], [r, r], [-r, r]].map(|[u, v]| {
                    let mut p = [sign * r, u, v];
                    p.rotate_right(axis);
                    p
                });
                tris.extend([[a, b, c], [c, a, d]]);
            }
        }
        Tree::new(tris)
    }

    #[test]
    fn contact_requires_actual_triangle_intersection() {
        let a = Tree::new(vec![BASE]);
        let touches = |t| a.intersects(&Tree::new(vec![t]));
        assert!(touches(BASE));
        assert!(touches([[2., 0., 0.], [3., 1., 0.], [3., 0., 0.]]));
        assert!(touches([[1., 0., -1.], [1., 1., 1.], [1., 2., 1.]]));
        assert!(!touches([[1.1, 1., 0.], [2., 1., 0.], [2., 2., 0.]]));
        assert!(!touches([[1.1, 1., -1.], [2., 1., 1.], [2., 2., 1.]]));
    }

    #[test]
    fn nested_and_crossing_surfaces() {
        let outer = cube(2.);
        let inner = cube(1.);
        assert!(!outer.intersects(&inner));
        assert!(outer.contains([0.; 3])); // The ray lands on a shared diagonal.
        assert!(outer.contains([1., -0.5, 1.]));
        assert!(!inner.contains([0., 0., 1.1]));
        assert!(!inner.contains([2., 0., 0.]));
        assert!(inner.intersects(&Tree::new(vec![BASE])));
        assert_eq!(inner.nearest([0.; 3]), 1.);
        assert_eq!(inner.down([0., 0., 4.]), Some(3.));
        assert_eq!(inner.down([0.; 3]), Some(1.));
        assert_eq!(inner.down([0., 0., -2.]), None);
    }

    #[test]
    fn distances_to_face_edge_and_vertex() {
        let a = Tree::new(vec![BASE]);
        assert_eq!(a.nearest([0.5, 0.5, 3.]), 3.);
        assert!((a.nearest([2., 2., 0.]) - 2_f64.sqrt()).abs() < 1e-12);
        assert_eq!(a.nearest([-3., -4., 0.]), 5.);
        assert_eq!(a.down([1., 1., 0.]), Some(0.));
        assert_eq!(a.down([2., 2., 1.]), None);
        let wall = Tree::new(vec![[[0.; 3], [0., 2., 0.], [0., 0., 2.]]]);
        assert_eq!(wall.down([0., 1., 2.]), Some(1.));
        assert_eq!(wall.down([0., 1., 0.5]), Some(0.));
    }

    #[test]
    fn support_can_lie_between_vertex_rays() {
        let surface = Tree::new(vec![BASE]);
        let tiny = Tree::new(vec![[[0.1, 0.2, -2.], [0.2, 0.2, -1.], [0.2, 0.3, -4.]]]);
        assert_eq!(surface.gap(&tiny, None), Some(1.));
        assert_eq!(tiny.gap(&surface, None), None);
        let strip = Tree::new(vec![[[-1., 0.5, -3.], [3., 0.5, -3.], [3., 0.6, -3.]]]);
        assert_eq!(surface.gap(&strip, None), Some(3.));
    }

    #[test]
    fn surface_distance_includes_skew_edges() {
        let a = Tree::new(vec![[[-3., 0., 0.], [3., 0., 0.], [0., -1., -1.]]]);
        let b = Tree::new(vec![[[0., -3., 2.], [0., 3., 2.], [0., 1., 3.]]]);
        assert_eq!(a.surface_gap(&b), 2.);
        assert_eq!(b.surface_gap(&a), 2.);
        assert_eq!(a.surface_gap(&a), 0.);
        assert!((cube(2.).surface_gap(&cube(1.)) - 1.).abs() < 1e-8);
    }
    #[test]
    fn empty_surface() {
        let empty = Tree::new(vec![[[0.; 3]; 3]]);
        assert!(!empty.intersects(&cube(1.)));
        assert!(!empty.contains([0.; 3]));
        assert!(empty.nearest([0.; 3]).is_infinite());
        assert_eq!(empty.down([0.; 3]), None);
    }
}
