//! Framing checks for evaluated subject bounds. A box can overestimate the
//! silhouette and cannot establish whether another object occludes the subject.

#[derive(Debug, Clone, PartialEq)]
pub struct Projection {
    /// Full-frame coordinates [left, bottom, right, top], without clamping.
    /// A perspective box reaching or crossing the eye plane has no finite bounds.
    pub bounds: Option<[f64; 4]>,
    /// Minimum and maximum signed depth in scene units, positive in front.
    pub depth: [f64; 2],
    /// Depth failures first, then safe-area failures in bounds order.
    pub issues: Vec<&'static str>,
}

/// Project the camera-local corners of one evaluated box. Pass Blender's
/// Camera.view_frame(scene=scene) corners in any order to preserve lens shift,
/// sensor fit and pixel aspect. Use perspective=false only for orthographic
/// cameras. The safe margin is a fraction of each full image dimension.
pub fn project(
    frame: [[f64; 3]; 4],
    perspective: bool,
    near: f64,
    far: f64,
    corners: [[f64; 3]; 8],
    margin: f64,
) -> Result<Projection, &'static str> {
    if !(0.0..0.5).contains(&margin) {
        return Err("safe margin must be in [0, 0.5)");
    }
    if !(near > 0.0 && far > near && far.is_finite()) {
        return Err("clip distances must be finite and satisfy 0 < near < far");
    }
    if !frame
        .iter()
        .chain(&corners)
        .flatten()
        .all(|v| v.is_finite())
    {
        return Err("camera frame and subject coordinates must be finite");
    }

    // Both the window and the subject lie on a common plane at unit depth
    // after perspective division. Orthographic coordinates need no division.
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for point in frame {
        let divisor = if perspective { -point[2] } else { 1.0 };
        if divisor <= 0.0 {
            return Err("perspective frame must lie in front of the camera");
        }
        for axis in 0..2 {
            let value = point[axis] / divisor;
            lo[axis] = lo[axis].min(value);
            hi[axis] = hi[axis].max(value);
        }
    }
    let size = [hi[0] - lo[0], hi[1] - lo[1]];
    if !size.iter().all(|&s| s.is_finite() && s > 0.0) {
        return Err("camera frame must have finite positive width and height");
    }

    let mut depth = [f64::INFINITY, f64::NEG_INFINITY];
    for [_, _, z] in corners {
        depth[0] = depth[0].min(-z);
        depth[1] = depth[1].max(-z);
    }
    let mut issues = Vec::new();
    if depth[0] <= 0.0 {
        issues.push("behind");
    } else if depth[0] < near {
        issues.push("near_clip");
    }
    if depth[1] > far {
        issues.push("far_clip");
    }
    if perspective && depth[0] <= 0.0 {
        return Ok(Projection {
            bounds: None,
            depth,
            issues,
        });
    }

    let mut bounds = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for point in corners {
        let divisor = if perspective { -point[2] } else { 1.0 };
        for axis in 0..2 {
            let uv = (point[axis] / divisor - lo[axis]) / size[axis];
            if !uv.is_finite() {
                return Err("projected subject coordinates overflowed");
            }
            bounds[axis] = bounds[axis].min(uv);
            bounds[axis + 2] = bounds[axis + 2].max(uv);
        }
    }
    // Match camera_frame's tolerance in normalized image coordinates.
    let upper = 1.0 - margin;
    let gaps = [
        bounds[0] - margin,
        bounds[1] - margin,
        upper - bounds[2],
        upper - bounds[3],
    ];
    for (side, gap) in ["left", "bottom", "right", "top"].into_iter().zip(gaps) {
        if gap < -1e-5 {
            issues.push(side);
        }
    }
    Ok(Projection {
        bounds: Some(bounds),
        depth,
        issues,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Shifted and twice as wide as tall. The perspective window at unit
    // depth is [-1, 3] x [-1, 1].
    const FRAME: [[f64; 3]; 4] = [
        [6.0, 2.0, -2.0],
        [-2.0, 2.0, -2.0],
        [-2.0, -2.0, -2.0],
        [6.0, -2.0, -2.0],
    ];

    fn cuboid(a: [f64; 3], b: [f64; 3]) -> [[f64; 3]; 8] {
        std::array::from_fn(|i| std::array::from_fn(|axis| [a, b][(i >> axis) & 1][axis]))
    }

    #[test]
    fn perspective_extrema_can_come_from_different_depths() {
        let points = cuboid([1.0, -1.0, -4.0], [2.0, 1.0, -2.0]);
        let p = project(FRAME, true, 2.0, 4.0, points, 0.25).unwrap();
        assert_eq!(p.bounds, Some([0.3125, 0.25, 0.5, 0.75]));
        assert_eq!(p.depth, [2.0, 4.0]);
        assert!(p.issues.is_empty());
    }

    #[test]
    fn orthographic_projection_preserves_coordinates_behind_camera() {
        let points = cuboid([-4.0, 0.0, -10.0], [2.0, 3.0, 1.0]);
        let p = project(FRAME, false, 0.1, 9.0, points, 0.0).unwrap();
        assert_eq!(p.bounds, Some([-0.25, 0.5, 0.5, 1.25]));
        assert_eq!(p.depth, [-1.0, 10.0]);
        assert_eq!(p.issues, ["behind", "far_clip", "left", "top"]);
    }

    #[test]
    fn perspective_eye_plane_suppresses_only_image_bounds() {
        for z in [0.0, 1.0] {
            let points = cuboid([-2.0, -2.0, -10.0], [2.0, 2.0, z]);
            let p = project(FRAME, true, 0.1, 9.0, points, 0.05).unwrap();
            assert_eq!(p.bounds, None);
            assert_eq!(p.issues, ["behind", "far_clip"]);
        }
    }

    #[test]
    fn positive_depth_can_fail_clipping_and_all_safe_edges() {
        let points = cuboid([-1.0, -1.0, -4.0], [3.0, 1.0, -1.0]);
        let p = project(FRAME, true, 2.0, 3.0, points, 0.05).unwrap();
        assert_eq!(p.bounds, Some([0.0, 0.0, 1.0, 1.0]));
        assert_eq!(
            p.issues,
            ["near_clip", "far_clip", "left", "bottom", "right", "top"]
        );
    }

    #[test]
    fn safe_area_tolerance_is_in_image_units() {
        let points = cuboid([-1.00004, -1.0, -4.0], [5.00016, 1.0, -1.0]);
        let p = project(FRAME, false, 0.1, 10.0, points, 0.125).unwrap();
        assert_eq!(p.issues, ["right"]);
    }

    #[test]
    fn rejects_invalid_inputs_and_projection_overflow() {
        let points = [[0.0, 0.0, -1.0]; 8];
        for margin in [-0.1, 0.5, f64::NAN] {
            assert!(project(FRAME, true, 0.1, 10.0, points, margin).is_err());
        }
        for (near, far) in [(0.0, 1.0), (1.0, 1.0), (1.0, f64::INFINITY)] {
            assert!(project(FRAME, true, near, far, points, 0.0).is_err());
        }
        for frame in [[FRAME[0]; 4], [[0.0; 3]; 4], [[f64::NAN; 3]; 4]] {
            assert!(project(frame, true, 0.1, 10.0, points, 0.0).is_err());
        }
        for point in [[f64::NAN, 1.0, -1.0], [f64::MAX, 1.0, -0.5]] {
            assert!(project(FRAME, true, 0.1, 10.0, [point; 8], 0.0).is_err());
        }
    }
}
