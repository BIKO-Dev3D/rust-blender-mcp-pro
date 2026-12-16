//! Sample evaluated bounds without retaining evaluated objects across frame changes.
use super::{budget::REPLY_BYTES, measure::depsgraph, scatter::world_triangles, util::matrix};
use crate::error::{OpErr, OpResult, invalid};
use crate::lookup;
use crate::px::{Obj, Px, bpy};
use bmcp_geom::{camera_qa::project, occlusion::Occluders};
use bmcp_proto::{CameraQaArgs, Reply};
use pyo3::{prelude::*, types::PyDict};
use serde_json::{Value, json};

type Point = [f64; 3];
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

// Invert the column-normalized camera transform, including parent shear.
struct View {
    origin: Point,
    inverse: [Point; 3],
}
impl View {
    fn new(m: Vec<Vec<f64>>) -> Result<Self, OpErr> {
        let axes = [0, 1, 2].map(|i| {
            let a = [m[0][i], m[1][i], m[2][i]];
            let len = dot(a, a).sqrt();
            a.map(|v| v / len)
        });
        let rows = [0, 1, 2].map(|i| cross(axes[(i + 1) % 3], axes[(i + 2) % 3]));
        let det = dot(rows[0], axes[0]);
        if !det.is_finite() || det.abs() < 1e-12 {
            return Err(invalid("singular camera transform"));
        }
        Ok(Self {
            origin: [0, 1, 2].map(|i| m[i][3]),
            inverse: rows.map(|r| r.map(|v| v / det)),
        })
    }
    fn local(&self, p: Point) -> Point {
        let d = [0, 1, 2].map(|i| p[i] - self.origin[i]);
        self.inverse.map(|row| dot(row, d))
    }
}

pub(super) fn sample(
    py: Python<'_>,
    scene: &Obj<'_>,
    a: &CameraQaArgs,
    frame: i64,
    margin: f64,
) -> Result<Value, OpErr> {
    let dg = depsgraph(py)?;
    let camera = match &a.camera {
        Some(name) => lookup::object(py, name)?,
        None => scene.g("camera")?,
    };
    if camera.is_none() || camera.string("type")? != "CAMERA" {
        return Err(invalid("a camera object is required"));
    }
    let cam = camera.call_method1("evaluated_get", (&dg,))?;
    let view = View::new(matrix(&cam)?)?;
    let data = cam.g("data")?;
    let perspective = match data.string("type")?.as_str() {
        "PERSP" => true,
        "ORTHO" => false,
        _ => return Err(invalid("only PERSP and ORTHO cameras are supported")),
    };
    let kw = PyDict::new(py);
    kw.set_item("scene", scene)?;
    let window: [[f64; 3]; 4] = data.kw("view_frame", &kw)?.extract()?;
    let (near, far) = (data.f("clip_start")?, data.f("clip_end")?);
    let subjects = lookup::objects(py, &a.objects)?;
    let mut triangles = Vec::new();
    if !a.occluders.is_empty() {
        for obj in lookup::objects(py, &a.occluders)? {
            let name = obj.string("name")?;
            for subject in &subjects {
                if subject.string("name")? == name {
                    return Err(invalid("subjects and occluders must be disjoint"));
                }
            }
            if obj.string("type")? != "MESH" {
                return Err(invalid("occluders must be meshes"));
            }
            if obj.b("hide_render")? {
                continue;
            }
            let ev = obj.call_method1("evaluated_get", (&dg,))?;
            let mesh = ev.g("data")?;
            if mesh.g("polygons")?.len()? > 1_000_000 || mesh.g("loops")?.len()? > 3_000_000 {
                return Err(invalid("occluder mesh exceeds geometry budget"));
            }
            triangles.extend(
                world_triangles(py, &obj)?
                    .into_iter()
                    .map(|t| t.map(|p| view.local(p))),
            );
            if triangles.len() > 1_000_000 {
                return Err(invalid("limit occluders to one million triangles"));
            }
        }
    }
    let tree = Occluders::new(triangles);
    let mut objects = Vec::new();
    for obj in subjects {
        let name = obj.string("name")?;
        let ev = obj.call_method1("evaluated_get", (&dg,))?;
        let bbox: [Point; 8] = ev.g("bound_box")?.extract()?;
        if bbox == [[-1.; 3]; 8] {
            return Err(invalid(format!("{name} has no evaluated bounds")));
        }
        let m = matrix(&ev)?;
        let points = bbox.map(|p| {
            view.local(
                [0, 1, 2].map(|i| m[i][3] + m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2]),
            )
        });
        let mut result =
            project(window, perspective, near, far, points, margin).map_err(invalid)?;
        if ev.b("hide_render")? {
            result.issues.push("hide_render")
        }
        let mut tested = 0;
        let mut blocked = 0;
        if !a.occluders.is_empty() {
            let center = [0, 1, 2].map(|i| points.iter().map(|p| p[i]).sum::<f64>() / 8.);
            for p in points.into_iter().chain([center]) {
                if -p[2] <= near || -p[2] > far {
                    continue;
                }
                let scale = if perspective { near / -p[2] } else { 1. };
                let origin = [p[0] * scale, p[1] * scale, -near];
                tested += 1;
                if tree.blocked(origin, p) {
                    blocked += 1
                }
            }
            if blocked > 0 {
                result.issues.push(if blocked == tested {
                    "all_samples_blocked"
                } else {
                    "some_samples_blocked"
                })
            }
        }
        objects.push(
            json!({"name":name,"bounds":result.bounds,"depth":result.depth,"issues":result.issues,
            "samples":tested,"blocked":blocked}),
        );
    }
    Ok(json!({"camera":camera.string("name")?,"frame":frame,"objects":objects}))
}

pub fn run(py: Python<'_>, a: &CameraQaArgs) -> OpResult {
    let scene = bpy(py)?.path("context.scene")?;
    let original = scene.i("frame_current")?;
    let subframe = scene.f("frame_subframe")?;
    let camera = scene.g("camera")?;
    let start = a.start.map(i64::from).unwrap_or(original);
    let end = a.end.map(i64::from).unwrap_or(start);
    let step = i64::from(a.step.unwrap_or(1));
    let margin = a.margin.unwrap_or(0.05);
    if step == 0
        || end < start
        || start < -1048574
        || end > 1048574
        || (end - start) / step >= 300
        || !(0.0..0.5).contains(&margin)
    {
        return Err(invalid(
            "use an ascending range of up to 300 samples, positive step and 0 <= margin < 0.5",
        ));
    }
    let change = a.start.is_some() || a.end.is_some();
    let result = super::contain_panics(|| {
        let mut frames = Vec::new();
        let mut cuts = Vec::new();
        let mut failed = Vec::new();
        let mut previous = None;
        let mut worst = None;
        let mut worst_score = (0, 0);
        let mut bytes = 0;
        for frame in (start..=end).step_by(step as usize) {
            if change {
                scene.call_method1("frame_set", (frame,))?;
            }
            let row = sample(py, &scene, a, frame, margin)?;
            bytes += row.to_string().len();
            if bytes > REPLY_BYTES - 10000 {
                return Err(invalid("report too large, use fewer subjects or frames"));
            }
            if previous
                .as_ref()
                .is_some_and(|c: &Value| *c != row["camera"])
            {
                cuts.push(frame)
            }
            previous = Some(row["camera"].clone());
            let mut score = (0, 0);
            for subject in row["objects"].as_array().expect("sample builds an array") {
                let count = subject["issues"].as_array().expect("issue list").len();
                score.0 += usize::from(count > 0);
                score.1 += count;
            }
            if score.0 > 0 {
                failed.push(frame);
                if score > worst_score {
                    worst_score = score;
                    worst = Some(frame);
                }
            }
            frames.push(row);
        }
        Ok(Reply {
            text: format!(
                "Camera QA: {} of {} sampled frames failed. Camera changes: {}. Failed frames: {failed:?}",
                failed.len(),
                frames.len(),
                cuts.len()
            ),
            data: Some(json!({
                "pass":failed.is_empty(), "margin":margin,
                "first_failure":failed.first(), "last_failure":failed.last(),
                "worst_frame":worst, "failed_frames":failed,
                "camera_changes":cuts, "frames":frames
            })),
            ..Default::default()
        })
    });
    if change {
        let kw = PyDict::new(py);
        kw.set_item("subframe", subframe)?;
        let restore = scene.call_method("frame_set", (original,), Some(&kw));
        if !scene.g("camera")?.eq(&camera)? {
            scene.setattr("camera", camera)?
        }
        restore?;
    }
    result
}
