//! Native rest hierarchy planning and validation. Blender owns RNA and edit mode.
use super::util::{matrix, mode_set, select_only};
use crate::{
    error::{OpErr, OpResult, invalid},
    lookup,
    px::{Obj, Px, bpy, foreach_get_bool, foreach_get_f32},
};
use bmcp_proto::{Reply, RigAction, RigArgs, RigBone};
use pyo3::prelude::*;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

type V = [f64; 3];
type R<T> = Result<T, OpErr>;
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn mirror([x, y, z]: V) -> V {
    [-x, y, z]
}
fn unit(v: V) -> R<V> {
    let l = len(v);
    if !l.is_finite() || l < 1e-6 {
        return Err(invalid("Degenerate bone or parallel up vector"));
    }
    Ok(v.map(|x| x / l))
}
fn roll_axis(head: V, tail: V, up: Option<V>) -> R<V> {
    let y = unit(sub(tail, head))?;
    let u = up.unwrap_or(if y[2].abs() > 0.999 {
        [0., 1., 0.]
    } else {
        [0., 0., 1.]
    });
    unit(sub(u, y.map(|x| x * dot(u, y))))
}
fn partner(name: &str) -> Option<String> {
    for (a, b) in [
        (".L", ".R"),
        ("_L", "_R"),
        (".l", ".r"),
        ("_l", "_r"),
        ("Left", "Right"),
        ("left", "right"),
    ] {
        if name.contains(a) {
            return Some(name.replace(a, b));
        }
        if name.contains(b) {
            return Some(name.replace(b, a));
        }
    }
    None
}
fn checked_name(n: &str) -> R<()> {
    if n.trim().is_empty() || n.len() > 63 || n.contains('\0') {
        return Err(invalid("Names must be nonempty and at most 63 bytes"));
    }
    Ok(())
}
fn reply(d: Value) -> Reply {
    let mut r = Reply::text("Rig updated.");
    r.data = Some(d);
    r
}
fn plan(input: &[RigBone]) -> R<Vec<RigBone>> {
    if input.is_empty() || input.len() > 4096 {
        return Err(invalid("Supply 1 to 4096 bones"));
    }
    let mut bones = input.to_vec();
    let mut names = HashMap::new();
    for (i, b) in bones.iter().enumerate() {
        checked_name(&b.name)?;
        if names.insert(b.name.clone(), i).is_some() {
            return Err(invalid(format!("Duplicate bone {}", b.name)));
        }
        if b.head
            .iter()
            .chain(&b.tail)
            .any(|x| !x.is_finite() || x.abs() > 1e8)
        {
            return Err(invalid("Invalid bone coordinates"));
        }
        if b.limits.is_some_and(|l| {
            l.iter().any(|[lo, hi]| {
                lo > hi || *lo < -std::f64::consts::PI || *hi > std::f64::consts::PI
            })
        }) {
            return Err(invalid("Use ordered rotation bounds in [-pi,pi]"));
        }
    }
    let mut controls = HashSet::new();
    for i in 0..bones.len() {
        let mut j = i;
        let mut depth = 1usize;
        while let Some(p) = &bones[j].parent {
            j = *names
                .get(p)
                .ok_or_else(|| invalid(format!("Unknown parent {p}")))?;
            depth += 1;
            if depth > bones.len() || depth > 512 {
                return Err(invalid("Parent cycle or hierarchy deeper than 512"));
            }
        }
        if bones[i].connected {
            let p = bones[i]
                .parent
                .as_ref()
                .ok_or_else(|| invalid("Connected bone requires parent"))?;
            bones[i].head = bones[names[p]].tail;
        }
        let b = &mut bones[i];
        if len(sub(b.tail, b.head)) < 1e-5 {
            return Err(invalid(format!("Zero-length bone {}", b.name)));
        }
        b.up = Some(roll_axis(b.head, b.tail, b.up)?);
        if let Some(n) = b.ik {
            let control = format!("IK_{}", b.name);
            checked_name(&control)?;
            if n == 0 || n > 255 || n as usize > depth || names.contains_key(&control) {
                return Err(invalid("Invalid IK chain length or duplicate IK target"));
            }
            let mut k = i;
            for index in 0..n {
                if !controls.insert(k) {
                    return Err(invalid("Overlapping IK chains"));
                }
                if index + 1 < n {
                    k = names[bones[k].parent.as_ref().unwrap()]
                }
            }
        }
    }
    Ok(bones)
}

fn edit<'py>(py: Python<'py>, arm: &Obj<'py>, f: impl FnOnce(Obj<'py>) -> R<()>) -> R<()> {
    let sel = select_only(py, std::slice::from_ref(arm))?;
    let r = (|| {
        mode_set(py, "EDIT")?;
        let result = arm.path("data.edit_bones").map_err(OpErr::from).and_then(f);
        mode_set(py, "OBJECT")?;
        result
    })();
    sel.restore();
    r
}
fn new_arm<'py>(py: Python<'py>, name: &str, src: Option<&Obj<'py>>) -> R<Obj<'py>> {
    checked_name(name)?;
    let b = bpy(py)?;
    let objects = b.path("data.objects")?;
    if !objects.call_method1("get", (name,))?.is_none() {
        return Err(invalid(format!(
            "{name} already exists. Reuse it or choose a new name."
        )));
    }
    let data = b.path("data.armatures")?.call_method1("new", (name,))?;
    let arm = objects.call_method1("new", (name, data))?;
    b.path("context.scene.collection.objects")?
        .call_method1("link", (&arm,))?;
    if let Some(src) = src {
        arm.setattr("matrix_world", src.g("matrix_world")?)?;
    }
    b.path("context.view_layer")?.call_method0("update")?;
    Ok(arm)
}
fn create(py: Python<'_>, a: &RigArgs) -> OpResult {
    let bones = plan(&a.bones)?;
    let arm = new_arm(py, &a.armature, None)?;
    edit(py, &arm, |eb| {
        for b in &bones {
            let e = eb.call_method1("new", (&b.name,))?;
            e.setattr("head", b.head)?;
            e.setattr("tail", b.tail)?;
            e.setattr("use_deform", b.deform)?;
            e.call_method1("align_roll", (b.up.unwrap(),))?;
            if b.ik.is_some() {
                let ctrl = eb.call_method1("new", (format!("IK_{}", b.name),))?;
                let mut end = b.tail;
                end[2] += len(sub(b.tail, b.head)) * 0.25;
                ctrl.setattr("head", b.tail)?;
                ctrl.setattr("tail", end)?;
                ctrl.setattr("use_deform", false)?;
            }
        }
        for b in &bones {
            if let Some(p) = &b.parent {
                let e = eb.get_item(&b.name)?;
                e.setattr("parent", eb.get_item(p)?)?;
                e.setattr("use_connect", b.connected)?;
            }
        }
        Ok(())
    })?;
    let pb = arm.path("pose.bones")?;
    let mut controls = vec![];
    for b in &bones {
        let pose = pb.get_item(&b.name)?;
        let constraints = pose.g("constraints")?;
        if let Some(limits) = b.limits {
            let c = constraints.call_method1("new", ("LIMIT_ROTATION",))?;
            c.setattr("owner_space", "LOCAL")?;
            for (axis, [lo, hi]) in ["x", "y", "z"].into_iter().zip(limits) {
                c.setattr(format!("use_limit_{axis}"), true)?;
                c.setattr(format!("min_{axis}"), lo)?;
                c.setattr(format!("max_{axis}"), hi)?;
                pose.setattr(format!("use_ik_limit_{axis}"), true)?;
                pose.setattr(format!("ik_min_{axis}"), lo)?;
                pose.setattr(format!("ik_max_{axis}"), hi)?;
            }
        }
        if let Some(n) = b.ik {
            let name = format!("IK_{}", b.name);
            let c = constraints.call_method1("new", ("IK",))?;
            c.setattr("name", "BMCP_IK")?;
            c.setattr("target", &arm)?;
            c.setattr("subtarget", &name)?;
            c.setattr("chain_count", n)?;
            c.setattr("use_stretch", false)?;
            controls.push(name);
        }
    }
    bpy(py)?
        .path("context.view_layer")?
        .call_method0("update")?;
    let actual = arm.path("data.bones")?;
    if actual.len()? != bones.len() + controls.len() {
        return Err(invalid("Bone count changed during creation"));
    }
    for b in &bones {
        let e = actual.get_item(&b.name)?;
        if e.opt("parent")?.map(|p| p.string("name")).transpose()? != b.parent
            || e.b("use_deform")? != b.deform
            || e.b("use_connect")? != b.connected
            || len(sub(rest_z(&e)?, b.up.unwrap())) > 1e-4
            || len(sub(e.g("tail_local")?.extract()?, b.tail)) > 1e-4
            || len(sub(e.g("head_local")?.extract()?, b.head)) > 1e-4
        {
            return Err(invalid(format!("Rest verification failed: {}", b.name)));
        }
    }
    Ok(reply(
        json!({"armature":arm.string("name")?,"bones":actual.len()?,"controls":controls,"verified":true}),
    ))
}

/// Bone.z_axis is parent-relative. Compare both sides in armature space.
fn rest_z(b: &Obj<'_>) -> R<V> {
    let z: [f64; 4] = b.path("matrix_local.col")?.get_item(2)?.extract()?;
    Ok([z[0], z[1], z[2]])
}
fn check(arm: &Obj<'_>, full: bool) -> OpResult {
    let coll = arm.path("data.bones")?;
    let bones = coll.each()?;
    let n = bones.len();
    if n == 0 {
        return Err(invalid("Empty armature"));
    }
    let heads = foreach_get_f32(&coll, "head_local", n * 3)?;
    let tails = foreach_get_f32(&coll, "tail_local", n * 3)?;
    let deform = foreach_get_bool(&coll, "use_deform", n)?;
    let vec_at = |v: &[f32], i: usize| -> V { std::array::from_fn(|j| f64::from(v[i * 3 + j])) };
    let names = bones
        .iter()
        .map(|b| b.string("name"))
        .collect::<PyResult<Vec<_>>>()?;
    let ix = names
        .iter()
        .enumerate()
        .map(|(i, k)| (k.as_str(), i))
        .collect::<HashMap<_, _>>();
    let mut roots = vec![];
    let mut meaningful = 0;
    let mut hierarchy_root = None;
    let mut zero = vec![];
    let mut unpaired = vec![];
    let mut roll = vec![];
    let mut positions = vec![];
    let mut constrained = vec![];
    let mut details = vec![];
    let pose = arm.path("pose.bones")?;
    for (i, b) in bones.iter().enumerate() {
        let name = &names[i];
        let h = vec_at(&heads, i);
        let t = vec_at(&tails, i);
        let parent = b.opt("parent")?;
        if parent.is_none() {
            roots.push(i);
            if deform[i] != 0 || b.g("children")?.len()? > 0 {
                hierarchy_root.get_or_insert(i);
                meaningful += 1
            }
        }
        if len(sub(h, t)) < 1e-5 {
            zero.push(name)
        }
        if let Some(other) = partner(name) {
            if let Some(&j) = ix.get(other.as_str()) {
                if name < &other {
                    let delta = sub(mirror(rest_z(b)?), rest_z(&bones[j])?);
                    if delta.iter().any(|d| d.abs() > 0.05) {
                        roll.push(name)
                    }
                    if len(sub(mirror(h), vec_at(&heads, j))) > 1e-4
                        || len(sub(mirror(t), vec_at(&tails, j))) > 1e-4
                    {
                        positions.push(name)
                    }
                }
            } else {
                unpaired.push(name)
            }
        }
        if deform[i] != 0 {
            for c in pose.get_item(name)?.g("constraints")?.each()? {
                if c.b("enabled")? {
                    constrained.push(name);
                    break;
                }
            }
        }
        if full {
            details.push(json!({"name":name,"head":h,"tail":t,"parent":parent.map(|p|p.string("name")).transpose()?,"deform":deform[i]!=0,"z":rest_z(b)?}));
        }
    }
    let count = deform.iter().filter(|v| **v != 0).count();
    let h = vec_at(&heads, hierarchy_root.unwrap_or(roots[0]));
    let m = matrix(arm)?;
    let world: V = std::array::from_fn(|i| m[i][3] + (0..3).map(|j| m[i][j] * h[j]).sum::<f64>());
    let scale: V = arm.g("scale")?.extract()?;
    let rotation: V = arm.g("rotation_euler")?.extract()?;
    let mut errors = vec![];
    let mut warnings = vec![];
    if scale.iter().any(|x| (x - 1.).abs() > 1e-4) || rotation.iter().any(|x| x.abs() > 1e-4) {
        errors.push("unapplied_transform")
    }
    if !zero.is_empty() {
        errors.push("short_bones")
    }
    if meaningful > 1 {
        warnings.push("multiple_roots")
    }
    if len(world) > 0.001 {
        warnings.push("root_offset")
    }
    if !unpaired.is_empty() {
        warnings.push("unpaired")
    }
    if !roll.is_empty() {
        warnings.push("mirror_roll")
    }
    if !positions.is_empty() {
        warnings.push("mirror_position")
    }
    if !constrained.is_empty() {
        warnings.push("bake_constraints")
    }
    if count > 300 {
        warnings.push("heavy")
    }
    let mut d = json!({"pass":errors.is_empty(),"bones":n,"deform_bones":count,"roots":roots.len(),"errors":errors,"warnings":warnings});
    if full {
        d["details"] = json!({"rest":details,"short":zero,"unpaired":unpaired,"roll":roll,"position":positions,"constrained":constrained})
    }
    Ok(Reply::text(d.to_string()))
}

// Preserve source rest matrices and deform ancestry, bypassing control bones.
fn game<'py>(py: Python<'py>, src: &Obj<'py>) -> OpResult {
    let name = format!("GAME_{}", src.string("name")?);
    let mut defs = vec![];
    let mut parents = HashMap::new();
    let mut map = HashMap::new();
    let mut used = HashSet::from(["root".to_string()]);
    for b in src.path("data.bones")?.each()? {
        let key = b.string("name")?;
        parents.insert(
            key.clone(),
            b.opt("parent")?.map(|p| p.string("name")).transpose()?,
        );
        if b.b("use_deform")? {
            let new = key.strip_prefix("DEF-").unwrap_or(&key).to_owned();
            checked_name(&new)?;
            if !used.insert(new.clone()) {
                return Err(invalid(format!("Duplicate export bone {new}")));
            }
            map.insert(key.clone(), new.clone());
            defs.push((key, new, b));
        }
    }
    if defs.is_empty() {
        return Err(invalid("No deform bones"));
    }
    let mut links = HashMap::new();
    for (key, new, _) in &defs {
        let mut parent = parents[key].as_ref();
        let mut resolved = "root".to_string();
        while let Some(p) = parent {
            let alt = p
                .strip_prefix("ORG-")
                .or_else(|| p.strip_prefix("MCH-"))
                .map(|s| format!("DEF-{s}"));
            if let Some(candidate) = map.get(p).or_else(|| alt.as_ref().and_then(|k| map.get(k)))
                && candidate != new
            {
                resolved = candidate.clone();
                break;
            }
            parent = parents[p].as_ref();
        }
        links.insert(new.clone(), resolved);
    }
    for k in links.keys() {
        let mut cur = k;
        for _ in 0..=links.len() {
            if cur == "root" {
                break;
            }
            cur = &links[cur];
            if cur == k {
                return Err(invalid("Control mapping would introduce a cycle"));
            }
        }
        if cur != "root" {
            return Err(invalid("Unresolved game hierarchy"));
        }
    }
    let arm = new_arm(py, &name, Some(src))?;
    edit(py, &arm, |eb| {
        let root = eb.call_method1("new", ("root",))?;
        root.setattr("head", [0., 0., 0.])?;
        root.setattr(
            "tail",
            [
                0.,
                0.1 * src.g("dimensions")?.extract::<V>()?[2].max(0.1),
                0.,
            ],
        )?;
        root.setattr("use_deform", false)?;
        for (_, new, b) in &defs {
            let e = eb.call_method1("new", (new,))?;
            e.setattr("head", b.g("head_local")?)?;
            e.setattr("tail", b.g("tail_local")?)?;
            e.setattr("matrix", b.g("matrix_local")?)?;
            e.setattr("use_deform", true)?;
        }
        for (new, p) in &links {
            eb.get_item(new)?.setattr("parent", eb.get_item(p)?)?;
        }
        Ok(())
    })?;
    let pb = arm.path("pose.bones")?;
    let copy = |dest: &str, source: &str| -> R<()> {
        let c = pb
            .get_item(dest)?
            .g("constraints")?
            .call_method1("new", ("COPY_TRANSFORMS",))?;
        c.setattr("target", src)?;
        c.setattr("subtarget", source)?;
        if c.string("subtarget")? != source
            || c.path("target.name")?.extract::<String>()? != src.string("name")?
        {
            return Err(invalid("Export constraint mismatch"));
        }
        Ok(())
    };
    copy(
        "root",
        if parents.contains_key("root") {
            "root"
        } else {
            ""
        },
    )?;
    let actual = arm.path("data.bones")?;
    if actual.len()? != defs.len() + 1 {
        return Err(invalid("Export bone count changed"));
    }
    for (key, new, source) in &defs {
        copy(new, key)?;
        let dest = actual.get_item(new)?;
        if !dest.b("use_deform")?
            || len(sub(rest_z(source)?, rest_z(&dest)?)) > 1e-4
            || ["head_local", "tail_local"]
                .into_iter()
                .map(|k| -> R<f64> { Ok(len(sub(source.g(k)?.extract()?, dest.g(k)?.extract()?))) })
                .collect::<R<Vec<_>>>()?
                .iter()
                .any(|d| *d > 1e-4)
        {
            return Err(invalid(format!("Export rest transform mismatch on {new}")));
        }
        if actual
            .get_item(new)?
            .path("parent.name")?
            .extract::<String>()?
            != links[new]
        {
            return Err(invalid("Export parenting mismatch"));
        }
    }
    Ok(reply(
        json!({"name":name,"bones":defs.len()+1,"bindings_changed":false,"verified_hierarchy":true}),
    ))
}
pub fn run(py: Python<'_>, a: &RigArgs) -> OpResult {
    use RigAction::*;
    checked_name(&a.armature)?;
    if bpy(py)?.g("context")?.string("mode")? != "OBJECT" {
        return Err(invalid("Rig operations require Object mode"));
    }
    if (a.action != Create && !a.bones.is_empty())
        || (a.influence.is_some() && a.action != Switch)
        || (a.bone.is_some() && !matches!(a.action, Switch | MirrorRoll))
        || (a.full && a.action != Check)
    {
        return Err(invalid("Unexpected field for rig action"));
    }
    if a.action == Create {
        return create(py, a);
    }
    let arm = lookup::object(py, &a.armature)?;
    if arm.string("type")? != "ARMATURE" {
        return Err(invalid("Expected an armature"));
    }
    match a.action {
        Check => check(&arm, a.full),
        GameSkeleton => game(py, &arm),
        Switch => {
            let tip = a
                .bone
                .as_deref()
                .ok_or_else(|| invalid("Supply chain tip bone"))?;
            let value = a
                .influence
                .filter(|x| (0.0..=1.0).contains(x))
                .ok_or_else(|| invalid("Use influence 0 to 1"))?;
            let c = arm
                .path("pose.bones")?
                .get_item(tip)?
                .g("constraints")?
                .call_method1("get", ("BMCP_IK",))?;
            if c.is_none()
                || c.string("type")? != "IK"
                || c.string("subtarget")? != format!("IK_{tip}")
            {
                return Err(invalid("Missing BMCP IK control"));
            }
            c.setattr("influence", value)?;
            if (c.f("influence")? - value).abs() > 1e-6 {
                return Err(invalid("IK influence not applied"));
            }
            Ok(reply(json!({"bone":tip,"influence":value})))
        }
        MirrorRoll => {
            let src = a
                .bone
                .as_deref()
                .ok_or_else(|| invalid("Supply source bone"))?;
            let dest = partner(src).ok_or_else(|| invalid("Expected a mirrored name"))?;
            if arm.g("data")?.i("users")? > 1 {
                return Err(invalid(
                    "Shared armature. Make single-user before changing rest roll.",
                ));
            }
            let bones = arm.path("data.bones")?;
            let from = bones.get_item(src)?;
            let to = bones.get_item(&dest)?;
            for key in ["head_local", "tail_local"] {
                if len(sub(mirror(from.g(key)?.extract()?), to.g(key)?.extract()?)) > 1e-4 {
                    return Err(invalid("Fix mirrored joint positions before roll"));
                }
            }
            let z = mirror(rest_z(&from)?);
            edit(py, &arm, |eb| {
                eb.get_item(&dest)?.call_method1("align_roll", (z,))?;
                Ok(())
            })?;
            if len(sub(rest_z(&arm.path("data.bones")?.get_item(&dest)?)?, z)) > 1e-4 {
                return Err(invalid("Mirror verification failed"));
            }
            Ok(reply(json!({"source":src,"changed":dest,"verified":true})))
        }
        Create => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bone(name: &str, parent: Option<&str>) -> RigBone {
        RigBone {
            name: name.into(),
            head: [0., 0., 0.],
            tail: [0., 0., 1.],
            parent: parent.map(str::to_owned),
            connected: false,
            deform: true,
            up: None,
            limits: None,
            ik: None,
        }
    }
    #[test]
    fn invalid_plans_fail_before_edit() {
        let a = bone("a", Some("b"));
        let b = bone("b", Some("a"));
        assert!(plan(&[a.clone(), b]).is_err());
        assert!(plan(&[a]).is_err());
        let mut x = bone("x", None);
        x.up = Some([0., 0., 2.]);
        assert!(plan(&[x]).is_err());
        let mut z = bone("z", None);
        z.ik = Some(2);
        assert!(plan(&[z]).is_err());
    }
    #[test]
    fn alignment_and_mirroring() {
        let mut child = bone("forearm.L", Some("upper.L"));
        child.tail = [1., 0.1, 1.];
        child.connected = true;
        let out = plan(&[child, bone("upper.L", None)]).ok().unwrap();
        assert_eq!(out[0].head, out[1].tail);
        assert!(dot(out[0].up.unwrap(), sub(out[0].head, out[0].tail)).abs() < 1e-10);
        assert_eq!(partner("forearm.L").as_deref(), Some("forearm.R"));
        assert_eq!(mirror(mirror(out[0].tail)), out[0].tail);
    }
}
