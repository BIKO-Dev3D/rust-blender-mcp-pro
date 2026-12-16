//! Read-only evaluated checks. Never keep Blender mesh handles between frames.
use super::{camera_qa, collision_advanced::snapshot, measure::depsgraph, util::matrix};
use crate::{
    error::{OpErr, OpResult, invalid},
    lookup,
    px::{Obj, Px, bpy},
};
use bmcp_proto::{CameraQaArgs, CheckKind::*, Reply, SceneCheck, ValidateSceneArgs};
use pyo3::{prelude::*, types::PyDict};
use serde_json::{Value, json};
use std::collections::HashMap;
type Point = [f64; 3];

fn validate(a: &ValidateSceneArgs) -> Result<(), OpErr> {
    if a.start < -1048574
        || a.end > 1048574
        || a.end < a.start
        || a.end - a.start >= 2000
        || !(1..=32).contains(&a.checks.len())
    {
        return Err(invalid("Use 1..2000 ascending frames and 1..32 checks"));
    }
    for (i, c) in a.checks.iter().enumerate() {
        let [s, e] = c.frames.unwrap_or([a.start, a.end]);
        let k = c.kind;
        let pair = matches!(k, Contact | Intersection | Timing);
        if c.object.trim().is_empty()
            || s < a.start
            || e > a.end
            || s > e
            || (k == Movement && (s == e || c.limit.is_none()))
            || pair != c.target.is_some()
            || c.target
                .as_ref()
                .is_some_and(|t| t.trim().is_empty() || t == &c.object)
            || (c.bone.is_some() && c.vertex.is_some())
            || (matches!(k, Visibility | Intersection) && (c.bone.is_some() || c.vertex.is_some()))
            || (k == Timing) != c.expected.is_some()
            || c.expected.is_some_and(|f| f < s || f > e)
            || (k != Timing && c.slack.is_some())
            || (k != Foot && c.ground_z.is_some())
            || (!matches!(k, Contact | Timing | Foot) && c.tolerance.is_some())
            || (!matches!(k, Movement | Foot) && c.limit.is_some())
            || (k != Visibility
                && (c.camera.is_some() || c.occluders.is_some() || c.margin.is_some()))
            || c.occluders.as_ref().is_some_and(|v| v.len() > 64)
            || c.margin.is_some_and(|m| !(0.0..0.5).contains(&m))
            || [c.limit, c.tolerance]
                .into_iter()
                .flatten()
                .any(|v| !v.is_finite() || v < 0.)
            || !matches!(
                c.severity.as_deref(),
                None | Some("low" | "medium" | "high" | "critical")
            )
        {
            return Err(invalid(format!(
                "Invalid range, target or options for check {i} ({k:?})"
            )));
        }
    }
    Ok(())
}

fn anchor(py: Python<'_>, dg: &Obj<'_>, c: &SceneCheck) -> Result<Point, OpErr> {
    let ev = lookup::object(py, &c.object)?.call_method1("evaluated_get", (dg,))?;
    let m = matrix(&ev)?;
    let p: Point = if let Some(n) = &c.bone {
        ev.path("pose.bones")?
            .get_item(n)
            .map_err(|_| invalid(format!("Unknown bone {n}")))?
            .g("head")?
            .extract()?
    } else if let Some(v) = c.vertex {
        ev.path("data.vertices")?
            .get_item(v)
            .map_err(|_| invalid(format!("Missing evaluated vertex {v}")))?
            .g("co")?
            .extract()?
    } else {
        [0.; 3]
    };
    let q = [0, 1, 2].map(|i| m[i][3] + m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2]);
    if !q.iter().all(|v| v.is_finite()) {
        return Err(invalid("Non-finite anchor"));
    }
    Ok(q)
}

pub fn run(py: Python<'_>, a: &ValidateSceneArgs) -> OpResult {
    validate(a)?;
    // camera_qa accepts globs. Here every rule refers to exactly one subject.
    for c in &a.checks {
        lookup::object(py, &c.object)?;
        for n in c
            .target
            .iter()
            .chain(c.camera.iter())
            .chain(c.occluders.iter().flatten())
        {
            lookup::object(py, n)?;
        }
    }
    let scene = bpy(py)?.path("context.scene")?;
    let original = scene.i("frame_current")?;
    let subframe = scene.f("frame_subframe")?;
    let camera = scene.g("camera")?;
    let result = super::contain_panics(|| {
        let mut previous: Vec<Option<Point>> = vec![None; a.checks.len()];
        let mut first = vec![None; a.checks.len()];
        let mut failures = Vec::new();
        let mut events = Vec::new();
        let mut bytes = 0;
        for f in a.start..=a.end {
            scene.call_method1("frame_set", (f,))?;
            let dg = depsgraph(py)?;
            let mut meshes = HashMap::new();
            let mut remaining = 1_000_000;
            for (i, c) in a.checks.iter().enumerate() {
                let [s, e] = c.frames.unwrap_or([a.start, a.end]);
                if f < s || f > e {
                    continue;
                }
                let point = c.vertex.is_some() || c.bone.is_some();
                let tol = c.tolerance.unwrap_or(0.005);
                let mut fail = |reason: &str, measurement: Value| {
                    let row = json!({"check":i,"frame":f,"object":c.object,"target":c.target,"bone":c.bone,"vertex":c.vertex,"severity":c.severity.as_deref().unwrap_or("high"),"reason":reason,"measurement":measurement});
                    bytes += row.to_string().len() + 1;
                    failures.push(row);
                };
                let whole = !point && matches!(c.kind, Foot | Contact | Intersection | Timing);
                for name in c.target.iter().chain(whole.then_some(&c.object)) {
                    if !meshes.contains_key(name) {
                        let mesh = snapshot(&lookup::object(py, name)?, &dg, &mut remaining)?;
                        meshes.insert(name, mesh.body);
                    }
                }
                match c.kind {
                    Movement | Foot => {
                        let p = anchor(py, &dg, c)?;
                        if c.kind == Foot {
                            let z = if point {
                                p[2]
                            } else {
                                meshes[&c.object].min_z()
                            };
                            let gap = z - c.ground_z.unwrap_or(0.);
                            if gap.abs() > tol {
                                fail(
                                    if gap > 0. { "floating" } else { "below_ground" },
                                    json!({"gap":gap,"tolerance":tol}),
                                )
                            }
                        }
                        if let Some(q) = previous[i] {
                            let sliding = c.kind == Foot;
                            let dist = (p[0] - q[0]).hypot(p[1] - q[1]).hypot(if sliding {
                                0.
                            } else {
                                p[2] - q[2]
                            });
                            let limit = c.limit.unwrap_or(0.01);
                            if dist > limit {
                                fail(
                                    if sliding { "sliding" } else { "movement" },
                                    json!({"distance":dist,"limit":limit,"from":if sliding{s}else{f-1}}),
                                )
                            }
                        }
                        if previous[i].is_none() || c.kind == Movement {
                            previous[i] = Some(p)
                        }
                    }
                    Intersection => {
                        let b = &meshes[c.target.as_ref().unwrap()];
                        let hit = meshes[&c.object].contact(b, true);
                        if hit.intersects || hit.depth.is_some_and(|d| d > 0.) {
                            fail(
                                "intersection",
                                json!({"depth":hit.depth,"surface_hit":hit.intersects,"method":hit.method,"relation":hit.relation}),
                            )
                        }
                    }
                    Contact | Timing => {
                        let b = &meshes[c.target.as_ref().unwrap()];
                        let gap = if point {
                            b.point_gap(anchor(py, &dg, c)?)
                        } else {
                            meshes[&c.object].surface_gap(b)
                        };
                        if !gap.is_finite() {
                            return Err(invalid("No valid contact surface"));
                        }
                        if c.kind == Contact {
                            if gap > tol {
                                fail("no_contact", json!({"gap":gap,"tolerance":tol}))
                            }
                        } else {
                            let expected = c.expected.unwrap();
                            let slack = c.slack.unwrap_or(0);
                            if gap <= tol && first[i].is_none() {
                                first[i] = Some(f);
                                events.push(json!({"check":i,"first_contact":f}));
                                if f.abs_diff(expected) > slack {
                                    fail(
                                        "timing",
                                        json!({"expected":expected,"delta_frames":f-expected,"slack":slack,"gap":gap}),
                                    )
                                }
                            }
                            if f == e && first[i].is_none() {
                                fail(
                                    "missing_event",
                                    json!({"expected":expected,"searched":[s,e],"last_gap":gap}),
                                )
                            }
                        }
                    }
                    Visibility => {
                        let args = CameraQaArgs {
                            objects: vec![c.object.clone()],
                            camera: c.camera.clone(),
                            start: None,
                            end: None,
                            step: None,
                            margin: c.margin,
                            occluders: c.occluders.clone().unwrap_or_default(),
                        };
                        let sample =
                            camera_qa::sample(py, &scene, &args, f.into(), c.margin.unwrap_or(0.))?;
                        let mut row = sample["objects"][0].clone();
                        if row["issues"].as_array().is_some_and(|v| !v.is_empty()) {
                            row["camera"] = sample["camera"].clone();
                            row["occluders"] = json!(args.occluders);
                            fail("visibility", row)
                        }
                    }
                }
                // Leave headroom under the Pro server's 8 MiB report cache.
                if bytes > 6 * 1024 * 1024 {
                    return Err(invalid(format!(
                        "Report exceeds budget at frame {f}. Split range or rules; no partial pass."
                    )));
                }
            }
        }
        let count = failures.len();
        Ok(Reply {
            text: format!("{count} failures across {} frames", a.end - a.start + 1),
            data: Some(
                json!({"pass":count==0,"frames":[a.start,a.end],"units":"BU","events":events,"failures":failures}),
            ),
            ..Default::default()
        })
    });
    let kw = PyDict::new(py);
    kw.set_item("subframe", subframe)?;
    let restore = scene.call_method("frame_set", (original,), Some(&kw));
    if !scene.g("camera")?.eq(&camera)? {
        scene.setattr("camera", camera)?
    }
    restore?;
    result
}
