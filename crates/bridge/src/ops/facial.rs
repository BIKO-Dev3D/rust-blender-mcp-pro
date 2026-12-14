//! Native relative shape-key math. Blender owns RNA storage and evaluation.
use crate::{
    error::{OpErr, OpResult, invalid},
    kwargs, lookup,
    px::{Obj, Px, foreach_get_f32, foreach_set_f32},
};
use bmcp_proto::{FacialAction as A, FacialArgs, Reply};
use pyo3::prelude::*;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
type R<T> = Result<T, OpErr>;

fn channels(visemes: bool) -> Vec<String> {
    if visemes {
        return "sil PP FF TH DD kk CH SS nn RR aa E I O U"
            .split_whitespace()
            .map(|n| format!("viseme_{n}"))
            .collect();
    }
    let mut out:Vec<_>="browInnerUp cheekPuff jawForward jawLeft jawOpen jawRight mouthClose mouthFunnel mouthLeft mouthPucker mouthRight mouthRollLower mouthRollUpper mouthShrugLower mouthShrugUpper tongueOut".split_whitespace().map(String::from).collect();
    for base in "browDown browOuterUp cheekSquint eyeBlink eyeLookDown eyeLookIn eyeLookOut eyeLookUp eyeSquint eyeWide mouthDimple mouthFrown mouthLowerDown mouthPress mouthSmile mouthStretch mouthUpperUp noseSneer".split_whitespace(){
 for side in ["Left","Right"]{out.push(format!("{base}{side}"))}}
    out
}
fn canonical(s: &str) -> String {
    for (suffix, word) in [
        ("_L", "Left"),
        ("_R", "Right"),
        (".L", "Left"),
        (".R", "Right"),
    ] {
        if let Some(base) = s.strip_suffix(suffix) {
            return format!("{base}{word}");
        }
    }
    s.to_owned()
}
fn opposite(s: &str) -> R<String> {
    for (a, b) in [
        ("Left", "Right"),
        ("Right", "Left"),
        (".L", ".R"),
        (".R", ".L"),
        ("_L", "_R"),
        ("_R", "_L"),
    ] {
        if let Some(base) = s.strip_suffix(a) {
            return Ok(format!("{base}{b}"));
        }
    }
    Err(invalid("Expected a sided key suffix"))
}
// A mesh entirely on one side of zero cannot be divided at the origin.
// Keep zero for ordinary centered rigs. Allow explicit planes for asymmetry.
fn default_plane(b: &[f32]) -> f32 {
    let (min, max) = b
        .iter()
        .step_by(3)
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &x| {
            (lo.min(x), hi.max(x))
        });
    if min >= 0. || max <= 0. {
        min * 0.5 + max * 0.5
    } else {
        0.
    }
}
// Estimate a scale-independent transition from the nearest 10% of
// deformation energy. When the lobes are separated, keep the gap clear.
fn adaptive_width(b: &[f32], s: &[f32], c: f32) -> R<f32> {
    let mut samples = Vec::new();
    let mut total = 0f64;
    let mut sides = [false; 2];
    for (p, q) in b.chunks_exact(3).zip(s.chunks_exact(3)) {
        let energy = (0..3)
            .map(|k| (f64::from(q[k]) - f64::from(p[k])).powi(2))
            .sum::<f64>();
        if energy > 0. {
            let x = p[0] - c;
            if x != 0. {
                sides[usize::from(x > 0.)] = true
            }
            samples.push((x.abs(), energy));
            total += energy;
        }
    }
    if !sides[0] || !sides[1] {
        return Err(invalid("Expected a bilateral sculpt. Check symmetry plane"));
    }
    samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let nearest = samples[0].0;
    let mut acc = 0.;
    for (dist, energy) in samples {
        acc += energy;
        if dist > 0. && acc >= total * 0.1 {
            return Ok(if nearest > 0.25 * dist {
                nearest
            } else {
                1.5 * dist
            });
        }
    }
    Err(invalid("No bilateral displacement"))
}
fn split(b: &[f32], s: &[f32], c: f32, width: f32, smooth: bool) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (b.to_vec(), b.to_vec());
    for i in (0..b.len()).step_by(3) {
        let w = (0.5 + (b[i] - c) / (2. * width)).clamp(0., 1.);
        let w = if smooth { w * w * (3. - 2. * w) } else { w };
        for j in i..i + 3 {
            let d = s[j] - b[j];
            l[j] += w * d;
            r[j] += (1. - w) * d
        }
    }
    (l, r)
}
// Require a unique, reciprocal correspondence. Never copy unpaired deltas.
fn mirror(b: &[f32], s: &[f32], c: f32) -> R<Vec<f32>> {
    let eps = b
        .iter()
        .step_by(3)
        .map(|x| (x - c).abs())
        .fold(0f32, f32::max)
        .max(1e-6)
        * 1e-5;
    let cell = |x: f32, y: f32, z: f32| {
        (
            (x / eps).floor() as i64,
            (y / eps).floor() as i64,
            (z / eps).floor() as i64,
        )
    };
    let mut grid = HashMap::new();
    for i in (0..b.len()).step_by(3) {
        grid.entry(cell(b[i] - c, b[i + 1], b[i + 2]))
            .or_insert_with(Vec::new)
            .push(i)
    }
    let mut out = b.to_vec();
    for i in (0..b.len()).step_by(3) {
        let (x, y, z) = cell(c - b[i], b[i + 1], b[i + 2]);
        let mut matched = None;
        for u in -1..=1 {
            for v in -1..=1 {
                for w in -1..=1 {
                    if let Some(js) = grid.get(&(x + u, y + v, z + w)) {
                        for &j in js {
                            if (b[i] - c + b[j] - c)
                                .hypot(b[i + 1] - b[j + 1])
                                .hypot(b[i + 2] - b[j + 2])
                                <= eps
                                && matched.replace(j).is_some()
                            {
                                return Err(invalid("Ambiguous mirror correspondence"));
                            }
                        }
                    }
                }
            }
        }
        let j = matched.ok_or_else(|| invalid("Asymmetric basis, mirror cancelled"))?;
        for k in 0..3 {
            out[i + k] += (s[j + k] - b[j + k]) * if k == 0 { -1. } else { 1. }
        }
    }
    Ok(out)
}
fn coords(key: &Obj<'_>, n: usize) -> R<Vec<f32>> {
    let data = key.g("data")?;
    if data.len()? != n {
        return Err(invalid("Vertex count mismatch"));
    }
    let a = foreach_get_f32(&data, "co", 3 * n)?;
    if !a.iter().all(|v| v.is_finite()) {
        return Err(invalid("Nonfinite shape key"));
    }
    Ok(a)
}
pub fn run(py: Python<'_>, a: &FacialArgs) -> OpResult {
    let ob = lookup::object(py, &a.object)?;
    if ob.string("type")? != "MESH" {
        return Err(invalid("Expected mesh"));
    }
    let mesh = ob.g("data")?;
    let n = mesh.g("vertices")?.len()?;
    let sk = mesh.opt("shape_keys")?;
    let keys = match sk.as_ref() {
        Some(k) => k.g("key_blocks")?.each()?,
        None => vec![],
    };
    let names: Vec<String> = keys
        .iter()
        .map(|k| k.string("name"))
        .collect::<PyResult<_>>()?;
    let mut ids: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, s) in names.iter().enumerate().skip(1) {
        ids.entry(canonical(s)).or_default().push(i)
    }
    let resolve = |s: &str| -> R<usize> {
        if let Some(i) = names.iter().skip(1).position(|k| k == s) {
            return Ok(i + 1);
        }
        match ids.get(&canonical(s)).map(Vec::as_slice) {
            Some([i]) => Ok(*i),
            _ => Err(invalid(format!("Missing or ambiguous key {s}"))),
        }
    };
    let ok = |v: serde_json::Value| Ok(Reply::text(v.to_string()));
    if a.action == A::Report {
        let mut peaks = BTreeMap::new();
        let mut flat = vec![];
        if !keys.is_empty() {
            let basis = coords(&keys[0], n)?;
            for k in keys.iter().skip(1) {
                let name = k.string("name")?;
                let reference = k.g("relative_key")?;
                let other;
                let b = if reference.string("name")? == names[0] {
                    &basis
                } else {
                    other = coords(&reference, n)?;
                    &other
                };
                let s = coords(k, n)?;
                let peak = b
                    .chunks_exact(3)
                    .zip(s.chunks_exact(3))
                    .map(|(x, y)| {
                        (x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)
                    })
                    .fold(0f32, f32::max)
                    .sqrt();
                if peak < 1e-6 {
                    flat.push(name)
                } else {
                    peaks.insert(name, (peak * 1e7).round() / 1e7);
                }
            }
        }
        let missing: Vec<_> = channels(false)
            .into_iter()
            .filter(|s| !ids.contains_key(s))
            .collect();
        let mut v = json!({"keys":keys.len().saturating_sub(1),"vertices":n,"unsculpted":flat,"missing":missing.len(),"ambiguous":ids.iter().filter(|(_,v)|v.len()>1).map(|(s,_)|s).collect::<Vec<_>>()});
        if a.detail {
            v["max_offset"] = json!(peaks);
            v["arkit_missing"] = json!(missing)
        }
        return ok(v);
    }
    if n == 0 || ob.string("mode")? != "OBJECT" || mesh.i("users")? > 1 || !mesh.b("is_editable")? {
        return Err(invalid("Need editable, single-user mesh in object mode"));
    }
    if let Some(k) = &sk {
        if !k.b("use_relative")? {
            return Err(invalid("Requires relative shape keys"));
        }
    }
    if a.action == A::Pose {
        let weights = a
            .weights
            .as_ref()
            .filter(|w| !w.is_empty())
            .ok_or_else(|| invalid("Provide weights"))?;
        let mut plan = BTreeMap::new();
        for (name, &w) in weights {
            let i = resolve(name)?;
            let k = &keys[i];
            if !(0.0..=1.0).contains(&w)
                || k.b("mute")?
                || k.f("slider_min")? > w as f64
                || k.f("slider_max")? < (w as f64)
                || plan.insert(i, (k.f("value")?, w)).is_some()
            {
                return Err(invalid(format!(
                    "Muted, duplicate or invalid weight {name}"
                )));
            }
        }
        let apply = || -> R<()> {
            for (&i, &(_, w)) in &plan {
                keys[i].setattr("value", w)?;
            }
            Ok(())
        };
        if let Err(e) = apply() {
            for (&i, &(old, _)) in &plan {
                keys[i].setattr("value", old)?
            }
            return Err(e);
        }
        return ok(json!({"applied":plan.len()}));
    }
    let mut plane = None;
    let mut transition = None;
    let mut add: Vec<(String, Option<Vec<f32>>)> = vec![];
    if matches!(a.action, A::Arkit | A::Visemes) {
        for name in channels(a.action == A::Visemes) {
            if !ids.contains_key(&name) {
                add.push((name, None))
            }
        }
    } else {
        let name = a
            .source
            .as_deref()
            .ok_or_else(|| invalid("Provide source"))?;
        let idx = resolve(name)?;
        if keys[idx].g("relative_key")?.string("name")? != names[0]
            || !keys[idx].string("vertex_group")?.is_empty()
        {
            return Err(invalid("Need an unmasked Basis-relative source"));
        }
        let b = coords(&keys[0], n)?;
        let s = coords(&keys[idx], n)?;
        let center = a.center.unwrap_or_else(|| default_plane(&b));
        plane = Some(center);
        let width = match (a.action, a.falloff) {
            (A::Split, None) => adaptive_width(&b, &s, center)?,
            (_, Some(w)) => w,
            _ => 1.,
        };
        if !center.is_finite() || !width.is_finite() || width <= 0. {
            return Err(invalid("Invalid plane or falloff"));
        }
        if s == b {
            return Err(invalid("Unsculpted source"));
        }
        if a.action == A::Split {
            transition = Some(width);
            let (l, r) = split(&b, &s, center, width, a.falloff.is_none());
            if l == b || r == b {
                return Err(invalid(
                    "Split would leave an empty side. Check source, center and falloff",
                ));
            }
            add.push((format!("{name}Left"), Some(l)));
            add.push((format!("{name}Right"), Some(r)));
        } else {
            add.push((opposite(&names[idx])?, Some(mirror(&b, &s, center)?)))
        }
    }
    for (name, _) in &add {
        if name.len() > 63 || ids.contains_key(&canonical(name)) || names.contains(name) {
            return Err(invalid(format!("Protected or too long destination {name}")));
        }
    }
    if add.is_empty() {
        return ok(json!({"created":0}));
    }
    let count = add.len();
    if keys.is_empty() {
        add.insert(0, ("Basis".into(), None))
    }
    let mut made = vec![];
    let result = (|| -> R<()> {
        for (name, values) in &add {
            let k = ob.kw(
                "shape_key_add",
                &kwargs!(py,"name"=>name.as_str(),"from_mix"=>false),
            )?;
            made.push(k.clone());
            if k.string("name")? != *name {
                return Err(invalid("Unexpected key rename"));
            }
            if let Some(v) = values {
                foreach_set_f32(&k.g("data")?, "co", v)?
            }
            k.setattr("value", 0.)?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        for k in made.iter().rev() {
            ob.call_method1("shape_key_remove", (k,))?;
        }
        return Err(e);
    }
    let mut result = json!({"created":count});
    if let Some(c) = plane {
        result["center"] = json!(c);
    }
    if let Some(w) = transition {
        result["falloff"] = json!(w)
    }
    ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plane() {
        assert_eq!(default_plane(&[712., 0., 0., 10474., 0., 0.]), 5593.);
        assert_eq!(default_plane(&[-7., 0., 0., -1., 0., 0.]), -4.);
        assert_eq!(default_plane(&[-7., 0., 0., 8., 0., 0.]), 0.);
    }
    #[test]
    fn adaptive() {
        let b = [-2., 0., 0., 2., 0., 0.];
        let s = [-2., 1., 0., 2., 1., 0.];
        assert_eq!(adaptive_width(&b, &s, 0.).ok(), Some(2.));
        assert!(adaptive_width(&b, &s, 3.).is_err());
        let (l, r) = split(&b, &s, 0., 2., true);
        assert_eq!([l[1], l[4], r[1], r[4]], [0., 1., 1., 0.]);
    }
    #[test]
    fn sets() {
        assert_eq!(channels(false).len(), 52);
        assert_eq!(channels(true).len(), 15);
        assert_eq!(canonical("eyeBlink_L"), "eyeBlinkLeft");
    }
    #[test]
    fn blend() {
        let (l, r) = split(
            &[-1., 0., 0., 0., 0., 0., 1., 0., 0.],
            &[-1., 1., 0., 0., 1., 0., 1., 1., 0.],
            0.,
            0.2,
            false,
        );
        assert_eq!([l[1], l[4], l[7]], [0., 0.5, 1.]);
        assert_eq!(r[4], 0.5);
    }
    #[test]
    fn reflect() {
        assert_eq!(
            mirror(&[-1., 0., 0., 1., 0., 0.], &[-1., 0., 0., 2., 1., 0.], 0.).ok(),
            Some(vec![-2., 1., 0., 1., 0., 0.])
        );
        assert!(mirror(&[1., 0., 0.], &[1., 0., 0.], 0.).is_err());
    }
}
