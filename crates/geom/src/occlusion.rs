//! Two-sided, opaque line-of-sight queries over a world-space triangle snapshot.

use super::{V3, sub};
use std::ops::Range;

type Triangle = [V3; 3];

/// A median-split BVH. Nodes are in preorder so queries need no stack or allocation.
pub struct Occluders {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
}

struct Node {
    lo: V3,
    hi: V3,
    leaf: Range<usize>,
    after_subtree: usize,
}

impl Occluders {
    /// Invalid triangles with non-finite coordinates are ignored.
    pub fn new(mut triangles: Vec<Triangle>) -> Self {
        triangles.retain(|t| t.iter().flatten().all(|x| x.is_finite()));
        let mut nodes = Vec::new();
        if !triangles.is_empty() {
            build(&mut triangles, 0, &mut nodes);
        }
        Self { triangles, nodes }
    }

    /// True if a surface crosses the open sight segment. Ignore contact within
    /// one billionth of its length at either end, including the target itself.
    /// Coplanar rays, invalid inputs and zero-length segments return false.
    pub fn blocked(&self, origin: V3, target: V3) -> bool {
        let d = sub(target, origin);
        if d == [0.0; 3] || !d.iter().all(|x| x.is_finite()) {
            return false;
        }
        let z = longest(d.map(f64::abs));
        let x = (z + 1) % 3;
        let y = (z + 2) % 3;
        let sx = d[x] / d[z];
        let sy = d[y] / d[z];
        // Shear the sight line onto its dominant axis. Shared edges then use
        // the same projected endpoints in both triangles, even at grazing angles.
        let project = |p| {
            let q = sub(p, origin);
            [q[x] - sx * q[z], q[y] - sy * q[z], q[z] / d[z]]
        };
        let mut index = 0;
        while let Some(node) = self.nodes.get(index) {
            if !node.intersects(origin, d) {
                index = node.after_subtree;
                continue;
            }
            for triangle in &self.triangles[node.leaf.clone()] {
                if crosses(triangle.map(project)) {
                    return true;
                }
            }
            index += 1;
        }
        false
    }
}

fn longest(v: V3) -> usize {
    let axis = usize::from(v[1] > v[0]);
    if v[2] > v[axis] { 2 } else { axis }
}

fn build(tris: &mut [Triangle], start: usize, nodes: &mut Vec<Node>) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in tris.iter().flatten() {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let index = nodes.len();
    nodes.push(Node {
        lo,
        hi,
        leaf: 0..0,
        after_subtree: 0,
    });
    if tris.len() <= 8 {
        nodes[index].leaf = start..start + tris.len();
    } else {
        let axis = longest(sub(hi, lo));
        let key = |t: &Triangle| t[0][axis] + t[1][axis] + t[2][axis];
        let mid = tris.len() / 2;
        tris.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
        let (left, right) = tris.split_at_mut(mid);
        build(left, start, nodes);
        build(right, start + mid, nodes);
    }
    nodes[index].after_subtree = nodes.len();
}

impl Node {
    fn intersects(&self, origin: V3, d: V3) -> bool {
        let (mut near, mut far) = (0.0_f64, 1.0_f64);
        for i in 0..3 {
            if d[i] == 0.0 {
                if origin[i] < self.lo[i] || origin[i] > self.hi[i] {
                    return false;
                }
                continue;
            }
            let a = (self.lo[i] - origin[i]) / d[i];
            let b = (self.hi[i] - origin[i]) / d[i];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return false;
            }
        }
        true
    }
}

fn crosses([a, b, c]: Triangle) -> bool {
    let edge = |p: V3, q: V3| p[0] * q[1] - p[1] * q[0];
    let (u, v, w) = (edge(b, c), edge(c, a), edge(a, b));
    if (u < 0.0 || v < 0.0 || w < 0.0) && (u > 0.0 || v > 0.0 || w > 0.0) {
        return false;
    }
    let det = u + v + w;
    if det == 0.0 {
        return false;
    }
    let t = (u * a[2] + v * b[2] + w * c[2]) / det;
    t > 1e-9 && t < 1.0 - 1e-9
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(z: f64) -> Triangle {
        [[-1.0, -1.0, z], [1.0, -1.0, z], [0.0, 1.0, z]]
    }

    #[test]
    fn segment_excludes_endpoints_and_geometry_beyond() {
        let a = [0.0; 3];
        let b = [0.0, 0.0, 1.0];
        for z in [-1.0, 0.0, 1e-12, 1.0 - 1e-12, 1.0, 2.0] {
            assert!(!Occluders::new(vec![panel(z)]).blocked(a, b));
        }
        let scene = Occluders::new(vec![panel(0.99999)]);
        assert!(scene.blocked(a, b));
        assert!(scene.blocked(b, a));
        assert!(!scene.blocked(a, [0.9, 0.9, 1.0]));
    }

    #[test]
    fn shared_edge_and_oblique_segment() {
        let scene = Occluders::new(vec![
            [[2., 0., 0.], [2., 1., 0.], [2., 1., 1.]],
            [[2., 0., 0.], [2., 1., 1.], [2., 0., 1.]],
        ]);
        assert!(scene.blocked([0.; 3], [4., 1., 1.]));
        assert!(!scene.blocked([2., 0., 0.], [2., 1., 1.]));
    }

    #[test]
    fn empty_degenerate_and_invalid_inputs() {
        assert!(!Occluders::new(vec![]).blocked([0.; 3], [1.; 3]));
        let scene = Occluders::new(vec![panel(f64::NAN), [[0.5; 3]; 3]]);
        assert!(!scene.blocked([0.; 3], [1.; 3]));
        let scene = Occluders::new(vec![panel(0.5)]);
        assert!(!scene.blocked([0.; 3], [0.; 3]));
        assert!(!scene.blocked([0.; 3], [f64::INFINITY; 3]));
    }

    #[test]
    fn traverses_both_subtrees_and_skips_clear_gaps() {
        let scene = Occluders::new(
            (0..100)
                .rev()
                .map(|i| panel(1.).map(|[x, y, z]| [x + 4. * i as f64, y, z]))
                .collect(),
        );
        for i in 0..100 {
            let x = 4. * i as f64;
            assert!(scene.blocked([x, 0., 0.], [x, 0., 2.]));
            assert!(!scene.blocked([x + 2., 0., 0.], [x + 2., 0., 2.]));
        }
    }
}
