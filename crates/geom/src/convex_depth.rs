//! Minimum translation to separate two closed convex polyhedra in world space.
//! The caller verifies closed manifold topology before constructing a hull.

use super::{V3, cross, dot, sub};
use std::collections::HashSet;

const MAX_TRIANGLES: usize = 2048;
const MAX_AXES: usize = 65_536;
const MAX_PROJECTIONS: usize = 4_000_000;

#[derive(Debug)]
pub struct Convex {
    origin: V3,
    vertices: Vec<V3>,
    normals: Vec<V3>,
    edges: Vec<V3>,
}

fn key(v: V3) -> [u64; 3] {
    v.map(|x| if x == 0.0 { 0 } else { x.to_bits() })
}

// Scale before normalizing, and give opposing directions the same sign.
// Avoid quantization, which can discard a meaningful near-parallel axis.
fn direction(v: V3) -> Option<V3> {
    let scale = v.into_iter().map(f64::abs).fold(0.0, f64::max);
    if scale == 0.0 || !v.iter().all(|x| x.is_finite()) {
        return None;
    }
    let sign = v.into_iter().find(|x| x.abs() == scale)?.signum();
    let scaled = v.map(|x| x / scale);
    let norm = dot(scaled, scaled).sqrt() * sign;
    Some(scaled.map(|x| x / norm))
}

fn interval(vertices: &[V3], axis: V3) -> Option<(f64, f64)> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in vertices {
        let p = dot(v, axis);
        if !p.is_finite() {
            return None;
        }
        lo = lo.min(p);
        hi = hi.max(p);
    }
    Some((lo, hi))
}

impl Convex {
    /// Reject degenerate faces, non-supporting face planes and excessive work.
    /// Face winding may vary. Every face must support the entire solid.
    pub fn new(triangles: &[[[f64; 3]; 3]]) -> Option<Self> {
        if !(4..=MAX_TRIANGLES).contains(&triangles.len()) {
            return None;
        }
        let origin = triangles[0][0];
        let mut seen = HashSet::new();
        let mut vertices = Vec::new();
        let mut scale = 0.0_f64;
        for &point in triangles.iter().flatten() {
            if seen.insert(key(point)) {
                let local = sub(point, origin);
                for x in local {
                    if !x.is_finite() {
                        return None;
                    }
                    scale = scale.max(x.abs());
                }
                vertices.push(local);
            }
        }
        if vertices.len() < 4 || vertices.len() * triangles.len() > MAX_PROJECTIONS {
            return None;
        }
        let eps = scale * (64.0 * f64::EPSILON);
        let mut normals = Vec::new();
        let mut edges = Vec::new();
        let mut edge_keys = HashSet::new();
        seen.clear();
        for &[a, b, c] in triangles {
            let ab = direction(sub(b, a))?;
            let ac = direction(sub(c, a))?;
            let normal = direction(cross(ab, ac))?;
            let plane = dot(sub(a, origin), normal);
            let (lo, hi) = interval(&vertices, normal)?;
            if hi - lo <= eps || (plane - lo > eps && hi - plane > eps) {
                return None;
            }
            if seen.insert(key(normal)) {
                normals.push(normal);
            }
            for edge in [ab, ac, direction(sub(c, b))?] {
                if edge_keys.insert(key(edge)) {
                    edges.push(edge);
                }
            }
        }
        Some(Self {
            origin,
            vertices,
            normals,
            edges,
        })
    }

    /// Test both sets of face normals and every nonparallel edge pair.
    /// Return zero for touching or separated hulls, and None when the full
    /// search exceeds the budget or arithmetic becomes unrepresentable.
    pub fn depth(&self, other: &Self) -> Option<f64> {
        let candidates =
            self.normals.len() + other.normals.len() + self.edges.len() * other.edges.len();
        if candidates > MAX_AXES {
            return None;
        }
        let offset = sub(other.origin, self.origin);
        let mut best = f64::INFINITY;
        let mut seen = HashSet::new();
        let pairs = self.edges.iter().flat_map(|&a| {
            other
                .edges
                .iter()
                .filter_map(move |&b| direction(cross(a, b)))
        });
        for axis in self
            .normals
            .iter()
            .chain(&other.normals)
            .copied()
            .chain(pairs)
        {
            if !seen.insert(key(axis)) {
                continue;
            }
            if seen.len() * (self.vertices.len() + other.vertices.len()) > MAX_PROJECTIONS {
                return None;
            }
            let (a0, a1) = interval(&self.vertices, axis)?;
            let (b0, b1) = interval(&other.vertices, axis)?;
            let shift = dot(offset, axis);
            // Moving either way must carry the trailing support past the
            // opposite extreme. Intersection length fails for containment.
            let forward = a1 - (b0 + shift);
            let reverse = (b1 + shift) - a0;
            if !forward.is_finite() || !reverse.is_finite() {
                return None;
            }
            best = best.min(forward).min(reverse);
            if best <= 0.0 {
                return Some(0.0);
            }
        }
        Some(best)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(center: V3, radius: f64, angle: f64) -> Vec<[V3; 3]> {
        let (s, c) = angle.sin_cos();
        let vertex = |i: usize| {
            let coord = |bit: usize| if i & bit == 0 { -radius } else { radius };
            let (x, y, z) = (coord(1), coord(2), coord(4));
            [
                center[0] + c * x - s * y,
                center[1] + s * x + c * y,
                center[2] + z,
            ]
        };
        let mut triangles = Vec::new();
        for (u, v, w) in [(1, 2, 4), (2, 4, 1), (4, 1, 2)] {
            for i in [0, w] {
                triangles.push([i, i | u, i | u | v].map(vertex));
                triangles.push([i, i | v, i | u | v].map(vertex));
            }
        }
        triangles
    }

    #[test]
    fn separation_touch_and_overlap() {
        let a = Convex::new(&cube([0.0; 3], 1.0, 0.0)).unwrap();
        for (x, expected) in [(3.0, 0.0), (2.0, 0.0), (1.75, 0.25), (0.0, 2.0)] {
            let b = Convex::new(&cube([x, 0.0, 0.0], 1.0, 0.0)).unwrap();
            assert_eq!(a.depth(&b), Some(expected));
            assert_eq!(b.depth(&a), Some(expected));
        }
    }

    #[test]
    fn containment_requires_moving_past_the_outer_face() {
        let a = Convex::new(&cube([0.0; 3], 3.0, 0.0)).unwrap();
        let b = Convex::new(&cube([0.5, 0.0, 0.0], 1.0, 0.0)).unwrap();
        assert_eq!(a.depth(&b), Some(3.5));
        assert_eq!(b.depth(&a), Some(3.5));
    }

    #[test]
    fn rotated_face_limits_translation() {
        let a = Convex::new(&cube([0.0; 3], 1.0, 0.0)).unwrap();
        let angle = std::f64::consts::FRAC_PI_4;
        let b = Convex::new(&cube([1.5, 1.5, 0.0], 1.0, angle)).unwrap();
        let expected = 1.0 - std::f64::consts::FRAC_1_SQRT_2;
        assert!((a.depth(&b).unwrap() - expected).abs() < 1e-12);
    }

    #[test]
    fn rejects_dent_invalid_coordinates_and_excessive_input() {
        let mut mesh = cube([0.0; 3], 1.0, 0.0);
        for v in mesh.iter_mut().flatten() {
            if *v == [1.0; 3] {
                *v = [0.0; 3];
            }
        }
        assert!(Convex::new(&mesh).is_none());
        mesh[0][1][0] = f64::NAN;
        assert!(Convex::new(&mesh).is_none());
        assert!(Convex::new(&vec![mesh[1]; MAX_TRIANGLES + 1]).is_none());
    }
}
