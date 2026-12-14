//! Read-only evaluated motion checks. Blender supplies animation data and scene samples.
use super::{
    animate::channels,
    retarget::{Pose, angle, inv, mul, sub},
};
use crate::{
    error::{OpErr, OpResult, invalid},
    kwargs, lookup,
    px::{Obj, Px, bpy, foreach_get_f32},
};
use bmcp_proto::{AnimationQaAction as Mode, AnimationQaArgs as Args, Reply};
use pyo3::prelude::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type R<T> = Result<T, OpErr>;
type V = [f64; 3];
type Q = [f64; 4];
type M = [[f64; 4]; 4];
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn xy(a: V, b: V) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn point(m: &M, p: V) -> V {
    std::array::from_fn(|i| m[i][3] + m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2])
}
fn angular(a: Q, b: Q) -> V {
    let [w, x, y, z] = mul(inv(a), b);
    let v = [x, y, z];
    let n = len(v);
    if n < 1e-12 {
        return [0.; 3];
    }
    let factor = 2. * n.atan2(w.abs()).to_degrees() * w.signum() / n;
    v.map(|c| c * factor)
}
fn hitch([a, b, c, d]: [V; 4], tol: f64) -> bool {
    let (x, y, z) = (sub(b, a), sub(c, b), sub(d, c));
    let jerk = len(sub(y, std::array::from_fn(|i| (x[i] + z[i]) * 0.5)));
    let lo = len(b).min(len(c));
    let hi = len(a).min(len(d));
    (jerk > tol && jerk > len(x).max(len(z)))
        || (dot(a, b) > 0. && dot(b, c) > 0. && dot(c, d) > 0. && hi - lo > tol && lo < hi * 0.5)
}
fn seam(sc: &Obj<'_>, ob: &Obj<'_>, a: &Args, [start, end]: [i32; 2]) -> R<Value> {
    let rot = a.tol_deg.unwrap_or(0.5);
    let pos = a.tol_pos.unwrap_or(0.001);
    if !rot.is_finite() || !pos.is_finite() || rot < 0. || pos < 0. {
        return Err(invalid("Use finite nonnegative tolerances"));
    }
    let rig = ob.string("type")? == "ARMATURE";
    let targets = if rig {
        ob.path("pose.bones")?.each()?
    } else {
        vec![ob.clone()]
    };
    if targets.is_empty() {
        return Err(invalid("No bones to evaluate"));
    }
    let names = targets
        .iter()
        .map(|b| b.string("name"))
        .collect::<PyResult<Vec<_>>>()?;
    let mut moved = BTreeSet::new();
    let mut root = None;
    if let Some(n) = &a.root {
        let i = names
            .iter()
            .position(|k| k == n && rig)
            .ok_or_else(|| invalid("Unknown root bone"))?;
        root = Some(i);
        moved.insert(n.clone());
        for child in targets[i].g("children_recursive")?.each()? {
            moved.insert(child.string("name")?);
        }
    }
    let speed = end - start >= 4;
    let mut frames = vec![end - 2, end - 1, end, start, start + 1, start + 2];
    if !speed {
        frames = vec![end, start]
    }
    let mut samples = vec![];
    for f in frames {
        sc.call_method1("frame_set", (f,))?;
        let mut poses = targets
            .iter()
            .map(|b| Pose::read(b, if rig { "matrix" } else { "matrix_world" }))
            .collect::<R<Vec<_>>>()?;
        if let Some(i) = root {
            let p = poses[i].t;
            for (b, k) in poses.iter_mut().zip(&names) {
                if moved.contains(k) {
                    b.t[0] -= p[0];
                    b.t[1] -= p[1];
                }
            }
        }
        samples.push(poses);
    }
    let mut faults = vec![];
    let mut pops = 0;
    let mut hitches = 0;
    for (i, n) in names.iter().enumerate() {
        let v = |k: usize| samples[k][i];
        let j = if speed { 2 } else { 0 };
        let deg = angle(v(j).q, v(j + 1).q);
        let dist = len(sub(v(j).t, v(j + 1).t));
        let pop = deg > rot || dist > pos || (v(j).s - v(j + 1).s).abs() > 1e-4;
        let angular_hitch = speed && hitch([0, 1, 3, 4].map(|k| angular(v(k).q, v(k + 1).q)), rot);
        let linear_hitch = speed && hitch([0, 1, 3, 4].map(|k| sub(v(k + 1).t, v(k).t)), pos);
        pops += usize::from(pop);
        hitches += usize::from(angular_hitch || linear_hitch);
        if (pop || angular_hitch || linear_hitch) && faults.len() < 8 {
            faults.push(json!({"name":n,"deg":round(deg),"distance":round(dist),"pop":pop,"angular":angular_hitch,"linear":linear_hitch}))
        }
    }
    Ok(
        json!({"pass":if pops+hitches>0{Some(false)}else{speed.then_some(true)},"frames":[start,end],"checked":names.len(),"pops":pops,"hitches":hitches,"speed_checked":speed,"issues":faults}),
    )
}
fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}
fn curves(ob: &Obj<'_>, [lo, hi]: [i32; 2]) -> R<Value> {
    let fcs = channels(ob)?;
    if fcs.is_empty() {
        return Err(invalid("No curves for the active slot"));
    }
    let mut quats = BTreeMap::<String, [Option<Obj<'_>>; 4]>::new();
    let mut times = BTreeMap::<String, BTreeSet<i32>>::new();
    let mut scale = BTreeSet::new();
    let mut flat = 0;
    let mut keyed = 0;
    for (_, fc) in &fcs {
        let path = fc.string("data_path")?;
        if fc.b("mute")? {
            continue;
        }
        let keys = fc.g("keyframe_points")?;

        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        for k in keys.try_iter()? {
            let k = k?;
            let p = k.g("co")?.extract::<[f32; 2]>()?;
            if p[0] < lo as f32 || p[0] > hi as f32 {
                continue;
            }
            if !p.iter().all(|x| x.is_finite()) {
                return Err(invalid("Nonfinite keyframe"));
            }
            keyed += 1;
            flat += usize::from(matches!(
                k.string("interpolation")?.as_str(),
                "LINEAR" | "CONSTANT"
            ));
            min = min.min(p[1]);
            max = max.max(p[1]);
            if let Some((b, _)) = path.split_once("].") {
                times
                    .entry(b.to_string())
                    .or_default()
                    .insert(p[0].round() as i32);
            }
        }
        if path.ends_with("scale") && max - min > 0.0001 {
            scale.insert(path.clone());
        }
        if path.ends_with("rotation_quaternion") {
            let k = fc.i("array_index")? as usize;
            if k < 4 {
                quats.entry(path).or_default()[k] = Some(fc.clone())
            }
        }
    }
    let mut flips = 0;
    let mut invalid_q = 0;
    let mut examples = vec![];
    let mut incomplete = 0;
    for (name, group) in quats {
        let g: Vec<_> = group.into_iter().flatten().collect();
        if g.len() != 4 {
            incomplete += 1;
            continue;
        }
        let mut ts = vec![];
        for c in &g {
            let k = c.g("keyframe_points")?;
            for item in k.try_iter()? {
                let f = item?.g("co")?.get_item(0)?.extract::<f32>()?;
                if f >= lo as f32 && f <= hi as f32 {
                    ts.push(f)
                }
            }
        }
        ts.sort_by(f32::total_cmp);
        ts.dedup();
        let mut prev = None;
        for f in ts {
            let mut q = [0f64; 4];
            for (v, c) in q.iter_mut().zip(&g) {
                *v = c.call_method1("evaluate", (f,))?.extract()?
            }
            let bad =
                q.iter().map(|v| v * v).sum::<f64>() < 1e-12 || q.iter().any(|x| !x.is_finite());
            let flip =
                prev.is_some_and(|p: Q| p.iter().zip(q).map(|(x, y)| x * y).sum::<f64>() < 0.);
            if bad {
                invalid_q += 1
            }
            if flip {
                flips += 1
            }
            if (flip || bad) && examples.len() < 4 {
                examples.push(json!([name, f, if bad { "invalid" } else { "flip" }]))
            }
            prev = (!bad).then_some(q);
        }
    }
    let mut constrained = 0;
    if ob.string("type")? == "ARMATURE" {
        for b in ob.path("pose.bones")?.each()? {
            for c in b.g("constraints")?.each()? {
                if c.b("enabled")? && c.f("influence")? > 0. {
                    constrained += 1;
                    break;
                }
            }
        }
    }
    let sparse: Vec<_> = times.values().filter(|s| s.len() > 2).collect();
    let sync = sparse.len() > 2
        && sparse.iter().all(|s| *s == sparse[0])
        && sparse[0]
            .iter()
            .zip(sparse[0].iter().skip(1))
            .any(|(x, y)| y - x > 2);
    Ok(
        json!({"curves":fcs.len(),"keys":keyed,"linear_or_held":flat,"scaled":scale.len(),"constraints":constrained,"synchronized":sync,"flips":flips,"invalid":invalid_q,"partial_quaternions":incomplete,"examples":examples}),
    )
}
#[derive(Clone, Copy)]
struct Contact {
    z: f64,
    ends: [V; 2],
}
fn foot(samples: &[Contact], height: f64, ground: f64, start: i32, stationary: bool) -> Value {
    let (idx, low) = samples
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.z.total_cmp(&b.1.z))
        .unwrap();
    let gap = low.z - ground;
    let band = height * 0.03;
    let below = samples.iter().filter(|s| s.z < ground - band).count();
    let mut longest = 0;
    let mut worst = 0.;
    let mut slide = None;
    let mut speeds = vec![];
    let mut first = start;
    let mut finish = |speeds: &mut Vec<f64>, first: i32| {
        let n = speeds.len();
        longest = longest.max(n);
        if n >= 2 {
            let total = speeds.iter().sum::<f64>();
            let mean = total / n as f64;
            let deviation =
                (speeds.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64).sqrt();
            let drift = if stationary {
                mean > height * 0.001 && deviation > 0.3 * mean
            } else {
                total > 0.02 * height
            };
            if drift && total > worst {
                worst = total;
                slide = Some([first, first + n as i32])
            }
        }
        speeds.clear();
    };
    for (i, pair) in samples.windows(2).enumerate() {
        let [a, b] = [pair[0], pair[1]];
        if a.z.max(b.z) <= ground + band && a.z.min(b.z) >= ground - band {
            if speeds.is_empty() {
                first = start + i as i32
            }
            speeds.push(xy(a.ends[0], b.ends[0]).min(xy(a.ends[1], b.ends[1])));
        } else {
            finish(&mut speeds, first)
        }
    }
    finish(&mut speeds, first);
    json!({"gap":round(gap),"lowest_frame":start+idx as i32,"below":below,"hover":gap>band,"slide":slide,"slide_distance":round(worst),"contact_steps":longest})
}
fn contact(sc: &Obj<'_>, ob: &Obj<'_>, a: &Args, [start, end]: [i32; 2]) -> R<Value> {
    if ob.string("type")? != "ARMATURE"
        || a.feet.len() > 16
        || a.feet.iter().collect::<BTreeSet<_>>().len() != a.feet.len()
    {
        return Err(invalid("Use an armature and up to 16 unique feet"));
    }
    let mut feet = vec![];
    for n in &a.feet {
        feet.push(
            ob.path("pose.bones")?
                .get_item(n)
                .map_err(|_| invalid(format!("Unknown foot {n}")))?,
        );
    }
    let mut skins = vec![];
    let mut covered = vec![false; feet.len()];
    for o in sc.g("objects")?.each()? {
        if o.string("type")? != "MESH" || !o.call_method0("find_armature")?.eq(ob)? {
            continue;
        }
        let names = o
            .g("vertex_groups")?
            .each()?
            .iter()
            .map(|g| g.string("name"))
            .collect::<PyResult<Vec<_>>>()?;
        let vs = o.path("data.vertices")?;
        let mut selected = vec![];
        for (i, v) in vs.try_iter()?.enumerate() {
            let mut best = 0.;
            let mut id = None;
            for g in v?.g("groups")?.try_iter()? {
                let g = g?;
                let w = g.f("weight")?;
                if w > best {
                    best = w;
                    id = names
                        .get(g.i("group")? as usize)
                        .and_then(|n| a.feet.iter().position(|v| v == n))
                }
            }
            if let Some(k) = id {
                covered[k] = true;
                selected.push((i, k))
            }
        }
        if !selected.is_empty() {
            skins.push((o, vs.len()?, selected))
        }
    }
    let mut tracks = vec![vec![]; feet.len()];
    let dg = bpy(ob.py())?
        .g("context")?
        .call_method0("evaluated_depsgraph_get")?;
    let mut height = 0.;
    let mut ground = 0.;
    for f in start..=end {
        sc.call_method1("frame_set", (f,))?;
        let mw: M = ob.g("matrix_world")?.extract()?;
        if f == start {
            ground = a.ground_z.unwrap_or(mw[2][3]);
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for b in ob.path("data.bones")?.each()? {
                for attr in ["head_local", "tail_local"] {
                    let z = point(&mw, b.g(attr)?.extract()?)[2];
                    lo = lo.min(z);
                    hi = hi.max(z)
                }
            }
            height = hi - lo;
            if height < 1e-8 || !height.is_finite() || !ground.is_finite() {
                return Err(invalid("Invalid rig height or ground"));
            }
        }
        let mut low = vec![f64::INFINITY; feet.len()];
        for (o, n, ids) in &skins {
            let ev = o.call_method1("evaluated_get", (&dg,))?;
            let m: M = ev.g("matrix_world")?.extract()?;
            let vs = ev.path("data.vertices")?;
            if vs.len()? != *n {
                return Err(invalid(
                    "Contact scan needs stable vertex count and ordering",
                ));
            }
            let co = foreach_get_f32(&vs, "co", 3 * n)?;
            for &(i, k) in ids {
                let z = m[2][0] * co[3 * i] as f64
                    + m[2][1] * co[3 * i + 1] as f64
                    + m[2][2] * co[3 * i + 2] as f64
                    + m[2][3];
                if !z.is_finite() {
                    return Err(invalid("Invalid sole vertex"));
                }
                low[k] = low[k].min(z)
            }
        }
        for (k, b) in feet.iter().enumerate() {
            let ends = [
                point(&mw, b.g("head")?.extract()?),
                point(&mw, b.g("tail")?.extract()?),
            ];
            let z = if covered[k] {
                low[k]
            } else {
                ends[0][2].min(ends[1][2])
            };
            tracks[k].push(Contact { z, ends });
        }
    }
    let stationary = a.in_place.unwrap_or_else(|| {
        tracks
            .iter()
            .all(|t| xy(t[0].ends[0], t.last().unwrap().ends[0]) < 0.1 * height)
    });
    let mut out = BTreeMap::new();
    for (i, t) in tracks.iter().enumerate() {
        let mut v = foot(t, height, ground, start, stationary);
        v["source"] = json!(if covered[i] { "mesh" } else { "bone" });
        out.insert(&a.feet[i], v);
    }
    Ok(json!({"ground":ground,"band":round(height*0.03),"in_place":stationary,"feet":out}))
}
pub fn run(py: Python<'_>, a: &Args) -> OpResult {
    let ob = lookup::object(py, &a.object)?;
    let act = ob
        .path("animation_data.action")
        .map_err(|_| invalid("No active action"))?;
    if act.is_none() || act.b("is_empty")? || ob.path("animation_data.action_slot")?.is_none() {
        return Err(invalid("No active action slot"));
    }
    let range = match a.frames {
        Some(r) => r,
        None => act
            .g("frame_range")?
            .extract::<[f64; 2]>()?
            .map(|x| x.round() as i32),
    };
    let [lo, hi] = range;
    if hi <= lo || lo < -1048574 || hi > 1048574 || hi - lo >= 10000 {
        return Err(invalid("Use 2 to 10000 inclusive frames"));
    }
    let sc = bpy(py)?.path("context.scene")?;
    let old = sc.i("frame_current")?;
    let fraction = sc.f("frame_subframe")?;
    let res = (|| -> R<Value> {
        match a.action {
            Mode::Loop => {
                if !a.feet.is_empty() || a.ground_z.is_some() || a.in_place.is_some() {
                    return Err(invalid("Foot checks require audit"));
                }
                seam(&sc, &ob, a, range)
            }
            Mode::Audit => {
                if a.root.is_some() || a.tol_pos.is_some() || a.tol_deg.is_some() {
                    return Err(invalid("Root and seam tolerances require loop"));
                }
                if a.feet.is_empty() && (a.ground_z.is_some() || a.in_place.is_some()) {
                    return Err(invalid("Supply feet for contact options"));
                }
                let keys = curves(&ob, range)?;
                let contacts = if a.feet.is_empty() {
                    Value::Null
                } else {
                    contact(&sc, &ob, a, range)?
                };
                Ok(json!({"frames":range,"keys":keys,"contact":contacts}))
            }
        }
    })();
    if sc.i("frame_current")? != old || sc.f("frame_subframe")? != fraction {
        sc.call_method("frame_set", (old,), Some(&kwargs!(py,"subframe"=>fraction)))?;
    }
    Ok(Reply::text(res?.to_string()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortest_arc() {
        assert_eq!(angular([1., 0., 0., 0.], [-1., 0., 0., 0.]), [0.; 3]);
    }
    #[test]
    fn reversal() {
        let v = [1., 0., 0.];
        let w = [-1., 0., 0.];
        assert!(hitch([v, v, w, w], 0.01));
        assert!(!hitch([v; 4], 0.01));
    }
    #[test]
    fn separate_plants() {
        let p = |x, z| Contact {
            ends: [[x, 0., z]; 2],
            z,
        };
        let mut t = [p(0., 0.), p(0.01, 0.), p(0., 0.2), p(1., 0.), p(1.01, 0.)];
        assert!(foot(&t, 1., 0., 1, false)["slide"].is_null());
        t[2] = p(0.5, -0.2);
        assert_eq!(foot(&t, 1., 0., 1, false)["lowest_frame"], 3);
        t[2] = p(0.5, 0.);
        assert_eq!(foot(&t, 1., 0., 1, false)["slide"], json!([1, 5]));
    }
}
