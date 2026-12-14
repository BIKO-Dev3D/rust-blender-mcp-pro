//! FK retargeting. Only the scene sampling and action I/O use Blender RNA.
use crate::{
    error::{OpErr, OpResult, invalid},
    kwargs, lookup,
    px::{Obj, Px, bpy, foreach_set_f32, foreach_set_i32},
};
use bmcp_proto::{Reply, RetargetAction, RetargetArgs};
use pyo3::prelude::*;
use serde_json::json;
use std::collections::BTreeMap;
type V = [f64; 3];
type Q = [f64; 4];
type R<T> = Result<T, OpErr>;
fn dot<const N: usize>(a: [f64; N], b: [f64; N]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
pub(super) fn mul([a, b, c, d]: Q, [e, f, g, h]: Q) -> Q {
    [
        a * e - b * f - c * g - d * h,
        a * f + b * e + c * h - d * g,
        a * g - b * h + c * e + d * f,
        a * h + b * g - c * f + d * e,
    ]
}
pub(super) fn inv([w, x, y, z]: Q) -> Q {
    [w, -x, -y, -z]
}
fn rot(q: Q, [x, y, z]: V) -> V {
    let [_, a, b, c] = mul(mul(q, [0., x, y, z]), inv(q));
    [a, b, c]
}
pub(super) fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub(super) q: Q,
    pub(super) t: V,
    pub(super) s: f64,
}
impl Pose {
    fn from(m: [[f64; 4]; 4]) -> R<Self> {
        if m.iter().flatten().any(|v| !v.is_finite()) {
            return Err(invalid("Nonfinite pose transform"));
        }
        let mut a = [[0.; 3]; 3];
        let mut scale = [0.; 3];
        for j in 0..3 {
            let v = [m[0][j], m[1][j], m[2][j]];
            scale[j] = dot(v, v).sqrt();
            if scale[j] < 1e-10 || !scale[j].is_finite() {
                return Err(invalid("Singular transform"));
            }
            for i in 0..3 {
                a[i][j] = v[i] / scale[j]
            }
        }
        let [x, y, z] = a;
        let det = dot(
            x,
            [
                y[1] * z[2] - y[2] * z[1],
                y[2] * z[0] - y[0] * z[2],
                y[0] * z[1] - y[1] * z[0],
            ],
        );
        if (det - 1.).abs() > 1e-5 || scale.iter().any(|s| (s / scale[0] - 1.).abs() > 1e-4) {
            return Err(invalid(
                "Apply nonuniform scale, reflection or shear before retargeting",
            ));
        }
        let tr = x[0] + y[1] + z[2];
        let mut q = [0.; 4];
        if tr > 0. {
            q = [1. + tr, z[1] - y[2], x[2] - z[0], y[0] - x[1]]
        } else {
            let i = if x[0] > y[1] && x[0] > z[2] {
                0
            } else if y[1] > z[2] {
                1
            } else {
                2
            };
            let j = (i + 1) % 3;
            let k = (i + 2) % 3;
            q[0] = a[k][j] - a[j][k];
            q[1 + i] = 1. + a[i][i] - a[j][j] - a[k][k];
            q[1 + j] = a[i][j] + a[j][i];
            q[1 + k] = a[i][k] + a[k][i];
        }
        let n = dot(q, q).sqrt();
        Ok(Self {
            q: q.map(|x| x / n),
            t: [m[0][3], m[1][3], m[2][3]],
            s: scale[0],
        })
    }
    pub(super) fn read(o: &Obj<'_>, key: &str) -> R<Self> {
        Self::from(o.g(key)?.extract()?)
    }
    fn compose(self, b: Self) -> Self {
        let d = rot(self.q, b.t);
        Self {
            q: mul(self.q, b.q),
            t: std::array::from_fn(|i| self.t[i] + d[i] * self.s),
            s: self.s * b.s,
        }
    }
    fn relative(self, b: Self) -> Self {
        Self {
            q: mul(inv(self.q), b.q),
            t: rot(inv(self.q), sub(b.t, self.t)).map(|x| x / self.s),
            s: b.s / self.s,
        }
    }
}
fn key(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let mut n = lower.rsplit(':').next().unwrap();
    for pre in ["def-", "org-", "def_", "org_", "cc_base_", "bn_", "b_"] {
        if let Some(v) = n.strip_prefix(pre) {
            n = v;
            break;
        }
    }
    for pre in ["bip01 ", "bip01_", "bip1 ", "bip1_"] {
        if let Some(v) = n.strip_prefix(pre) {
            n = v;
            break;
        }
    }
    let mut side = "";
    for (label, t) in [
        ("left", "l"),
        ("right", "r"),
        (".l", "l"),
        (".r", "r"),
        ("_l", "l"),
        ("_r", "r"),
    ] {
        if let Some(v) = n.strip_suffix(label) {
            n = v;
            side = t;
            break;
        }
    }
    for (label, t) in [
        ("left", "l"),
        ("right", "r"),
        ("l ", "l"),
        ("r ", "r"),
        ("l_", "l"),
        ("r_", "r"),
        ("l.", "l"),
        ("r.", "r"),
    ] {
        if let Some(v) = n.strip_prefix(label) {
            n = v;
            side = t;
            break;
        }
    }
    let split = n
        .rsplit_once('.')
        .filter(|(_, end)| end.len() == 3 && end.chars().all(|c| c.is_ascii_digit()));
    if let Some((base, _)) = split {
        for (suffix, lr) in [(".l", "l"), (".r", "r"), ("_l", "l"), ("_r", "r")] {
            if let Some(stem) = base.strip_suffix(suffix) {
                side = lr;
                n = stem;
                break;
            }
        }
    }
    let core: String = n.chars().filter(char::is_ascii_alphanumeric).collect();
    let part = match core.as_str() {
        "pelvis" | "hips" => "hips",
        "clavicle" | "collar" => "shoulder",
        "arm" | "uparm" => "upperarm",
        "lowerarm" | "elbow" => "forearm",
        "wrist" => "hand",
        "upleg" | "upperleg" | "hip" => "thigh",
        "lowerleg" | "calf" | "knee" | "leg" => "shin",
        "ankle" => "foot",
        "ball" | "toes" | "toebase" => "toe",
        _ => &core,
    };
    format!("{part}:{side}")
}
struct Bone {
    name: String,
    parent: Option<usize>,
    rest: Pose,
}
fn bones(arm: &Obj<'_>) -> R<Vec<Bone>> {
    if arm.string("type")? != "ARMATURE" || arm.string("mode")? == "EDIT" {
        return Err(invalid("Use two armatures outside edit mode"));
    }
    let mut out: Vec<Bone> = vec![];
    for b in arm.path("data.bones")?.each()? {
        let parent = if let Some(p) = b.opt("parent")? {
            let n = p.string("name")?;
            Some(
                out.iter()
                    .position(|v| v.name == n)
                    .ok_or_else(|| invalid("Invalid bone order"))?,
            )
        } else {
            None
        };
        out.push(Bone {
            name: b.string("name")?,
            parent,
            rest: Pose::read(&b, "matrix_local")?,
        })
    }
    Ok(out)
}
fn spine(n: &str) -> bool {
    let k = key(n);
    let s = k
        .trim_end_matches(':')
        .trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(
        s,
        "spine" | "chest" | "upperchest" | "torso" | "back" | "abdomen"
    )
}
fn auto(src: &[Bone], dst: &[Bone]) -> (BTreeMap<String, String>, Vec<String>) {
    let mut map = BTreeMap::new();
    let mut ambiguous = vec![];
    let ss: Vec<_> = src.iter().filter(|b| spine(&b.name)).collect();
    let ts: Vec<_> = dst.iter().filter(|b| spine(&b.name)).collect();
    let mut by_key = BTreeMap::<String, Vec<&str>>::new();
    for s in src {
        by_key.entry(key(&s.name)).or_default().push(&s.name)
    }
    for d in dst {
        let n = &d.name;
        let s = if spine(n) && !ss.is_empty() && ss.len() != ts.len() {
            let i = ts.iter().position(|b| b.name == *n).unwrap();
            let den = (ts.len() - 1).max(1);
            &ss[(i * (ss.len() - 1) + den / 2) / den].name
        } else if src.iter().any(|b| b.name == *n) {
            n
        } else if let Some(matches) = by_key.get(&key(n)) {
            if matches.len() != 1 {
                ambiguous.push(n.clone());
                continue;
            }
            matches[0]
        } else if spine(n) && !ss.is_empty() {
            &ss[ts.iter().position(|b| b.name == *n).unwrap()].name
        } else {
            continue;
        };
        map.insert(n.clone(), s.to_string());
    }
    (map, ambiguous)
}
// Compare paired rest distances, independent of where the two objects stand.
// Pick the lowest corresponding joint below both hips. A pelvis-only
// mapping uses distance from the local origin, then object scale.
fn hip_ratio(
    source: Pose,
    target: Pose,
    sh: Pose,
    th: Pose,
    pairs: impl Iterator<Item = (Pose, Pose)>,
) -> f64 {
    let height = |world: Pose, p: Pose| rot(world.q, p.t)[2] * world.s;
    let (h, k) = (height(source, sh), height(target, th));
    let mut best = 0.;
    let mut ratio = if h.abs() > 1e-6 && k / h > 0. {
        k / h
    } else {
        target.s / source.s
    };
    for (a, b) in pairs {
        let x = h - height(source, a);
        let y = k - height(target, b);
        if x > 1e-6 && y > 1e-6 && x > best {
            best = x;
            ratio = y / x
        }
    }
    ratio
}
pub(super) fn angle(a: Q, b: Q) -> f64 {
    let [w, x, y, z] = mul(a, inv(b));
    (2. * (x * x + y * y + z * z).sqrt().atan2(w.abs())).to_degrees()
}
fn curve(
    py: Python<'_>,
    bag: &Obj<'_>,
    path: &str,
    idx: usize,
    group: &str,
    pts: &[f32],
    linear: i32,
) -> R<()> {
    let kw = kwargs!(py,"index"=>idx,"group_name"=>group);
    let fc = bag
        .g("fcurves")?
        .call_method("ensure", (path,), Some(&kw))?;
    let k = fc.g("keyframe_points")?;
    let n = pts.len() / 2;
    k.call_method1("add", (n,))?;
    foreach_set_f32(&k, "co", pts)?;
    foreach_set_i32(&k, "interpolation", &vec![linear; n])?;
    fc.call_method0("update")?;
    Ok(())
}
pub fn run(py: Python<'_>, a: &RetargetArgs) -> OpResult {
    if a.source == a.target {
        return Err(invalid("Use distinct source and target rigs"));
    }
    let src = lookup::object(py, &a.source)?;
    let dst = lookup::object(py, &a.target)?;
    let s = bones(&src)?;
    let d = bones(&dst)?;
    let (map, ambiguous) = if let Some(m) = &a.map {
        (m.clone(), vec![])
    } else {
        auto(&s, &d)
    };
    for (t, v) in &map {
        if !d.iter().any(|b| b.name == *t) || !s.iter().any(|b| b.name == *v) {
            return Err(invalid(format!("Unknown bone in {t} -> {v}")));
        }
    }
    let hips = a
        .hips
        .clone()
        .or_else(|| map.keys().find(|k| key(k) == "hips:").cloned());
    if hips.as_ref().is_some_and(|h| !map.contains_key(h)) {
        return Err(invalid("Hips must be a mapped target bone"));
    }
    let missing: Vec<_> = d
        .iter()
        .filter(|b| !map.contains_key(&b.name))
        .map(|b| &b.name)
        .collect();
    if a.action == RetargetAction::Preview {
        return Ok(Reply::text(
            json!({"map":map,"unmapped":missing,"ambiguous":ambiguous,"hips":hips}).to_string(),
        ));
    }
    if map.is_empty() || !ambiguous.is_empty() {
        return Err(invalid(
            "Use preview and provide unambiguous target-to-source map",
        ));
    }
    let check = a.action == RetargetAction::Check;
    if !check && let Some(ad) = dst.opt("animation_data")? {
        if ad.opt("action")?.is_some()
            || ad.g("nla_tracks")?.len()? > 0
            || ad.g("drivers")?.len()? > 0
        {
            return Err(invalid("Target already animated. Use a fresh FK rig"));
        }
    }
    if src.path("data")?.string("pose_position")? != "POSE"
        || dst.path("data")?.string("pose_position")? != "POSE"
    {
        return Err(invalid("Enable pose position on both rigs"));
    }
    let [start, end] = match a.frames {
        Some(r) => r,
        None => {
            let r = src
                .path("animation_data.action.frame_range")
                .map_err(|_| invalid("Supply frames or a source action"))?
                .extract::<[f64; 2]>()?;
            r.map(|x| x.round() as i32)
        }
    };
    let count = i64::from(end) - i64::from(start) + 1;
    if !(1..=10000).contains(&count)
        || count * map.len() as i64 > 500000
        || start < -1048574
        || end > 1048574
    {
        return Err(invalid("Use 1..10000 frames, up to 500000 mapped samples"));
    }
    let bp = bpy(py)?;
    let scene = bp.path("context.scene")?;
    let old = scene.i("frame_current")?;
    let fraction = scene.f("frame_subframe")?;
    let target = dst.path("pose.bones")?;
    let source = src.path("pose.bones")?;
    let mut observed = vec![];
    let mut links = vec![];
    let mut hi = None;
    for (i, b) in d.iter().enumerate() {
        let pb = target.get_item(&b.name)?;
        if check {
            observed.push(pb.clone());
        }
        if !check
            && (pb.g("constraints")?.len()? > 0 || !pb.g("bone")?.b("use_inherit_rotation")?)
        {
            return Err(invalid(
                "Use unconstrained FK target bones with inherited rotation",
            ));
        }
        if !check {
            let basis = Pose::read(&pb, "matrix_basis")?;
            let keyed_hip = Some(&b.name) == hips.as_ref() && !a.in_place;
            if (basis.s - 1.).abs() > 1e-5
                || (!keyed_hip && dot(basis.t, basis.t) > 1e-10)
                || (!map.contains_key(&b.name) && angle(basis.q, [1., 0., 0., 0.]) > 0.001)
            {
                return Err(invalid(format!(
                    "Reset unkeyed pose offsets on {} before baking",
                    b.name
                )));
            }
        }
        if Some(&b.name) == hips.as_ref() && !a.in_place {
            if pb.g("bone")?.b("use_connect")? || !pb.g("bone")?.b("use_local_location")? {
                return Err(invalid("Use unconnected hips with local location"));
            }
            hi = Some(i)
        }
        links.push(if let Some(n) = map.get(&b.name) {
            Some((
                source.get_item(n)?,
                s.iter().find(|x| x.name == *n).unwrap().rest,
            ))
        } else {
            None
        });
    }
    let mut keys = vec![Vec::<Q>::new(); d.len()];
    let mut locations = vec![];
    let mut ratio = 1.;
    let mut max_angle = 0_f64;
    let mut max_pos = 0_f64;
    let mut worst = None;
    let mut max_motion = 0_f64;
    let sample = (|| -> R<()> {
        scene.call_method1("frame_set", (start,))?;
        let sw = Pose::read(&src, "matrix_world")?;
        let tw = Pose::read(&dst, "matrix_world")?;
        if let Some(i) = hi {
            ratio = hip_ratio(
                sw,
                tw,
                links[i].as_ref().unwrap().1,
                d[i].rest,
                links
                    .iter()
                    .zip(&d)
                    .filter_map(|(link, b)| link.as_ref().map(|(_, r)| (*r, b.rest))),
            );
        }
        let base: Vec<_> = d
            .iter()
            .map(|b| {
                b.parent
                    .map(|i| d[i].rest.relative(b.rest))
                    .unwrap_or(b.rest)
            })
            .collect();
        let reference: Vec<_> = links
            .iter()
            .zip(&d)
            .map(|(link, b)| {
                link.as_ref()
                    .map(|(_, rest)| (sw.compose(*rest), tw.compose(b.rest)))
            })
            .collect();
        let mut poses = vec![tw; d.len()];
        for f in start..=end {
            if f != start {
                scene.call_method1("frame_set", (f,))?;
            }
            let world = Pose::read(&src, "matrix_world")?;
            let actual_world = if check {
                Pose::read(&dst, "matrix_world")?
            } else {
                tw
            };
            for (i, b) in d.iter().enumerate() {
                let mut p = b.parent.map(|j| poses[j]).unwrap_or(tw).compose(base[i]);
                if let Some((pb, _)) = &links[i] {
                    let current = world.compose(Pose::read(pb, "matrix")?);
                    let (origin, goal) = reference[i].unwrap();
                    let q = mul(mul(current.q, inv(origin.q)), goal.q);
                    let mut local = mul(inv(p.q), q);
                    if !check {
                        if keys[i].last().is_some_and(|&prev| dot(prev, local) < 0.) {
                            local = local.map(|v| -v)
                        }
                        keys[i].push(local);
                    }
                    if hi == Some(i) {
                        let movement = sub(current.t, origin.t);
                        let pos = std::array::from_fn(|k| goal.t[k] + movement[k] * ratio);
                        if !check {
                            locations.push(rot(inv(p.q), sub(pos, p.t)).map(|v| v / p.s));
                        }
                        max_motion = max_motion.max(dot(movement, movement).sqrt() * ratio);
                        p.t = pos;
                    }
                    if check {
                        let got = actual_world.compose(Pose::read(&observed[i], "matrix")?);
                        let delta = angle(mul(got.q, inv(goal.q)), mul(current.q, inv(origin.q)));
                        if delta > max_angle {
                            max_angle = delta;
                            worst = Some((&b.name, f))
                        }
                        if Some(&b.name) == hips.as_ref() {
                            let diff = sub(got.t, p.t);
                            max_pos = max_pos.max(dot(diff, diff).sqrt());
                        }
                    }
                    p.q = q;
                }
                poses[i] = p;
            }
        }
        Ok(())
    })();
    scene.call_method("frame_set", (old,), Some(&kwargs!(py,"subframe"=>fraction)))?;
    sample?;
    if check {
        return Ok(Reply::text(json!({"mapped":map.len(),"unmapped":missing.len(),"frames":count,"samples":count*map.len() as i64,"max_degrees":max_angle,"worst_bone_frame":worst,"hip_error":hips.as_ref().map(|_|max_pos),"hip_scale":hi.map(|_|ratio),"hip_motion":hi.map(|_|max_motion)}).to_string()));
    }
    let linear = bp
        .path("types.Keyframe.bl_rna.properties")?
        .get_item("interpolation")?
        .g("enum_items")?
        .get_item("LINEAR")?
        .i("value")? as i32;
    let name = format!("{}|{}", a.target, a.name.as_deref().unwrap_or("Retarget"));
    let action = bp.path("data.actions")?.call_method1("new", (name,))?;
    let slot = action
        .g("slots")?
        .kw("new", &kwargs!(py,"id_type"=>"OBJECT","name"=>&a.target))?;
    let layer = action.g("layers")?.call_method1("new", ("Motion",))?;
    let strip = layer
        .g("strips")?
        .kw("new", &kwargs!(py,"type"=>"KEYFRAME"))?;
    let bag = strip.call_method("channelbag", (&slot,), Some(&kwargs!(py,"ensure"=>true)))?;
    for (i, b) in d.iter().enumerate() {
        if keys[i].is_empty() {
            continue;
        }
        let pb = target.get_item(&b.name)?;
        pb.setattr("rotation_mode", "QUATERNION")?;
        for k in 0..if hi == Some(i) { 7 } else { 4 } {
            let path = pb
                .call_method1(
                    "path_from_id",
                    (if k < 4 {
                        "rotation_quaternion"
                    } else {
                        "location"
                    },),
                )?
                .extract::<String>()?;
            let mut pts = Vec::with_capacity(2 * count as usize);
            for (j, &q) in keys[i].iter().enumerate() {
                pts.push((start + j as i32) as f32);
                pts.push(if k < 4 { q[k] } else { locations[j][k - 4] } as f32)
            }
            curve(py, &bag, &path, k % 4, &b.name, &pts, linear)?;
        }
    }
    let ad = dst.call_method0("animation_data_create")?;
    ad.setattr("action", &action)?;
    ad.setattr("action_slot", &slot)?;
    scene.call_method("frame_set", (old,), Some(&kwargs!(py,"subframe"=>fraction)))?;
    let mut r = Reply::text("Motion baked");
    r.data = Some(
        json!({"action":action.string("name")?,"frames":[start,end],"mapped":map.len(),"unmapped":missing.len(),"hips_scale":ratio,"translation":hi.is_some()}),
    );
    Ok(r)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sides() {
        assert_eq!(key("mixamorig:LeftUpLeg"), key("DEF-thigh.L"));
        assert_ne!(key("LeftArm"), key("RightArm"));
    }
    #[test]
    fn translation_independent() {
        let pose = |z| Pose {
            q: [1., 0., 0., 0.],
            t: [0., 0., z],
            s: 1.,
        };
        assert_eq!(
            hip_ratio(
                pose(9.),
                pose(-4.),
                pose(2.),
                pose(3.),
                [(pose(1.), pose(1.5))].into_iter()
            ),
            1.5
        );
        assert!(angle([1., 0., 0., 0.], [-1., 0., 0., 0.]) < 1e-6);
        assert_eq!(key("Bip01 L Forearm"), key("DEF-forearm.L.001"));
    }
    #[test]
    fn aliases_are_not_silently_overwritten() {
        let bone = |s: &str| Bone {
            name: s.to_owned(),
            parent: None,
            rest: Pose {
                q: [1., 0., 0., 0.],
                t: [0.; 3],
                s: 1.,
            },
        };
        let (map, ambiguous) = auto(
            &[bone("LeftArm"), bone("upperarm.L")],
            &[bone("DEF-upper_arm.L")],
        );
        assert!(map.is_empty());
        assert_eq!(ambiguous, vec!["DEF-upper_arm.L"]);
    }
    #[test]
    fn rotation() {
        let a = Pose::from([
            [0., -2., 0., 1.],
            [2., 0., 0., 2.],
            [0., 0., 2., 3.],
            [0., 0., 0., 1.],
        ])
        .ok()
        .expect("uniform scale must be supported");
        let b = a.relative(a.compose(a));
        assert!(dot(sub(a.t, b.t), sub(a.t, b.t)) < 1e-12);
        assert!((dot(a.q, b.q) - 1.).abs() < 1e-10)
    }
}
