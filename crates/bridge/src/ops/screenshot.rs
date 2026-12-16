//! Capture an existing editor. Never create a camera, set a frame or run a render operator.
use crate::{
    ctx,
    error::{OpResult, invalid},
    kwargs,
    px::{Px, bpy},
};
use bmcp_proto::{Blob, LookArgs, LookView, Reply};
use pyo3::prelude::*;
use std::{fs, path::PathBuf};

struct Shot(PathBuf);
impl Drop for Shot {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        if let Some(dir) = self.0.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}

fn plain(a: &LookArgs) -> bool {
    let expected = LookArgs {
        view: LookView::Screenshot,
        ..Default::default()
    };
    serde_json::to_value(a).ok() == serde_json::to_value(expected).ok()
}

pub fn run(py: Python<'_>, a: &LookArgs) -> OpResult {
    if !plain(a) {
        return Err(invalid(
            "screenshot captures the current editor as shown. Pass only view and instance.",
        ));
    }
    let api = bpy(py)?;
    let context = api.g("context")?;
    if api.g("app")?.b("background")? || context.path("window_manager.windows")?.len()? != 1 {
        return Err(invalid(
            "screenshot needs one interactive Blender window in the selected instance",
        ));
    }
    let _guard = ctx::enter(py)?;
    let area = context
        .opt("area")?
        .ok_or_else(|| invalid("Open a 3D viewport before taking a screenshot"))?;
    if area.string("type")? != "VIEW_3D" || area.i("width")? < 2 || area.i("height")? < 2 {
        return Err(invalid("No visible 3D editor to capture"));
    }
    let id = crate::transport::random_hex(16).map_err(|e| invalid(e.to_string()))?;
    let dir = std::env::temp_dir().join(format!("bmcp-shot-{id}"));
    fs::create_dir(&dir)
        .map_err(|e| invalid(format!("Cannot create screenshot directory ({e})")))?;
    let shot = Shot(dir.join("editor.png"));
    let result = api.path("ops.screen.screenshot_area")?.call(
        (), Some(&kwargs!(py, "filepath" => shot.0.to_string_lossy().as_ref(), "check_existing" => false)),
    )?;
    if !result.contains("FINISHED")? {
        return Err(invalid(
            "Blender cancelled editor capture. No render was started.",
        ));
    }
    let bytes =
        fs::read(&shot.0).map_err(|e| invalid(format!("Cannot read Blender screenshot ({e})")))?;
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(invalid("Blender returned an invalid screenshot"));
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    Ok(Reply {
        text: format!("Live 3D editor, {width} x {height}."),
        data: Some(serde_json::json!({"view":"screenshot","width":width,"height":height})),
        blobs: vec![Blob {
            name: "editor".into(),
            mime: "image/png".into(),
            bytes,
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_preview_edits() {
        let mut a = LookArgs {
            view: LookView::Screenshot,
            ..Default::default()
        };
        assert!(plain(&a));
        a.frames.push(10);
        assert!(!plain(&a));
        a.frames.clear();
        a.isolate = true;
        assert!(!plain(&a));
    }
}
