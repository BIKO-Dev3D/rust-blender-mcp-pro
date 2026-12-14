//! Native skin weights and posed edge audit. RNA only for scene access.
use super::{
    mesh::Borrowed,
    util::{matrix, set_parent},
};
use crate::{
    error::{OpErr, OpResult, invalid},
    lookup,
    px::{Obj, Px, bpy, foreach_get_f32, foreach_get_i32},
};
use bmcp_proto::{Reply, SkinAction, SkinArgs};
use pyo3::{prelude::*, types::PyDict};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

type V = [f64; 3];
type Segment = (V, V);
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn world(m: &[Vec<f64>], v: V) -> V {
    std::array::from_fn(|i| m[i][3] + m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}
fn points(mesh: &Obj<'_>, m: &[Vec<f64>]) -> Result<Vec<V>, OpErr> {
    let vs = mesh.g("vertices")?;
    let p: Vec<_> = foreach_get_f32(&vs, "co", 3 * vs.len()?)?
        .chunks_exact(3)
        .map(|v| world(m, [v[0] as f64, v[1] as f64, v[2] as f64]))
        .collect();
    if p.is_empty() || p.iter().flatten().any(|x| !x.is_finite()) {
        return Err(invalid("Empty or invalid vertices"));
    }
    Ok(p)
}
// The axial penalty reduces bleed past a joint. Use relative distances for scale invariance.
fn cost(p: V, (a, b): Segment) -> f64 {
    let d = sub(b, a);
    let v = sub(p, a);
    let l = dot(d, d);
    let t = dot(d, v) / l;
    // Taper inside the ends so the two scores cross with a nonzero slope at joints.
    let inset = (0.24 * (dot(v, v) / l - t * t).max(0.).sqrt()).min(0.12);
    let excess = t - t.clamp(inset, 1. - inset);
    let radial = sub(v, d.map(|x| x * t));
    dot(radial, radial) + l * (0.94 * excess * excess + 0.001)
}
const UNITS: u16 = 4096;
// For nearly straight, unbranched chains, estimate joint radius from the
// local shell. A shared transition plane suppresses circumferential ripples.
struct Joint {
    pivot: V,
    axis: V,
    width: f64,
}
fn joints(p: &[V], members: &[usize], bones: &[Segment]) -> BTreeMap<(usize, usize), Joint> {
    let mut out = BTreeMap::new();
    for (i, &(a, b)) in bones.iter().enumerate() {
        let v = sub(b, a);
        let l = dot(v, v).sqrt();
        let mut next = bones.iter().enumerate().filter(|(_, s)| s.0 == b);
        let Some((j, &(_, c))) = next.next() else {
            continue;
        };
        if next.next().is_some() {
            continue;
        }
        let w = sub(c, b);
        let r = dot(w, w).sqrt();
        if dot(v, w) < 0.98 * l * r {
            continue;
        }
        let axis = v.map(|x| x / l);
        let span = l.min(r);
        let mut samples = Vec::new();
        for &k in members {
            let d = sub(p[k], b);
            let z = dot(d, axis);
            let rad = (dot(d, d) - z * z).max(0.).sqrt();
            if z.abs() < 0.075 * span && rad < 0.45 * span {
                samples.push(rad)
            }
        }
        if samples.len() < 6 {
            continue;
        }
        let mid = samples.len() / 2;
        let radius = *samples.select_nth_unstable_by(mid, f64::total_cmp).1;
        if radius > 0. {
            out.insert(
                (i, j),
                Joint {
                    pivot: b,
                    axis,
                    width: (1.8 * radius).min(0.48 * span),
                },
            );
        }
    }
    out
}
fn transition(t: f64) -> f64 {
    let x = t.clamp(-1., 1.);
    0.5 + x * (1.1 - 0.7 * x.abs() + 0.1 * x * x)
}
fn smooth(w: &mut [Vec<(usize, u16)>], links: &[i32], limit: usize, clean: f64) {
    // One damped Jacobi pass. Keep hard interiors and island boundaries intact.
    let mut sum = vec![Vec::<(usize, f64)>::new(); w.len()];
    for edge in links.chunks_exact(2) {
        let (i, j) = (edge[0] as usize, edge[1] as usize);
        for (a, b) in [(i, j), (j, i)] {
            if w[a].len() < 2 {
                continue;
            }
            for &(id, value) in &w[b] {
                if let Some(slot) = sum[a].iter_mut().find(|x| x.0 == id) {
                    slot.1 += f64::from(value)
                } else {
                    sum[a].push((id, f64::from(value)))
                }
            }
        }
    }
    for (row, mut neighbors) in w.iter_mut().zip(sum) {
        if neighbors.is_empty() {
            continue;
        }
        let n = neighbors.iter().map(|x| x.1).sum::<f64>() / f64::from(UNITS);
        for &(id, value) in row.iter() {
            let add = 4. * n * f64::from(value);
            if let Some(slot) = neighbors.iter_mut().find(|x| x.0 == id) {
                slot.1 += add
            } else {
                neighbors.push((id, add))
            }
        }
        neighbors.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
        neighbors.truncate(limit);
        *row = normalize(neighbors, clean);
    }
}
fn volume6(p: &[V], triangles: &[i32]) -> f64 {
    triangles
        .chunks_exact(3)
        .map(|t| {
            let a = sub(p[t[0] as usize], p[0]);
            let b = sub(p[t[1] as usize], p[0]);
            let c = sub(p[t[2] as usize], p[0]);
            dot(
                a,
                [
                    b[1] * c[2] - b[2] * c[1],
                    b[2] * c[0] - b[0] * c[2],
                    b[0] * c[1] - b[1] * c[0],
                ],
            )
        })
        .sum::<f64>()
        .abs()
}
fn weights(
    p: V,
    bones: &[Segment],
    limit: usize,
    clean: f64,
    planes: &BTreeMap<(usize, usize), Joint>,
) -> Vec<(usize, u16)> {
    let mut best = Vec::with_capacity(limit + 1);
    for (i, &bone) in bones.iter().enumerate() {
        let c = cost(p, bone);
        let k = best.partition_point(|&(_, x)| x <= c);
        if k < limit {
            best.insert(k, (i, c));
            best.truncate(limit)
        }
    }
    if best.len() >= 2 {
        let (a, b) = (best[0].0, best[1].0);
        for pair in [(a, b), (b, a)] {
            if let Some(j) = planes.get(&pair) {
                let t = dot(sub(p, j.pivot), j.axis) / j.width;
                let w = transition(t);
                let mut row = vec![(pair.0, 1. - w), (pair.1, w)];
                if w > 0.5 {
                    row.reverse()
                }
                return normalize(row, clean);
            }
        }
    }
    let min = best[0].1;
    for (_, v) in &mut best {
        *v = (min / *v).powi(2)
    }
    normalize(best, clean)
}
fn normalize(mut best: Vec<(usize, f64)>, clean: f64) -> Vec<(usize, u16)> {
    let total = best.iter().map(|b| b.1).sum::<f64>();
    let first = best[0].0;
    best.retain(|&(i, w)| i == first || w >= clean * total);
    let sum = best.iter().map(|b| b.1).sum::<f64>();
    // Quantize for grouped RNA writes and keep an exact unit sum.
    let mut left = UNITS;
    for (_, w) in best.iter_mut().skip(1) {
        *w = (*w / sum * f64::from(UNITS)).round();
        left -= *w as u16
    }
    best[0].1 = f64::from(left);
    best.into_iter()
        .filter(|x| x.1 > 0.)
        .map(|(i, w)| (i, w as u16))
        .collect()
}
// Partition disconnected shells so a nearby limb cannot steal a foot or sleeve.
// Admit bones whose midpoint is inside the shell bounds. Small accessories
// without a bone centre follow the closest segment to the shell centre.
fn islands(p: &[V], edges: &[i32], bones: &[Segment]) -> Vec<(Vec<usize>, Vec<usize>)> {
    let mut adj = vec![Vec::new(); p.len()];
    for pair in edges.chunks_exact(2) {
        let i = pair[0] as usize;
        let j = pair[1] as usize;
        adj[i].push(j);
        adj[j].push(i)
    }
    let mut seen = vec![false; p.len()];
    let mut jobs = vec![];
    for i in 0..p.len() {
        if seen[i] {
            continue;
        }
        let mut lo = p[i];
        let mut hi = p[i];
        let mut members = vec![i];
        seen[i] = true;
        let mut next = 0;
        while next < members.len() {
            let j = members[next];
            next += 1;
            for axis in 0..3 {
                lo[axis] = lo[axis].min(p[j][axis]);
                hi[axis] = hi[axis].max(p[j][axis])
            }
            for &k in &adj[j] {
                if !seen[k] {
                    seen[k] = true;
                    members.push(k)
                }
            }
        }
        let mut allowed = vec![];
        let mut nearest = (0, f64::INFINITY);
        let center = std::array::from_fn(|j| (lo[j] + hi[j]) * 0.5);
        for (id, &(a, b)) in bones.iter().enumerate() {
            if (0..3).all(|j| (lo[j]..=hi[j]).contains(&((a[j] + b[j]) * 0.5))) {
                allowed.push(id)
            }
            let d = cost(center, (a, b));
            if d < nearest.1 {
                nearest = (id, d)
            }
        }
        if allowed.is_empty() {
            allowed.push(nearest.0)
        }
        jobs.push((members, allowed))
    }
    jobs
}
pub fn run(py: Python<'_>, a: &SkinArgs) -> OpResult {
    let bind = a.action == SkinAction::Bind;
    let limit = a.limit.unwrap_or(4);
    let clean = a.clean.unwrap_or(0.01);
    if !(1..=8).contains(&limit)
        || !(0.0..1.0).contains(&clean)
        || a.meshes.is_empty()
        || a.meshes.iter().collect::<HashSet<_>>().len() != a.meshes.len()
    {
        return Err(invalid(
            "Use unique mesh names, limit 1..8 and clean in [0,1)",
        ));
    }
    let arm = lookup::object(py, &a.armature)?;
    if arm.string("type")? != "ARMATURE" || arm.string("mode")? == "EDIT" {
        return Err(invalid("Expected armature outside edit mode"));
    }
    bpy(py)?
        .path("context.view_layer")?
        .call_method0("update")?;
    let mat = matrix(&arm)?;
    let mut names = vec![];
    let mut bones = vec![];
    for b in arm.path("data.bones")?.each()? {
        if !b.b("use_deform")? {
            continue;
        }
        let h = world(&mat, b.g("head_local")?.extract()?);
        let t = world(&mat, b.g("tail_local")?.extract()?);
        let l = dot(sub(h, t), sub(h, t));
        if l <= 0. || !l.is_finite() {
            return Err(invalid("Degenerate deform bone"));
        }
        names.push(b.string("name")?);
        bones.push((h, t));
    }
    if bones.is_empty() {
        return Err(invalid("No deform bones"));
    }
    let mut jobs = vec![];
    let mut report = BTreeMap::new();
    let mut ok = true;
    for name in &a.meshes {
        let o = lookup::object(py, name)?;
        if o.string("type")? != "MESH" || o.string("mode")? != "OBJECT" {
            return Err(invalid("Expected mesh in object mode"));
        }
        let mesh = o.g("data")?;
        let m = matrix(&o)?;
        let p = points(&mesh, &m)?;
        let mut groups = HashSet::new();
        for g in o.g("vertex_groups")?.each()? {
            if names.contains(&g.string("name")?) {
                groups.insert(g.i("index")?);
            }
        }
        let mut linked = false;
        for md in o.g("modifiers")?.each()? {
            if md.string("type")? == "ARMATURE" {
                if bind {
                    return Err(invalid(format!("{name} already has an armature modifier")));
                }
                linked |= md.g("object")?.eq(&arm)?
                    && md.b("show_viewport")?
                    && md.b("use_vertex_groups")?;
            }
        }
        if bind {
            if !groups.is_empty()
                || mesh.i("users")? > 1
                || !o.g("parent")?.is_none()
                || !o.b("is_editable")?
                || !mesh.b("is_editable")?
            {
                return Err(invalid(format!(
                    "{name} needs an editable single-user mesh without parent or existing deform groups"
                )));
            }
            let edges = mesh.g("edges")?;
            let links = foreach_get_i32(&edges, "vertices", edges.len()? * 2)?;
            jobs.push((name, o, p, links));
            continue;
        }
        let (mut empty, mut high, mut bad, mut max) = (0, 0, 0, 0);
        for v in mesh.g("vertices")?.try_iter()? {
            let mut n = 0;
            let mut sum = 0.;
            for g in v?.g("groups")?.try_iter()? {
                let g = g?;
                let w = g.f("weight")?;
                if groups.contains(&g.i("group")?) && w > 0. {
                    sum += w;
                    n += 1
                }
            }
            max = max.max(n);
            empty += usize::from(n == 0);
            high += usize::from(n > limit);
            bad += usize::from((sum - 1.).abs() > 1e-4);
        }
        let ev = Borrowed::get(py, &o, true)?;
        let q = points(&ev.mesh, &m)?;
        if p.len() != q.len() {
            return Err(invalid(
                "Pose check requires unchanged vertex count and order",
            ));
        }
        let e = mesh.g("edges")?;
        let mut ratios = vec![];
        for edge in foreach_get_i32(&e, "vertices", 2 * e.len()?)?.chunks_exact(2) {
            let (i, j) = (edge[0] as usize, edge[1] as usize);
            let d = sub(p[i], p[j]);
            let f = sub(q[i], q[j]);
            if dot(d, d) > 0. {
                ratios.push((dot(f, f) / dot(d, d)).sqrt())
            }
        }
        let extreme = ratios
            .iter()
            .filter(|&&r| !(0.5..=1.5).contains(&r))
            .count();
        mesh.call_method0("calc_loop_triangles")?;
        let tris = mesh.g("loop_triangles")?;
        let triangles = foreach_get_i32(&tris, "vertices", tris.len()? * 3)?;
        let rest = volume6(&p, &triangles);
        let volume_ratio = (rest > 0.).then(|| volume6(&q, &triangles) / rest);
        let worst = ratios.iter().copied().reduce(f64::max);
        let mean = ratios.iter().map(|r| (r - 1.).abs()).sum::<f64>() / ratios.len().max(1) as f64;
        ok &= linked && high + bad + empty == 0;
        report.insert(name,json!({"linked":linked,"vertices":p.len(),"unweighted":empty,"over_limit":high,"max_influences":max,"bad_sum":bad,"edges":ratios.len(),"extreme":extreme,"signed_volume_ratio_abs":volume_ratio,"max_ratio":worst,"mean_abs_strain":mean}));
    }
    if !bind {
        return Ok(Reply::text(
            json!({"weights_ok":ok,"meshes":report}).to_string(),
        ));
    }
    for (name, o, p, links) in jobs {
        let mut bins = vec![BTreeMap::<u16, Vec<usize>>::new(); bones.len()];
        let mut max = 0;
        let mut rows = vec![vec![]; p.len()];
        for (members, ids) in islands(&p, &links, &bones) {
            let local: Vec<_> = ids.iter().map(|&i| bones[i]).collect();
            let planes = joints(&p, &members, &local);
            for i in members {
                let v = p[i];
                rows[i] = weights(v, &local, limit, clean, &planes)
                    .into_iter()
                    .map(|(id, w)| (ids[id], w))
                    .collect();
            }
        }
        smooth(&mut rows, &links, limit, clean);
        for (i, w) in rows.into_iter().enumerate() {
            max = max.max(w.len());
            for (b, val) in w {
                bins[b].entry(val).or_default().push(i)
            }
        }
        let groups = o.g("vertex_groups")?;
        let mut used = 0;
        for (b, bin) in bins.into_iter().enumerate() {
            if bin.is_empty() {
                continue;
            }
            used += 1;
            let args = PyDict::new(py);
            args.set_item("name", &names[b])?;
            let g = groups.call_method("new", (), Some(&args))?;
            for (w, ids) in bin {
                g.call_method1("add", (ids, f64::from(w) / f64::from(UNITS), "REPLACE"))?;
            }
        }
        set_parent(&o, Some(&arm))?;
        let md = o
            .g("modifiers")?
            .call_method1("new", ("Skin", "ARMATURE"))?;
        md.setattr("object", &arm)?;
        report.insert(
            name,
            json!({"vertices":p.len(),"groups":used,"max_influences":max}),
        );
    }
    bpy(py)?
        .path("context.view_layer")?
        .call_method0("update")?;
    let mut r = Reply::text("Bound");
    r.data = Some(json!({"meshes":report}));
    Ok(r)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scale_and_joint() {
        for s in [0.001, 1., 1000.] {
            let b = [([0.; 3], [s, 0., 0.]), ([s, 0., 0.], [2. * s, 0., 0.])];
            // Equal weights can tie in either order. Compare by bone index.
            let mut joint = weights([s, s / 5., 0.], &b, 4, 0.01, &BTreeMap::new());
            joint.sort_unstable_by_key(|&(bone, _)| bone);
            assert_eq!(joint, vec![(0, 2048), (1, 2048)]);
            assert_eq!(
                weights([0.; 3], &b, 4, 0.01, &BTreeMap::new()),
                vec![(0, 4096)]
            );
        }
    }
    #[test]
    fn separate_limbs() {
        let bones = [([0.; 3], [0., 0., 1.]), ([0.3, 0., 0.], [0.3, 0., 1.])];
        let p = [[-0.2, 0., 0.], [0.19, 0., 1.], [0.2, 0., 0.], [0.4, 0., 1.]];
        let parts = islands(&p, &[0, 1, 2, 3], &bones);
        assert_eq!(parts[0].1, vec![0]);
        assert_eq!(parts[1].1, vec![1]);
    }
    #[test]
    fn symmetric_transition() {
        for i in 0..=100 {
            let x = i as f64 / 100.;
            assert!((transition(x) + transition(-x) - 1.).abs() < 1e-10);
            assert!(transition(x) >= transition(x - 0.01));
        }
        assert!((transition(1.) - 1.).abs() < 1e-10);
    }
    #[test]
    fn normalization() {
        let b = [([0.; 3], [1., 0., 0.]); 10];
        for n in 1..=8 {
            let w = weights([0.; 3], &b, n, 0., &BTreeMap::new());
            assert_eq!(w.len(), n);
            assert_eq!(w.iter().map(|x| x.1).sum::<u16>(), UNITS);
        }
        assert_eq!(weights([0.; 3], &b, 4, 0.9, &BTreeMap::new()).len(), 1);
    }
}
