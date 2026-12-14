//! Live framing from evaluated object bounds and the actual viewport projection.
//! Keep Blender selection, object mode, visibility and camera transforms intact.
use super::{
    look::{V3, bounds},
    measure::{j3, r6},
};
use crate::{
    ctx,
    error::{OpResult, invalid},
    kwargs, lookup,
    px::{Obj, Px, Saved, bpy},
};
use bmcp_proto::{LookArgs, Reply, Shading};
use pyo3::prelude::*;
use serde_json::json;

const FILL: f64 = 0.82;
type Mat = [[f64; 4]; 4];
fn clip(m: &Mat, p: V3) -> [f64; 4] {
    m.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
}
// At fixed rotation, dollying back by d adds d to perspective w.
// In orthographic mode the visible span is proportional to view_distance.
fn fit(m: &Mat, points: &[V3], distance: f64, near: f64, persp: bool) -> f64 {
    let mut needed = near * 2.;
    for &p in points {
        let [x, y, _, w] = clip(m, p);
        let radius = x.abs().max(y.abs()) / FILL;
        let d = if persp {
            distance - w + radius.max(near * 2.)
        } else {
            distance * radius
        };
        needed = needed.max(d);
    }
    needed
}
fn validate(m: &Mat, points: &[V3]) -> Option<[f64; 4]> {
    let mut rect = [1., 1., 0., 0.];
    for &p in points {
        let [x, y, z, w] = clip(m, p);
        if ![x, y, z, w].iter().all(|n| n.is_finite())
            || w <= 0.
            || z.abs() > w
            || x.abs().max(y.abs()) > w * 0.86
        {
            return None;
        }
        let u = (1. + x / w) * 0.5;
        let v = (1. - y / w) * 0.5;
        rect[0] = f64::min(rect[0], u);
        rect[1] = f64::min(rect[1], v);
        rect[2] = f64::max(rect[2], u);
        rect[3] = f64::max(rect[3], v);
    }
    Some(rect)
}
fn projection(rv: &Obj<'_>) -> PyResult<Mat> {
    rv.call_method0("update")?;
    rv.g("perspective_matrix")?.extract()
}
pub fn run(py: Python<'_>, a: &LookArgs) -> OpResult {
    if a.isolate
        || !a.frames.is_empty()
        || !a.angles.is_empty()
        || a.clip.is_some()
        || a.pose.is_some()
        || a.section.is_some()
        || a.labels
        || a.crop.is_some()
        || a.stats
        || a.overlay.is_some()
        || a.overlay_mode.is_some()
        || a.overlay_opacity.is_some()
        || a.size.is_some()
        || a.shading != Shading::Solid
    {
        return Err(invalid(
            "focus accepts only targets; request view=viewport separately for a picture",
        ));
    }
    let api = bpy(py)?;
    let context = api.g("context")?;
    if api.g("app")?.b("background")? || context.path("window_manager.windows")?.len()? != 1 {
        return Err(invalid(
            "focus requires one interactive Blender window in the chosen instance",
        ));
    }
    let _ov = ctx::enter(py)?;
    let area = context.opt("area")?.ok_or_else(|| {
        invalid("no 3D viewport; use scene workspace_action=editor with name VIEW_3D")
    })?;
    if area.string("type")? != "VIEW_3D" {
        return Err(invalid("no active 3D viewport"));
    }
    let space = area.path("spaces.active")?;
    let rv = space.g("region_3d")?;
    if rv.is_none()
        || space.g("region_quadviews")?.len()? > 0
        || space.b("lock_cursor")?
        || !space.g("lock_object")?.is_none()
    {
        return Err(invalid(
            "unlock the viewport and leave quad view before framing",
        ));
    }
    let original = rv.string("view_perspective")?;
    if original == "CAMERA" && space.b("lock_camera")? {
        return Err(invalid(
            "locked camera view protected; leave camera view before framing",
        ));
    }
    let obs = if a.targets.is_empty() {
        context.g("selected_objects")?.each()?
    } else {
        lookup::objects(py, &a.targets)?
    };
    if obs.is_empty() || obs.len() > 4096 {
        return Err(invalid("select or name 1..4096 visible objects"));
    }
    let layer = context.g("view_layer")?;
    let mut names = vec![];
    for o in &obs {
        let name = o.string("name")?;
        if layer.g("objects")?.call_method1("get", (&name,))?.is_none()
            || !o
                .kw(
                    "visible_get",
                    &kwargs!(py,"view_layer"=>&layer,"viewport"=>&space),
                )?
                .extract::<bool>()?
        {
            return Err(invalid(format!(
                "{name} is hidden or outside this viewport; visibility unchanged"
            )));
        }
        names.push(name);
    }
    let b = bounds(py, &obs)?.ok_or_else(|| invalid("no evaluated bounds"))?;
    if !b.corners.iter().flatten().all(|x| x.is_finite()) || b.size().iter().all(|x| *x < 1e-9) {
        return Err(invalid("targets have no usable spatial extent"));
    }
    let center = b.center();
    let near = space.f("clip_start")?;
    let mut saved = Saved::default();
    for attr in [
        "view_perspective",
        "view_rotation",
        "view_distance",
        "view_location",
    ] {
        saved.remember(&rv, attr)?;
    }
    let result = (|| -> OpResult {
        if original == "CAMERA" {
            rv.setattr("view_perspective", "PERSP")?;
        }
        let persp = rv.string("view_perspective")? == "PERSP";
        rv.setattr("view_location", center)?;
        let seed = b.size().into_iter().fold(near * 2., f64::max);
        rv.setattr("view_distance", seed)?;
        let m = projection(&rv)?;
        let d = fit(&m, &b.corners, rv.f("view_distance")?, near, persp);
        if !d.is_finite() || d <= 0. {
            return Err(invalid("invalid projection distance"));
        }
        rv.setattr("view_distance", d)?;
        let actual = projection(&rv)?;
        let rect = validate(&actual, &b.corners).ok_or_else(|| {
            invalid("bounds clipped or outside viewport; check clip range and view locks")
        })?;
        area.call_method0("tag_redraw")?;
        let count = names.len();
        names.truncate(12);
        let data = json!({"focused":count,"targets":names,"center":j3(&center),"distance":r6(rv.f("view_distance")?),"rect":rect.map(r6),"projection":rv.string("view_perspective")?});
        Ok(Reply {
            text: format!("Framed {count} objects in the live viewport"),
            data: Some(data),
            ..Default::default()
        })
    })();
    if result.is_err() {
        saved.restore();
        rv.call_method0("update")?;
        area.call_method0("tag_redraw")?;
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closer_corner_controls_distance() {
        let m = [
            [2., 0., 0., 0.],
            [0., 3., 0., 0.],
            [0.; 4],
            [0., 0., -1., 5.],
        ];
        let pts = [[1., 1., 2.], [-1., -1., -2.]];
        assert!((fit(&m, &pts, 5., 0.01, true) - (2. + 3. / FILL)).abs() < 1e-8);
        assert!(validate(&m, &pts).is_none());
        assert!(validate(&m, &[[0., 0., 6.]]).is_none());
    }
    #[test]
    fn ortho_fit_and_bounds() {
        let m = [
            [0.5, 0., 0., 0.],
            [0., 0.25, 0., 0.],
            [0., 0., 0.1, 0.],
            [0., 0., 0., 1.],
        ];
        let pts = [[-1., -1., 0.], [1., 1., 0.]];
        assert!((fit(&m, &pts, 4., 0.01, false) - 2. / FILL).abs() < 1e-8);
        assert_eq!(validate(&m, &pts), Some([0.25, 0.375, 0.75, 0.625]));
        assert!(validate(&m, &[[0., 0., 11.]]).is_none());
    }
}
