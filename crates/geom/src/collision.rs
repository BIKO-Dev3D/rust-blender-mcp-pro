//! World-space queries on immutable, evaluated triangle snapshots.
use crate::collision_bvh::Tree;
use crate::convex_depth::Convex;
use std::cell::OnceCell;
use std::collections::HashMap;

type Point = [f64; 3];
type Triangle = [Point; 3];

pub struct Body {
    tris: Vec<Triangle>,
    indices: Vec<[u32; 3]>,
    lo: Point,
    hi: Point,
    tree: OnceCell<Tree>,
    solid: OnceCell<bool>,
    convex: OnceCell<Option<Convex>>,
    pub skipped: usize,
}

#[derive(Debug)]
pub struct Contact {
    pub intersects: bool,
    pub depth: Option<f64>,
    pub method: &'static str,
    pub relation: &'static str,
}

impl Body {
    pub fn point_gap(&self, p: Point) -> f64 {
        self.tree().nearest(p)
    }
    pub fn surface_gap(&self, b: &Self) -> f64 {
        self.tree().surface_gap(b.tree())
    }
    pub fn new(points: &[Point], indices: &[i32]) -> Result<Self, &'static str> {
        if !indices.len().is_multiple_of(3) || points.iter().flatten().any(|v| !v.is_finite()) {
            return Err("invalid or non-finite mesh data");
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut tris = Vec::with_capacity(indices.len() / 3);
        let mut ids = Vec::with_capacity(indices.len() / 3);
        for &idx in indices.as_chunks::<3>().0 {
            if idx.iter().any(|&i| i as usize >= points.len()) {
                return Err("invalid triangle vertex");
            }
            let t = idx.map(|i| points[i as usize]);
            let [a, b, c] = t;
            let u = crate::sub(b, a);
            let v = crate::sub(c, a);
            if [0, 1, 2].into_iter().all(|i| {
                let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                u[j] * v[k] == u[k] * v[j]
            }) {
                continue;
            }
            for p in t {
                for i in 0..3 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
            tris.push(t);
            ids.push(idx.map(|i| i as u32));
        }
        if tris.is_empty() {
            return Err("no nondegenerate triangles");
        }
        Ok(Self {
            skipped: indices.len() / 3 - tris.len(),
            tris,
            indices: ids,
            lo,
            hi,
            tree: OnceCell::new(),
            solid: OnceCell::new(),
            convex: OnceCell::new(),
        })
    }

    fn tree(&self) -> &Tree {
        self.tree.get_or_init(|| Tree::new(self.tris.clone()))
    }
    /// Signed garment vertex distances only when body edges form a closed surface.
    pub fn garment_clearance(&self, cloth: &Self) -> (f64, f64, bool) {
        let signed = self.solid();
        let tree = self.tree();
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut seen = std::collections::HashSet::new();
        for (tri, ids) in cloth.tris.iter().zip(&cloth.indices) {
            for (&p, &id) in tri.iter().zip(ids) {
                if !seen.insert(id) {
                    continue;
                }
                let mut d = tree.nearest(p);
                if signed && tree.contains(p) {
                    d = -d;
                }
                min = min.min(d);
                max = max.max(d);
            }
        }
        (min, max, signed)
    }
    pub fn min_z(&self) -> f64 {
        self.lo[2]
    }
    pub fn triangles(&self) -> usize {
        self.tris.len()
    }

    // Two oppositely oriented incidents per edge are necessary for solid queries.
    // This does not certify absence of self-intersections.
    fn solid(&self) -> bool {
        *self.solid.get_or_init(|| {
            let mut edges = HashMap::<(u32, u32), u8>::new();
            for &[a, b, c] in &self.indices {
                for (i, j) in [(a, b), (b, c), (c, a)] {
                    let mask = edges.entry((i.min(j), i.max(j))).or_default();
                    let bit = if i < j { 1 } else { 2 };
                    if *mask & bit != 0 {
                        return false;
                    }
                    *mask |= bit;
                }
            }
            edges.values().all(|&m| m == 3)
        })
    }
    fn convex(&self) -> Option<&Convex> {
        self.convex.get_or_init(|| Convex::new(&self.tris)).as_ref()
    }
    fn apart(&self, b: &Self, axes: usize) -> bool {
        (0..axes).any(|i| self.lo[i] > b.hi[i] || b.lo[i] > self.hi[i])
    }
    fn samples(&self, limit: usize) -> impl Iterator<Item = Point> + '_ {
        self.tris
            .iter()
            .step_by(self.tris.len().div_ceil(limit))
            .flat_map(|&[a, b, c]| {
                let center = [0, 1, 2].map(|i| (a[i] + b[i] + c[i]) / 3.);
                [a, b, c, center]
            })
    }
    fn intrusion(&self, other: &Self) -> Option<f64> {
        self.samples(128)
            .filter(|p| (0..3).all(|k| p[k] > other.lo[k] && p[k] < other.hi[k]))
            .filter_map(|p| {
                let d = other.tree().nearest(p);
                (d > 1e-10 && other.tree().contains(p)).then_some(d)
            })
            .reduce(f64::max)
    }

    pub fn contact(&self, b: &Self, depth: bool) -> Contact {
        if self.apart(b, 3) {
            return Contact {
                intersects: false,
                depth: depth.then_some(0.),
                method: "bounds",
                relation: "separate",
            };
        }
        let hit = self.tree().intersects(b.tree());
        let surface = Contact {
            intersects: hit,
            depth: None,
            method: "surface_only",
            relation: if hit {
                "surface_contact"
            } else {
                "no_surface_contact"
            },
        };
        if !depth || (!self.solid() && !b.solid()) {
            return surface;
        }
        if self.solid()
            && b.solid()
            && let (Some(a), Some(other)) = (self.convex(), b.convex())
            && let Some(d) = a.depth(other)
        {
            return Contact {
                intersects: hit,
                depth: Some(d),
                method: "convex_sat",
                relation: match (hit, d > 0.) {
                    (true, true) => "penetrating",
                    (false, true) => "contained",
                    (true, false) => "touching",
                    (false, false) => "separate",
                },
            };
        }
        // Test an open sheet only against a closed volume, never the reverse.
        let ab = b.solid().then(|| self.intrusion(b)).flatten();
        let ba = self.solid().then(|| b.intrusion(self)).flatten();
        let estimate = ab.into_iter().chain(ba).reduce(f64::max);
        Contact {
            intersects: hit,
            depth: estimate,
            method: "sampled_intrusion",
            relation: if estimate.is_some() {
                "interior_sample"
            } else if hit {
                "surface_contact"
            } else {
                "inconclusive"
            },
        }
    }

    /// First downward contact with an explicitly designated support.
    pub fn gap(&self, support: &Self, known_hit: Option<bool>) -> Option<f64> {
        if self.apart(support, 2) || support.lo[2] > self.hi[2] {
            return None;
        }
        if !self.apart(support, 3)
            && known_hit.unwrap_or_else(|| self.tree().intersects(support.tree()))
        {
            return Some(0.);
        }
        if !self.apart(support, 3) && support.solid() && support.tree().contains(self.tris[0][0]) {
            return Some(0.);
        }
        let low = self
            .tris
            .iter()
            .flatten()
            .min_by(|p, q| p[2].total_cmp(&q[2]))?;
        let seed = support.tree().down(*low);
        if seed == Some(self.lo[2] - support.hi[2]) {
            return seed;
        }
        self.tree().gap(support.tree(), seed)
    }
}
