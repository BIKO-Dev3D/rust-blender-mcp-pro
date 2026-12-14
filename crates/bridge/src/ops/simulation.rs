//! Simulation setup and measured playback. Blender owns the physics solvers and point caches.
use super::{
    collision_advanced::snapshot,
    look::bounds,
    measure::{depsgraph, j3},
    mesh,
};
use crate::{
    ctx,
    error::{OpErr, OpResult, invalid},
    kwargs, lookup,
    px::{Obj, Px, bpy},
};
use bmcp_proto::{Reply, SimulationAction as A, SimulationArgs};
use pyo3::prelude::*;
use serde_json::json;
use std::collections::HashSet;
type R<T> = Result<T, OpErr>;

fn mass(volume: f64, units: f64, density: f64) -> R<f64> {
    let kg = volume * units.powi(3) * density;
    if !(0.001..=1_000_000.).contains(&kg) {
        return Err(invalid(
            "mass outside 0.001..1000000 kg; check scale, normals and density",
        ));
    }
    Ok(kg)
}
fn interval([l, h]: [i32; 2]) -> R<[i32; 2]> {
    if l < 1 || h > 1048574 || l >= h || h - l >= 1000 {
        return Err(invalid("use 2..1000 inclusive positive frames"));
    }
    Ok([l, h])
}
fn fabric(name: &str) -> R<(i32, f64, f64, f64, f64)> {
    Ok(match name {
        "cotton" => (5, 0.3, 15., 0.5, 5.),
        "silk" => (5, 0.15, 5., 0.05, 0.),
        "denim" => (12, 1., 40., 10., 25.),
        "rubber" => (7, 3., 15., 25., 25.),
        "leather" => (15, 0.4, 80., 150., 25.),
        _ => {
            return Err(invalid(
                "unknown fabric; cotton, silk, denim, rubber or leather",
            ));
        }
    })
}
fn rigid_add(py: Python<'_>, o: &Obj<'_>, kind: &str) -> R<()> {
    let api = bpy(py)?;
    let cm=api.g("context")?.kw("temp_override",&kwargs!(py,"object"=>o,"active_object"=>o,"selected_objects"=>vec![o],"selected_editable_objects"=>vec![o]))?;
    cm.call_method0("__enter__")?;
    let result = api
        .path("ops.rigidbody")?
        .kw("object_add", &kwargs!(py,"type"=>kind));
    cm.call_method1("__exit__", (py.None(), py.None(), py.None()))?;
    if !result?.contains("FINISHED")? {
        return Err(invalid("rigid body creation cancelled"));
    }
    Ok(())
}
fn simulate(py: Python<'_>, sc: &Obj<'_>, obs: &[Obj<'_>], bake: bool) -> OpResult {
    let mut cache = None;
    let rigid = !obs[0].g("rigid_body")?.is_none();
    for o in obs {
        let cloth = o
            .g("modifiers")?
            .each()?
            .into_iter()
            .filter(|m| m.string("type").is_ok_and(|s| s == "CLOTH"))
            .collect::<Vec<_>>();
        if rigid && !o.g("rigid_body")?.is_none() && cloth.is_empty() {
            cache = Some(sc.path("rigidbody_world.point_cache")?);
        } else if !rigid && obs.len() == 1 && cloth.len() == 1 && cloth[0].b("show_viewport")? {
            cache = Some(cloth[0].g("point_cache")?);
        } else {
            return Err(invalid(
                "select rigid bodies in one world or one visible cloth simulation",
            ));
        }
    }
    let cache = cache.ok_or_else(|| invalid("missing simulation cache"))?;
    let [lo, hi] = interval([cache.i("frame_start")? as i32, cache.i("frame_end")? as i32])?;
    let old = sc.i("frame_current")?;
    let frac = sc.f("frame_subframe")?;
    let result = (|| -> OpResult {
        sc.call_method1("frame_set", (lo,))?;
        if bake && !cache.b("is_baked")? {
            let api = bpy(py)?;
            let ops = api.path("ops.ptcache")?;
            let cm = api.g("context")?.kw(
                "temp_override",
                &kwargs!(py,"point_cache"=>&cache,"object"=>&obs[0],"active_object"=>&obs[0]),
            )?;
            cm.call_method0("__enter__")?;
            let res = ops.kw("bake", &kwargs!(py,"bake"=>true));
            cm.call_method1("__exit__", (py.None(), py.None(), py.None()))?;
            if !res?.contains("FINISHED")? || !cache.b("is_baked")? {
                return Err(invalid("Blender did not confirm the requested bake"));
            }
        }
        let mut first = vec![];
        let mut end = vec![];
        let mut min_z = f64::INFINITY;
        let mut max_step = 0f64;
        for f in lo..=hi {
            sc.call_method1("frame_set", (f,))?;
            for (i, o) in obs.iter().enumerate() {
                let b = bounds(py, std::slice::from_ref(o))?
                    .ok_or_else(|| invalid("missing evaluated bounds"))?;
                if !b.corners.iter().flatten().all(|v| v.is_finite()) {
                    return Err(invalid(format!("nonfinite simulation at frame {f}")));
                }
                let c = b.center();
                min_z = min_z.min(b.min[2]);
                if f == lo {
                    first.push(c);
                    end.push(c);
                }
                let d = (0..3)
                    .map(|k| (c[k] - end[i][k]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                max_step = max_step.max(d);
                end[i] = c;
            }
        }
        let mut motion = vec![];
        for (i, o) in obs.iter().enumerate() {
            motion
                .push(json!({"object":o.string("name")?,"start":j3(&first[i]),"end":j3(&end[i])}));
        }
        Ok(Reply::text(json!({"frames":[lo,hi],"baked":cache.b("is_baked")?,"min_bound_z":min_z,"max_center_step":max_step,"motion":motion}).to_string()))
    })();
    sc.call_method("frame_set", (old,), Some(&kwargs!(py,"subframe"=>frac)))?;
    result
}
pub fn run(py: Python<'_>, a: &SimulationArgs) -> OpResult {
    let _ctx = ctx::enter(py)?;
    let api = bpy(py)?;
    let sc = api.path("context.scene")?;
    let n = a.objects.len();
    if n == 0 || n + a.colliders.len() > 64 {
        return Err(invalid("name 1..64 meshes including colliders"));
    }
    let mut names = HashSet::new();
    let mut obs = vec![];
    for name in a.objects.iter().chain(&a.colliders) {
        if !names.insert(name) {
            return Err(invalid("roles must use distinct exact names"));
        }
        let o = lookup::object(py, name)?;
        if o.string("type")? != "MESH"
            || o.string("mode")? != "OBJECT"
            || api
                .path("context.view_layer.objects")?
                .call_method1("get", (name,))?
                .is_none()
        {
            return Err(invalid(format!(
                "{name}: expected mesh in active view layer and object mode"
            )));
        }
        obs.push(o);
    }
    let rbopts =
        a.density.is_some() || a.shape.is_some() || a.friction.is_some() || a.bounce.is_some();
    let clothopts = a.pin.is_some() || a.preset.is_some();
    if matches!(a.action, A::Preview | A::Bake) {
        if rbopts || clothopts || a.frames.is_some() || !a.colliders.is_empty() {
            return Err(invalid(
                "preview and bake accept only objects; use stored cache range",
            ));
        }
        return simulate(py, &sc, &obs, a.action == A::Bake);
    }
    let rigid = a.action == A::Rigid;
    if rigid && clothopts || !rigid && (rbopts || n != 1) {
        return Err(invalid(
            "use rigid options with rigid, or a single cloth mesh and cloth options",
        ));
    }
    let [l, h] = interval(
        a.frames
            .unwrap_or([sc.i("frame_start")? as i32, sc.i("frame_end")? as i32]),
    )?;
    let density = a.density.unwrap_or(500.);
    let friction = a.friction.unwrap_or(0.5);
    let bounce = a.bounce.unwrap_or(0.1);
    let shape = a
        .shape
        .as_deref()
        .unwrap_or("convex_hull")
        .to_ascii_uppercase();
    if !matches!(shape.as_str(), "CONVEX_HULL" | "BOX" | "SPHERE")
        || !(0.0..=1.).contains(&bounce)
        || !(0.0..=1.).contains(&friction)
        || density <= 0.
        || !density.is_finite()
    {
        return Err(invalid(
            "use positive density, box/sphere/convex_hull and friction/bounce in 0..1",
        ));
    }
    let preset = a.preset.as_deref().unwrap_or("cotton");
    let (quality, weight, stiff, bend, damp) = fabric(preset)?;
    if let Some(pin) = &a.pin
        && obs[0]
            .g("vertex_groups")?
            .call_method1("get", (pin,))?
            .is_none()
    {
        return Err(invalid("missing pin group"));
    }
    if rigid && !sc.g("rigidbody_world")?.is_none() {
        return Err(invalid(
            "existing rigid world protected; use a fresh scene for setup",
        ));
    }
    let dg = depsgraph(py)?;
    let units = sc.path("unit_settings")?.f("scale_length")?;
    let mut masses = vec![];
    let mut budget = 500_000;
    let mut shapes = vec![];
    for (i, o) in obs.iter().enumerate() {
        if let Some(rb) = o.opt("rigid_body")?
            && (rigid || i < n || rb.string("type")? != "PASSIVE")
        {
            return Err(invalid("existing rigid body protected"));
        }
        for md in o.g("modifiers")?.each()? {
            if md.string("type")? == "CLOTH" {
                return Err(invalid("existing cloth protected"));
            }
        }
        let scale: Vec<f64> = o.g("matrix_world")?.call_method0("to_scale")?.extract()?;
        if scale
            .iter()
            .any(|x| !x.is_finite() || (x - 1.).abs() > 1e-4)
        {
            return Err(invalid(format!(
                "apply scale on {} before setup",
                o.string("name")?
            )));
        }
        let shape_mesh = snapshot(o, &dg, &mut budget)?.body;
        if shape_mesh.skipped > 0 {
            return Err(invalid("remove degenerate triangles before setup"));
        }
        shapes.push(shape_mesh);
        if rigid && i < n {
            let ev = o.call_method1("evaluated_get", (&dg,))?;
            let analysis = bmcp_geom::analyze(&mesh::read(&ev.g("data")?, false)?);
            if !analysis.watertight() || analysis.shells != 1 || analysis.loose_verts != 0 {
                return Err(invalid(format!(
                    "{} needs one watertight solid",
                    o.string("name")?
                )));
            }
            masses.push(mass(analysis.volume, units, density)?);
        }
    }
    for i in 0..n {
        for j in i + 1..obs.len() {
            if shapes[i].contact(&shapes[j], false).intersects {
                return Err(invalid(format!(
                    "initial surface contact: {} and {}; separate before setup",
                    obs[i].string("name")?,
                    obs[j].string("name")?
                )));
            }
        }
    }
    let cache = if rigid {
        for (i, o) in obs.iter().enumerate() {
            let active = i < n;
            rigid_add(py, o, if active { "ACTIVE" } else { "PASSIVE" })?;
            let rb = o.g("rigid_body")?;
            rb.setattr(
                "collision_shape",
                if active { shape.as_str() } else { "MESH" },
            )?;
            rb.setattr("friction", friction)?;
            rb.setattr("restitution", bounce)?;
            rb.setattr("use_margin", true)?;
            rb.setattr("collision_margin", 0.001)?;
            if active {
                rb.setattr("mass", masses[i])?;
            }
        }
        let world = sc.g("rigidbody_world")?;
        world.setattr("substeps_per_frame", 10)?;
        world.setattr("solver_iterations", 12)?;
        world.g("point_cache")?
    } else {
        let md = obs[0]
            .g("modifiers")?
            .call_method1("new", ("Fabric dynamics", "CLOTH"))?;
        let s = md.g("settings")?;
        s.setattr("quality", quality)?;
        s.setattr("mass", weight)?;
        for field in [
            "tension_stiffness",
            "compression_stiffness",
            "shear_stiffness",
        ] {
            s.setattr(field, stiff)?;
        }
        s.setattr("bending_stiffness", bend)?;
        s.setattr("tension_damping", damp)?;
        s.setattr("air_damping", 1.)?;
        if let Some(pin) = &a.pin {
            s.setattr("vertex_group_mass", pin)?;
        }
        let c = md.g("collision_settings")?;
        c.setattr("use_collision", true)?;
        c.setattr("use_self_collision", true)?;
        c.setattr("distance_min", 0.005)?;
        c.setattr("self_distance_min", 0.005)?;
        for o in &obs[n..] {
            let mods = o.g("modifiers")?;
            if !mods
                .each()?
                .iter()
                .any(|m| m.string("type").is_ok_and(|t| t == "COLLISION"))
            {
                mods.call_method1("new", ("Fabric contact", "COLLISION"))?;
            }
        }
        md.g("point_cache")?
    };
    cache.setattr("frame_end", h)?;
    cache.setattr("frame_start", l)?;
    if cache.i("frame_start")? != l as i64 || cache.i("frame_end")? != h as i64 {
        return Err(invalid("cache interval was clamped by Blender"));
    }
    Ok(Reply::text(json!({"objects":a.objects,"colliders":a.colliders,"frames":[l,h],"masses_kg":masses,"preset":(!rigid).then_some(preset),"baked":false}).to_string()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaled_mass() {
        assert_eq!(mass(8., 0.5, 500.).ok(), Some(500.));
        assert!(mass(-1., 1., 500.).is_err());
        assert!(mass(f64::NAN, 1., 1.).is_err());
    }
    #[test]
    fn limits() {
        assert!(interval([1, 1000]).is_ok());
        assert!(interval([1, 1001]).is_err());
        assert!(interval([2, 1]).is_err());
        assert!(fabric("silk").is_ok());
        assert!(fabric("typo").is_err());
    }
}
