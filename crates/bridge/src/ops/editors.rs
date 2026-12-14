//! Resolve existing editor areas without rewriting a user's screens.
use crate::{
    error::{OpResult, invalid},
    px::{Obj, Px},
};
use bmcp_proto::{Reply, SceneArgs, WorkspaceAction};
use pyo3::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn key(name: &str) -> String {
    let k = name.trim().to_ascii_uppercase().replace([' ', '-'], "_");
    match k.as_str() {
        "3D_VIEWPORT" | "3D_VIEW" | "VIEWPORT" => "VIEW_3D",
        "SHADER" | "SHADER_EDITOR" | "SHADERNODETREE" => "SHADER_EDITOR",
        "GEOMETRY_NODES"
        | "GEOMETRY_NODE_EDITOR"
        | "GEOMETRY_NODES_EDITOR"
        | "GEOMETRYNODETREE" => "GEOMETRY_NODES",
        "COMPOSITOR" | "COMPOSITING" | "COMPOSITORNODETREE" => "COMPOSITOR",
        "TEXTURE_NODE_EDITOR" | "TEXTURENODETREE" => "TEXTURE_NODE_EDITOR",
        "UV" | "UV_EDITOR" => "UV_EDITOR",
        "GRAPH" | "FCURVES" => "GRAPH_EDITOR",
        "DOPE_SHEET" | "DOPESHEET" => "DOPESHEET_EDITOR",
        "ACTION_EDITOR" => "ACTION",
        "PYTHON_CONSOLE" => "CONSOLE",
        "TEXT" => "TEXT_EDITOR",
        "NONLINEAR_ANIMATION" | "NLA" => "NLA_EDITOR",
        "VIDEO_SEQUENCER" | "SEQUENCER" => "SEQUENCE_EDITOR",
        "FILE_BROWSER" => "FILE_BROWSER",
        "ASSET_BROWSER" => "ASSETS",
        "MOVIE_CLIP_EDITOR" => "CLIP_EDITOR",
        _ => return k,
    }
    .into()
}

#[derive(Clone)]
struct Area {
    kind: String,
    ui: String,
    width: i64,
    height: i64,
}
impl Area {
    fn pixels(&self) -> i64 {
        self.width * self.height
    }
    fn describe(&self) -> Value {
        json!({"type":self.kind,"ui":self.ui,"size":[self.width,self.height]})
    }
    fn keys(&self) -> Vec<String> {
        // Several distinct editors share the same Blender area type.
        // Match the specific UI mode rather than reporting its sibling as visible.
        if matches!(
            (self.kind.as_str(), self.ui.as_str()),
            (
                "DOPESHEET_EDITOR",
                "TIMELINE" | "ACTION" | "SHAPEKEY" | "GPENCIL" | "MASK"
            ) | ("IMAGE_EDITOR", "UV")
                | ("FILE_BROWSER", "ASSETS")
                | ("GRAPH_EDITOR", "DRIVERS")
        ) {
            return vec![key(&self.ui)];
        }
        let mut ids = vec![self.kind.clone()];
        if !self.ui.is_empty() && self.ui != "NONE" {
            ids.push(key(&self.ui));
        }
        ids.sort();
        ids.dedup();
        ids
    }
}
fn areas(screen: &Obj<'_>, visible: bool) -> PyResult<Vec<Area>> {
    let mut out = vec![];
    for ar in screen.g("areas")?.each()? {
        let kind = ar.string("type")?;
        if matches!(kind.as_str(), "EMPTY" | "TOPBAR" | "STATUSBAR") {
            continue;
        }
        let width = ar.i("width")?;
        let height = ar.i("height")?;
        if visible && (width <= 1 || height <= 1) {
            continue;
        }
        let ui = ar.string("ui_type")?;
        out.push(Area {
            kind,
            ui,
            width,
            height,
        });
    }
    Ok(out)
}

type Choices = BTreeMap<String, (String, Area)>;
fn record(choices: &mut Choices, ws: &str, area: &Area) {
    for id in area.keys() {
        if choices
            .get(&id)
            .is_none_or(|(_, old)| area.pixels() > old.pixels())
        {
            choices.insert(id, (ws.to_owned(), area.clone()));
        }
    }
}
pub(super) fn navigate(
    a: &SceneArgs,
    win: &Obj<'_>,
    spaces: &Obj<'_>,
    index: usize,
    active: &str,
) -> OpResult {
    let list = a.workspace_action == Some(WorkspaceAction::Editors);
    if list && a.name.is_some() {
        return Err(invalid(
            "editors lists available areas; use editor with name to navigate",
        ));
    }
    let requested = key(a.name.as_deref().unwrap_or_default());
    if !list && requested.is_empty() {
        return Err(invalid(
            "editor requires name; use workspace_action=editors for choices",
        ));
    }
    let screen = win.g("screen")?;
    let mut current = Choices::new();
    for area in areas(&screen, true)? {
        record(&mut current, active, &area);
    }
    let reply = |text: String, data: Value| {
        Ok(Reply {
            text,
            data: Some(data),
            ..Default::default()
        })
    };
    if !list && let Some((_, area)) = current.get(&requested) {
        return reply(
            format!("{active}: {requested} already visible"),
            json!({"window":index,"previous":active,"active":active,"editor":requested,"area":area.describe(),"changed":false}),
        );
    }
    let mut choices = Choices::new();
    for ws in spaces.each()? {
        let name = ws.string("name")?;
        if name == active {
            continue;
        }
        for other in ws.g("screens")?.each()? {
            if other.b("show_fullscreen")? {
                continue;
            }
            for area in areas(&other, false)? {
                record(&mut choices, &name, &area);
            }
        }
    }
    // Prefer the current window even if another tab contains a larger copy.
    choices.extend(current.clone());
    if list {
        let visible: BTreeMap<_, _> = current
            .iter()
            .map(|(id, (_, ar))| (id, ar.describe()))
            .collect();
        let available: BTreeMap<_, _> = choices.iter().map(|(id, (ws, _))| (id, ws)).collect();
        return reply(
            format!(
                "{active} editors: {}",
                current.keys().cloned().collect::<Vec<_>>().join(", ")
            ),
            json!({"window":index,"active":active,"visible":visible,"available":available}),
        );
    }
    let Some((target, _)) = choices.get(&requested) else {
        return Err(invalid(format!(
            "No existing editor {requested:?}. Available: {}",
            choices.keys().cloned().collect::<Vec<_>>().join(", ")
        )));
    };
    if screen.b("show_fullscreen")? {
        return Err(invalid(
            "leave maximized or fullscreen editor before switching workspaces",
        ));
    }
    let ws = spaces.call_method1("get", (target,))?;
    win.setattr("workspace", &ws)?;
    reply(
        format!("Requested {requested} in {target}"),
        json!({"window":index,"pending":true,"previous":active,"target":target,"editor":requested}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subtype_and_size() {
        let mut choices = Choices::new();
        let mut area = Area {
            kind: "NODE_EDITOR".into(),
            ui: "ShaderNodeTree".into(),
            width: 300,
            height: 200,
        };
        record(&mut choices, "Shading", &area);
        area.ui = "GeometryNodeTree".into();
        area.width = 600;
        record(&mut choices, "Geometry Nodes", &area);
        assert_eq!(choices[&key("Shader Editor")].0, "Shading");
        assert_eq!(choices[&key("geometry nodes")].0, "Geometry Nodes");
        assert_eq!(choices["NODE_EDITOR"].0, "Geometry Nodes");
        assert_ne!(key("UV Editor"), key("image editor"));
        area.kind = "DOPESHEET_EDITOR".into();
        area.ui = "TIMELINE".into();
        assert_eq!(area.keys(), ["TIMELINE"]);
        area.kind = "IMAGE_EDITOR".into();
        area.ui = "UV".into();
        assert_eq!(area.keys(), ["UV_EDITOR"]);
    }
}
