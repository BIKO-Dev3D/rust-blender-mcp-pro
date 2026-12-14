//! Fitted shells from rest topology. No spatial weight search or Python solver.
use super::{
    collision_advanced::snapshot,
    measure::depsgraph,
    mesh,
    util::{matrix, set_parent},
};
use crate::{
    error::{OpErr, OpResult, invalid},
    kwargs, lookup,
    px::{Obj, Px, bpy, foreach_get_f32, foreach_set_bool, foreach_set_f32},
};
use bmcp_proto::{GarmentAction as A, GarmentArgs, Reply};
use pyo3::prelude::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
type R<T> = Result<T, OpErr>;
fn normalized(mut w: Vec<(usize, f64)>, limit: usize) -> Vec<(usize, f64)> {
    w.retain(|p| p.1.is_finite() && p.1 > 0.);
    w.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    w.truncate(limit);
    let total = w.iter().map(|p| p.1).sum::<f64>();
    for p in &mut w {
        p.1 /= total;
    }
    w
}
fn audit(py: Python<'_>, body: &Obj<'_>, cloth: &Obj<'_>, frames: Option<[i32; 2]>) -> R<Value> {
    let sc = bpy(py)?.path("context.scene")?;
    let old = sc.i("frame_current")? as i32;
    let sub = sc.f("frame_subframe")?;
    let [lo, hi] = frames.unwrap_or([old, old]);
    let result = (|| -> R<Value> {
        let mut hits = vec![];
        let mut worst = 0.;
        let mut at = lo;
        let mut closed = true;
        let mut gaps = 0f64;
        for f in lo..=hi {
            if frames.is_some() {
                sc.call_method1("frame_set", (f,))?;
            }
            let dg = depsgraph(py)?;
            let mut budget = 1_000_000;
            let b = snapshot(body, &dg, &mut budget)?.body;
            let g = snapshot(cloth, &dg, &mut budget)?.body;
            let (inner, outer, solid) = b.garment_clearance(&g);
            closed &= solid;
            if b.contact(&g, false).intersects || inner < 0. {
                hits.push(f);
            }
            if f == lo || inner < worst {
                worst = inner;
                at = f;
            }
            gaps = gaps.max(outer);
        }
        Ok(
            json!({"samples":hi-lo+1,"contact_frames":hits.len(),"first_contacts":&hits[..hits.len().min(12)],"min_vertex_gap":worst,"worst_frame":at,"max_vertex_gap":gaps,"signed":closed}),
        )
    })();
    if frames.is_some() {
        sc.call_method("frame_set", (old,), Some(&kwargs!(py,"subframe"=>sub)))?;
    }
    result
}
pub fn run(py: Python<'_>, a: &GarmentArgs) -> OpResult {
    if let Some([l, h]) = a.frames
        && (l > h || l < -1048574 || h > 1048574 || h - l >= 300)
    {
        return Err(invalid("frames require 1..300 inclusive Blender frames"));
    }
    let body = lookup::object(py, &a.body)?;
    if body.string("type")? != "MESH"
        || body.string("mode")? != "OBJECT"
        || a.name.trim().is_empty()
        || a.name.len() > 63
        || a.name == a.body
    {
        return Err(invalid(
            "use a mesh in object mode and distinct garment name up to 63 bytes",
        ));
    }
    if a.action == A::Check {
        if a.band.is_some()
            || a.group.is_some()
            || a.half_width.is_some()
            || a.offset.is_some()
            || a.thickness.is_some()
            || a.limit.is_some()
        {
            return Err(invalid("check accepts only body, name and frames"));
        }
        return Ok(Reply::text(
            audit(py, &body, &lookup::object(py, &a.name)?, a.frames)?.to_string(),
        ));
    }
    let bpy = bpy(py)?;
    let objects = bpy.path("data.objects")?;
    if !objects.call_method1("get", (&a.name,))?.is_none() {
        return Err(invalid("garment name already exists"));
    }
    let gap = a.offset.unwrap_or(0.008);
    let thick = a.thickness.unwrap_or(0.003);
    let cap = a.limit.unwrap_or(4);
    if a.band.is_some() == a.group.is_some()
        || a.band
            .is_some_and(|[l, h]| !l.is_finite() || !h.is_finite() || l >= h)
        || a.half_width.is_some_and(|x| !x.is_finite() || x <= 0.)
        || !(1..=32).contains(&cap)
        || !gap.is_finite()
        || gap <= 0.
        || !thick.is_finite()
        || thick < 0.
    {
        return Err(invalid(
            "choose group or ascending band, positive offset/half_width, thickness >=0, limit 1..32",
        ));
    }
    depsgraph(py)?;
    let data = body.g("data")?;
    let verts = data.g("vertices")?;
    if verts.len()? > 500000 || data.g("loops")?.len()? > 1500000 {
        return Err(invalid("body exceeds garment mesh budget"));
    }
    let mut src = mesh::read(&data, true)?;
    let normals = foreach_get_f32(&verts, "normal", src.co.len())?;
    let m = matrix(&body)?;
    let inverse: Vec<Vec<f64>> = body
        .g("matrix_world")?
        .call_method0("inverted")?
        .extract()?;
    let groups = body
        .g("vertex_groups")?
        .each()?
        .into_iter()
        .map(|g| g.string("name"))
        .collect::<PyResult<Vec<_>>>()?;
    let region = a
        .group
        .as_ref()
        .map(|g| {
            groups
                .iter()
                .position(|s| s == g)
                .ok_or_else(|| invalid("missing body group"))
        })
        .transpose()?;
    let mut arm = None;
    let mut preserve = false;
    let mut bones = HashSet::new();
    for md in body.g("modifiers")?.each()? {
        if md.string("type")? != "ARMATURE" || !md.b("show_viewport")? {
            continue;
        }
        if arm.is_some()
            || !md.b("use_vertex_groups")?
            || md.b("use_bone_envelopes")?
            || !md.string("vertex_group")?.is_empty()
        {
            return Err(invalid("requires one unmasked vertex group armature"));
        }
        let rig = md.g("object")?;
        if rig.is_none() {
            return Err(invalid("armature target missing"));
        }
        for bone in rig.path("data.bones")?.each()? {
            if bone.b("use_deform")? {
                bones.insert(bone.string("name")?);
            }
        }
        preserve = md.b("use_deform_preserve_volume")?;
        arm = Some(rig);
    }
    let mut pos = Vec::new();
    let mut selected = vec![];
    for (i, p) in src.co.chunks_exact(3).enumerate() {
        let v = [0, 1, 2].map(|r| m[r][3] + (0..3).map(|k| m[r][k] * p[k] as f64).sum::<f64>());
        let mut yes = a.band.is_none_or(|[l, h]| v[2] >= l && v[2] <= h)
            && a.half_width.is_none_or(|x| (v[0] - m[0][3]).abs() <= x);
        if yes && let Some(id) = region {
            yes = false;
            for w in verts.get_item(i)?.g("groups")?.each()? {
                if w.i("group")? as usize == id && w.f("weight")? > 0.5 {
                    yes = true;
                    break;
                }
            }
        }
        selected.push(yes);
        pos.push(v);
    }
    let mut ids = vec![usize::MAX; pos.len()];
    let mut points = vec![];
    let mut faces = vec![];
    let mut uv = vec![];
    let mut weights = BTreeMap::<(usize, u32), Vec<usize>>::new();
    src.loop_start.push(src.loop_verts.len() as i32);
    for pair in src.loop_start.windows(2) {
        let (l, h) = (pair[0] as usize, pair[1] as usize);
        let face = &src.loop_verts[l..h];
        if face.iter().any(|&i| !selected[i as usize]) {
            continue;
        }
        let mut out = vec![];
        for &j in face {
            let i = j as usize;
            if ids[i] == usize::MAX {
                let n = [0, 1, 2].map(|r| {
                    (0..3)
                        .map(|k| inverse[k][r] * normals[3 * i + k] as f64)
                        .sum::<f64>()
                });
                let len = n.iter().map(|x| x * x).sum::<f64>().sqrt();
                if len <= 1e-14 || !len.is_finite() {
                    return Err(invalid("invalid source normal"));
                }
                ids[i] = points.len();
                let point = [0, 1, 2].map(|r| pos[i][r] + gap * n[r] / len);
                if point.iter().any(|x| !(*x as f32).is_finite()) {
                    return Err(invalid("invalid garment position"));
                }
                points.push(point);
                if arm.is_some() {
                    let mut raw = vec![];
                    for w in verts.get_item(i)?.g("groups")?.each()? {
                        let id = w.i("group")? as usize;
                        if groups.get(id).is_some_and(|g| bones.contains(g)) {
                            raw.push((id, w.f("weight")?));
                        }
                    }
                    let row = normalized(raw, cap);
                    if row.is_empty() {
                        return Err(invalid(format!("source vertex {i} has no deform weights")));
                    }
                    for (g, w) in row {
                        weights
                            .entry((g, (w as f32).to_bits()))
                            .or_default()
                            .push(ids[i]);
                    }
                }
            }
            out.push(ids[i]);
        }
        faces.push(out);
        if let Some(u) = &src.uv {
            uv.extend_from_slice(&u[2 * l..2 * h]);
        }
    }
    if faces.is_empty() {
        return Err(invalid("selection contains no complete faces"));
    }
    let mut sets: Vec<usize> = (0..points.len()).collect();
    fn root(s: &mut [usize], mut i: usize) -> usize {
        while s[i] != i {
            s[i] = s[s[i]];
            i = s[i];
        }
        i
    }
    for f in &faces {
        for &j in &f[1..] {
            let r = root(&mut sets, j);
            sets[r] = root(&mut sets, f[0]);
        }
    }
    let pieces = sets.iter().enumerate().filter(|(i, j)| *i == **j).count();
    let meshes = bpy.path("data.meshes")?;
    let me = meshes.call_method1("new", (&a.name,))?;
    let mut created = None;
    let result = (|| -> OpResult {
        me.call_method1("from_pydata", (&points, Vec::<[usize; 2]>::new(), &faces))?;
        foreach_set_bool(&me.g("polygons")?, "use_smooth", &vec![1; faces.len()])?;
        if !uv.is_empty() {
            let layer = me.g("uv_layers")?.kw("new", &kwargs!(py,"name"=>"UVMap"))?;
            foreach_set_f32(&layer.g("uv")?, "vector", &uv)?;
        }
        if body
            .g("matrix_world")?
            .call_method0("determinant")?
            .extract::<f64>()?
            < 0.
        {
            me.call_method0("flip_normals")?;
        }
        me.call_method0("update")?;
        let ob = objects.call_method1("new", (&a.name, &me))?;
        created = Some(ob.clone());
        bpy.path("context.scene.collection.objects")?
            .call_method1("link", (&ob,))?;
        set_parent(&ob, Some(&body))?;
        let vg = ob.g("vertex_groups")?;
        let mut last = None;
        for ((id, bits), v) in weights {
            if last != Some(id) {
                vg.kw("new", &kwargs!(py,"name"=>groups[id].as_str()))?;
                last = Some(id);
            }
            vg.get_item(groups[id].as_str())?
                .call_method1("add", (v, f32::from_bits(bits), "REPLACE"))?;
        }
        let mods = ob.g("modifiers")?;
        if let Some(rig) = &arm {
            let md = mods.call_method1("new", ("Bind", "ARMATURE"))?;
            md.setattr("object", rig)?;
            md.setattr("use_deform_preserve_volume", preserve)?;
        }
        if thick > 0. {
            let md = mods.call_method1("new", ("Fabric", "SOLIDIFY"))?;
            md.setattr("thickness", thick)?;
            md.setattr("offset", 1.)?;
            // Angle compensation becomes unbounded on folded shoulder triangles.
            md.setattr("use_even_offset", false)?;
            md.setattr("use_quality_normals", true)?;
        }
        let qa = audit(py, &body, &ob, a.frames)?;
        Ok(Reply::text(json!({"name":ob.string("name")?,"vertices":points.len(),"faces":faces.len(),"pieces":pieces,"bone_groups":vg.len()?,"uv":!uv.is_empty(),"qa":qa}).to_string()))
    })();
    if result.is_err() {
        if let Some(ob) = created {
            objects.call_method("remove", (ob,), Some(&kwargs!(py,"do_unlink"=>true)))?;
        }
        meshes.call_method1("remove", (me,))?;
    }
    result
}
#[test]
fn weight_filter_and_cap() {
    assert_eq!(
        normalized(vec![(2, 0.2), (1, 0.2), (5, 0.6), (6, f64::NAN)], 2)
            .iter()
            .map(|e| e.0)
            .collect::<Vec<_>>(),
        [5, 1]
    );
    assert_eq!(normalized(vec![(3, 0.), (1, 0.4)], 4), [(1, 1.)]);
    assert!(normalized(vec![(0, -1.)], 1).is_empty());
}
