//! Server-side checks shared by immediate renders and checkpoint jobs.
use bmcp_proto::{RenderAction, RenderArgs};
use serde_json::{Value, json};

pub fn validate(a: &RenderArgs) -> Result<u64, String> {
    use RenderAction::*;
    if !matches!(a.action, Plan | Run | Start) {
        return Ok(0);
    }
    if a.job_id.is_some() || a.crop.is_some() || a.pass.is_some() {
        return Err(
            "Use action=status, image or cancel for a job. crop and pass require image.".into(),
        );
    }
    if a.fields.is_some() {
        return Err("fields requires action=settings".into());
    }
    if a.settings.is_some()
        || a.percentage.is_some()
        || a.max_bounces.is_some()
        || a.adaptive_threshold.is_some()
        || a.film_transparent.is_some()
    {
        return Err("settings, percentage, max_bounces, adaptive_threshold and film_transparent require action=configure".into());
    }
    if a.samples == Some(0) {
        return Err("samples must be positive".into());
    }
    if a.resolution.is_some_and(|[w, h]| w < 4 || h < 4) {
        return Err("resolution requires width and height of at least 4 pixels".into());
    }
    if a.output.as_deref().is_some_and(|p| p.trim().is_empty()) {
        return Err("output cannot be blank. Omit it for automatic output.".into());
    }
    if a.camera.is_some() && (!a.cameras.is_empty() || !a.viewpoints.is_empty()) {
        return Err("Use camera or cameras/viewpoints, not both".into());
    }
    let Some([start, end, step]) = a.frames else {
        return Ok(1);
    };
    if a.frame.is_some() {
        return Err("Choose frame or frames, not both".into());
    }
    bmcp_proto::render::check_frames([start, end, step])?;
    if step <= 0 {
        return Err("frames step must be positive".into());
    }
    Ok(((i64::from(end) - i64::from(start)) / i64::from(step) + 1) as u64)
}

pub fn summary(
    plan: &Value,
    count: u64,
    automatic: bool,
    warnings: Vec<String>,
    min_gb: f64,
) -> Result<Value, String> {
    let cells = plan["cells"]
        .as_array()
        .filter(|c| !c.is_empty())
        .ok_or("Blender returned no render cells")?;
    let total = count
        .checked_mul(cells.len() as u64)
        .ok_or("Render count overflow")?;
    let mut out = plan.clone();
    out["frames_per_cell"] = json!(count);
    out["total_frame_views"] = json!(total);
    out["automatic_output"] = json!(automatic);
    out["disk_min_gb"] = json!(min_gb);
    out["disk_warnings"] = json!(warnings);
    out["started"] = json!(false);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(v: Value) -> RenderArgs {
        serde_json::from_value(v).unwrap()
    }
    #[test]
    fn count_is_inclusive_and_wide() {
        assert_eq!(validate(&args(json!({"frames":[-2,5,3]}))).unwrap(), 3);
        assert_eq!(
            validate(&args(json!({"frames":[i32::MIN,i32::MAX,1]}))).unwrap(),
            4294967296
        );
        assert_eq!(
            summary(&json!({"cells":[{},{}]}), 3, true, vec![], 2.).unwrap()["total_frame_views"],
            6
        );
        assert!(summary(&json!({}), 1, true, vec![], 2.).is_err());
    }
    #[test]
    fn reject_accidental_work() {
        for v in [
            json!({"job_id":"x"}),
            json!({"frames":[1,9,0]}),
            json!({"frames":[1,9,-1]}),
            json!({"frame":2,"frames":[1,2,1]}),
            json!({"resolution":[0,1]}),
            json!({"samples":0}),
            json!({"camera":"A","cameras":["B"]}),
            json!({"percentage":50}),
            json!({"output":" "}),
        ] {
            assert!(validate(&args(v.clone())).is_err(), "{v}");
        }
        assert!(validate(&args(json!({"action":"status","job_id":"x"}))).is_ok());
    }
}
