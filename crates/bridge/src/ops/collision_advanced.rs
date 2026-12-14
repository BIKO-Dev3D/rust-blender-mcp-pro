//! Read evaluated buffers once, then run all spatial queries outside Blender.
use super::{budget::REPLY_BYTES, measure::depsgraph, util::matrix};
use crate::error::{OpErr, OpResult, invalid};
use crate::lookup;
use crate::px::{Obj, Px, foreach_get_f32, foreach_get_i32};
use bmcp_geom::collision::Body;
use bmcp_proto::{CollisionAction, CollisionAdvancedArgs, Reply};
use pyo3::prelude::*;
use serde_json::json;

pub(super) struct Named {
    name: String,
    pub(super) body: Body,
}

pub(super) fn snapshot(o: &Obj<'_>, dg: &Obj<'_>, remaining: &mut usize) -> Result<Named, OpErr> {
    let name = o.string("name")?;
    if o.string("type")? != "MESH" {
        return Err(invalid(format!("{name} is not a mesh")));
    }
    let ev = o.call_method1("evaluated_get", (dg,))?;
    let data = ev.g("data")?;
    let verts = data.g("vertices")?;
    if verts.len()? > 2_000_000 || data.g("loops")?.len()? > 3_000_000 {
        return Err(invalid("mesh exceeds vertex or loop budget"));
    }
    let triangles = data.g("loop_triangles")?;
    let count = triangles.len()?;
    if count > *remaining {
        return Err(invalid("limit the selection to one million triangles"));
    }
    *remaining -= count;
    let m = matrix(&ev)?;
    let co = foreach_get_f32(&verts, "co", 3 * verts.len()?)?;
    let ids = foreach_get_i32(&triangles, "vertices", 3 * count)?;
    let points: Vec<_> = co
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            [0, 1, 2].map(|i| {
                m[i][0] * p[0] as f64 + m[i][1] * p[1] as f64 + m[i][2] * p[2] as f64 + m[i][3]
            })
        })
        .collect();
    let body = Body::new(&points, &ids).map_err(|why| invalid(format!("{name}: {why}")))?;
    Ok(Named { name, body })
}

pub fn run(py: Python<'_>, a: &CollisionAdvancedArgs) -> OpResult {
    let tolerance = a.tolerance.unwrap_or(0.001);
    let ground = a.ground_z.unwrap_or(0.);
    if !tolerance.is_finite() || tolerance < 0. || !ground.is_finite() {
        return Err(invalid(
            "use a finite ground_z and finite nonnegative tolerance",
        ));
    }
    if !a.supports.is_empty() && a.ground_z.is_some() {
        return Err(invalid("use supports or ground_z, not both"));
    }
    let check_pairs = a.action != CollisionAction::Floating;
    let check_support = matches!(a.action, CollisionAction::Floating | CollisionAction::All);

    let subjects = lookup::objects(py, &a.objects)?;
    let supports = if a.supports.is_empty() {
        vec![]
    } else {
        lookup::objects(py, &a.supports)?
    };
    let n = subjects.len();
    if n + supports.len() > 120 {
        return Err(invalid("select at most 120 meshes"));
    }
    let count = if supports.is_empty() {
        n * (n - 1) / 2
    } else {
        n * supports.len()
    };
    if check_pairs && count > 400 {
        return Err(invalid(
            "split the selection into at most 400 pairs per call",
        ));
    }
    if !check_support && count == 0 {
        return Err(invalid("select at least two meshes for pair checks"));
    }
    let dg = depsgraph(py)?;
    let mut remaining = 1_000_000;
    let mut meshes = Vec::new();
    for obj in subjects.iter().chain(&supports) {
        let mesh = snapshot(obj, &dg, &mut remaining)?;
        if meshes.iter().any(|m: &Named| m.name == mesh.name) {
            return Err(invalid("objects and supports must be disjoint"));
        }
        meshes.push(mesh);
    }
    let action = a.action;
    let result = py.detach(move || analyze(meshes, n, action, ground, tolerance));
    if result.1.to_string().len() > REPLY_BYTES {
        return Err(invalid("report too large, select fewer meshes"));
    }
    Ok(Reply {
        text: result.0,
        data: Some(result.1),
        ..Default::default()
    })
}

fn analyze(
    meshes: Vec<Named>,
    n: usize,
    action: CollisionAction,
    ground: f64,
    tolerance: f64,
) -> (String, serde_json::Value) {
    let check_pairs = action != CollisionAction::Floating;
    let check_support = matches!(action, CollisionAction::Floating | CollisionAction::All);
    let depth = action != CollisionAction::Intersections;
    let mut pairs = Vec::new();
    let mut objects = Vec::new();
    let mut hits = 0;
    let mut floats = 0;
    let mut penetrations = 0;
    let mut unknown = 0;
    for (i, subject) in meshes[..n].iter().enumerate() {
        let mut gap = None;
        let mut support = None;
        if check_support && n == meshes.len() {
            gap = Some(subject.body.min_z() - ground)
        }
        let targets = if n != meshes.len() {
            &meshes[n..]
        } else if check_pairs {
            &meshes[i + 1..]
        } else {
            &[]
        };
        for other in targets {
            let mut hit = None;
            if check_pairs {
                let c = subject.body.contact(&other.body, depth);
                hit = Some(c.intersects);
                hits += usize::from(c.intersects);
                penetrations += usize::from(c.depth.is_some_and(|d| d > tolerance));
                unknown += usize::from(depth && c.depth.is_none());
                pairs.push(
                    json!({"a":subject.name,"b":other.name,"intersects":c.intersects,
                        "relation":c.relation,"depth":c.depth,"method":c.method}),
                );
            }
            if check_support
                && n != meshes.len()
                && let Some(d) = subject.body.gap(&other.body, hit)
                && gap.is_none_or(|old| d < old)
            {
                gap = Some(d);
                support = Some(&other.name);
            }
        }
        if check_support {
            let floating = gap.is_none_or(|d| d > tolerance);
            floats += usize::from(floating);
            objects.push(
                json!({"name":subject.name,"floating":floating,"gap":gap,"support":support,
                    "below_ground":gap.is_some_and(|d|d < -tolerance)}),
            );
        }
    }
    let skipped: usize = meshes.iter().map(|m| m.body.skipped).sum();
    let triangles: usize = meshes.iter().map(|m| m.body.triangles()).sum();
    let data = json!({"pairs":pairs,"objects":objects,"tolerance":tolerance,"triangles":triangles,
            "degenerate_skipped":skipped,"surface_pairs":hits,"floating_count":floats,
            "over_tolerance":penetrations,"depth_unavailable":unknown});
    let text = format!(
        "{triangles} triangles. {} pairs checked, {hits} surface contacts. \
             {} placement checks, {floats} floating. {penetrations} depths above tolerance, \
             {unknown} unavailable. See method for sampled estimates.",
        pairs.len(),
        objects.len()
    );
    (text, data)
}
