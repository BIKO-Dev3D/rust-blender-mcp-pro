//! Opt-in presentation layer. The typed router remains authoritative.
use rmcp::model::{CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Tool};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex},
};
pub const GUIDE: &str = "Inspect first and after manual changes. Exact names. Optional fields in extra. Frame ranges inclusive. instance selects PID. Details via response=full or pro_info(report). Batch {op,args,id?} with expected_revision, dry_run then atomic. Unique operation_id guards retries per server. Atomic verify_camera rolls back failures. Confirm destructive changes. Disk writes irreversible. Only approved local moves use repair={object,location:[x,y,z]}. Verify repairs.";
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Query {
    fields: Option<String>,
    search: Option<String>,
    tool: Option<String>,
    report: Option<u64>,
}
#[derive(Default)]
pub struct State {
    definitions: HashMap<String, Value>,
    reports: Mutex<Reports>,
    ids: Mutex<HashSet<String>>,
}
#[derive(Default)]
struct Reports {
    next: u64,
    bytes: usize,
    saved: VecDeque<(u64, String)>,
}
const LIMIT: usize = 8 * 1024 * 1024;
impl Reports {
    fn save(&mut self, data: String) -> Option<u64> {
        if data.len() > LIMIT {
            return None;
        }
        while self.bytes + data.len() > LIMIT || self.saved.len() >= 32 {
            self.bytes -= self.saved.pop_front()?.1.len();
        }
        self.next += 1;
        self.bytes += data.len();
        self.saved.push_back((self.next, data));
        Some(self.next)
    }
}
pub struct Mode {
    name: String,
    full: bool,
    issues: bool,
}
impl State {
    pub fn register(&mut self, t: &mut Tool) {
        let name = t.name.to_string();
        if name == "pro_info" {
            let mut props = (*t.input_schema).clone();
            props["properties"]["instance"] = json!({"type":"integer"});
            t.input_schema = Arc::new(props);
            // The helper already has its public schema. Index it without compacting it again.
            self.definitions
                .insert(name, serde_json::to_value(&*t).unwrap());
            return;
        }
        let mut schema = Value::Object((*t.input_schema).clone());
        let summary = matches!(
            name.as_str(),
            "validate_scene" | "camera_qa" | "scene" | "file" | "inspect" | "batch"
        );
        if summary {
            schema["properties"]["response"] = json!({"enum":["summary","issues","full"]});
        }
        if name == "batch" {
            schema["properties"]["operation_id"] = json!({"type":"string"});
        }
        let mut original = serde_json::to_value(&*t).unwrap();
        original["inputSchema"] = schema.clone();
        self.definitions.insert(name.clone(), original);
        let (desc, fields) = match name.as_str() {
            "garment" => (
                "Fit group or extra.band [zmin,zmax]. Check contact.",
                "group frames",
            ),
            "facial" => (
                "Shape keys. Split +X left, extra.center sets plane. Pose 0..1.",
                "source weights",
            ),
            "animation_qa" => ("Audit active keys, feet or loop.", "frames feet"),
            "validate_scene" => ("Frame QA. checks: kind,object + options via pro_info.", "start end checks"),
            "retarget" => ("Fresh FK. Map target→source.", "map frames"),
            "rig" => (
                "Create from bones. Game keeps bindings. Switch controls IK. Mirror roll from bone.",
                "bones bone",
            ),
            "camera_qa" => (
                "Framing/depth. Inclusive, ≤300 samples. Margin [0,0.5). Separate mesh occluders.",
                "camera start end step margin occluders",
            ),
            "session" => ("Manage Blender instances", "pid headless"),
            "scene" => (
                "Scene/layers. Switch by workspace name. Editor by type or label. Editors lists choices.",
                "name workspace_action",
            ),
            "inspect" => (
                "Datablock target object:Cube. Query manual/api (extra.index, api extra.live), docs live. Mesh object.",
                "target query object",
            ),
            "batch" => (
                "Preflight with dry_run. Atomic QA step goes last.",
                "expected_revision atomic dry_run operation_id",
            ),
            "file" => ("File info and IO", "path"),
            "measure" => ("Spatial queries and mesh QA", "objects"),
            "animate" => (
                "Keyframes and timing. key needs keys [{path,frame,value}].",
                "target keys",
            ),
            "record_viewport" => ("Camera + audio MP4. 720x1280 at 30fps, preview:true samples 10/s. Or live:true for visible 540x960.", "start end output live preview"),
            "look" => (
                "screenshot captures live 3D editor without rendering. focus frames targets.",
                "view targets frames",
            ),
            "material" => ("Edit materials", "name"),
            "render" => (
                "Plan checks start without rendering. Frames [first,last,step].",
                "job_id camera frames output",
            ),
            "stage" => ("Camera, lighting and world", "targets"),
            "mesh_edit" => ("Edit geometry", "objects"),
            "exec" => ("Run Blender Python under configured policy", "read_only"),
            "set" => (
                "Set target object:Cube or scene. Values map uses radians.",
                "",
            ),
            "uv" => ("Unwrap and adjust UVs", "method"),
            "assets" => ("Search or import assets", "query"),
            "bake" => ("Bake texture", "kind"),
            "undo" => ("Undo or redo", "redo"),
            _ => return,
        };
        t.description = match name.as_str() {
            "file" | "session" | "material" | "mesh_edit" | "uv" | "assets" | "undo" => None,
            _ => Some(desc.into()),
        };
        let mut short = json!({"type":"object","properties":{"extra":{"type":"object"}}});
        if let Some(req) = schema.get("required") {
            short["required"] = req.clone();
        }
        for (k, v) in schema["properties"].as_object().unwrap() {
            if k != "action"
                && k != "response"
                && k != "instance"
                && !fields.split_whitespace().any(|f| f == k)
                && !schema["required"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|s| s == k))
            {
                continue;
            }
            let s = v["$ref"]
                .as_str()
                .and_then(|r| schema.pointer(r.trim_start_matches('#')))
                .unwrap_or(v);
            let mut p = json!({});
            for key in ["type", "enum", "default"] {
                if let Some(x) = s.get(key) {
                    p[key] = x.clone()
                }
            }
            if s["type"] == "array" {
                p["items"] = json!({"type":s["items"]["type"].as_str().unwrap_or("object")});
            }
            if let Some(default) = v.get("default") {
                p["default"] = default.clone();
            }
            if name == "batch" && k == "steps" {
                p["items"] = json!({"type":"object","properties":{"op":{"type":"string"},"args":{"type":"object"},"id":{"type":"string"}},"required":["op"]});
            }
            if p["enum"].is_array() && p["type"] == "string" {
                p.as_object_mut().unwrap().remove("type");
            }
            short["properties"][k] = p;
        }
        if schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .all(|k| short["properties"].get(k).is_some())
        {
            short["properties"].as_object_mut().unwrap().remove("extra");
        }
        t.input_schema = Arc::new(short.as_object().unwrap().clone());
    }
    pub fn lookup(&self, q: Query) -> Result<String, String> {
        use crate::pro_help;
        match (q.tool, q.report, q.fields, q.search) {
            (Some(t), None, fields, None) => {
                let t = t.trim().to_ascii_lowercase();
                let def = self
                    .definitions
                    .get(&t)
                    .ok_or_else(|| pro_help::unknown("tool", &t, self.definitions.keys()))?;
                match fields {
                    Some(f) => pro_help::select(def, &f),
                    None => Ok(def.to_string()),
                }
            }
            (None, None, None, Some(s)) => pro_help::search(&self.definitions, &s),
            (None, Some(id), None, None) => self
                .reports
                .lock()
                .unwrap()
                .saved
                .iter()
                .find(|r| r.0 == id)
                .map(|r| r.1.clone())
                .ok_or("Report expired or unknown".into()),
            _ => Err("Use tool with optional fields, search, or report alone".into()),
        }
    }
    pub fn prepare(&self, r: &mut CallToolRequestParams) -> Result<Mode, String> {
        let name = r.name.to_string();
        let a = r.arguments.get_or_insert_with(Default::default);
        if name == "pro_info" {
            return Ok(Mode {
                name,
                full: true,
                issues: false,
            });
        }
        let fields =
            &self.definitions.get(&name).ok_or("Unknown tool")?["inputSchema"]["properties"];
        if fields.get("extra").is_none()
            && let Some(opts) = a.remove("extra")
        {
            for (k, v) in opts.as_object().ok_or("extra must be an object")? {
                if k == "instance" || a.insert(k.clone(), v.clone()).is_some() {
                    return Err(format!("Duplicate or misplaced field {k}"));
                }
            }
        }
        for k in a.keys() {
            if fields.get(k).is_none() {
                return Err(format!("Unknown {name} field {k}. Use pro_info(tool)."));
            }
        }
        let detail = a.remove("response").unwrap_or(json!("summary"));
        if !matches!(detail.as_str(), Some("summary" | "issues" | "full")) {
            return Err("Expected summary, issues or full".into());
        }
        if let Some(steps) = a
            .get("steps")
            .and_then(Value::as_array)
            .filter(|_| name == "batch")
        {
            for (i, step) in steps.iter().enumerate() {
                if let Some(key) = step.as_object().and_then(|o| {
                    o.keys()
                        .find(|k| !matches!(k.as_str(), "op" | "args" | "id"))
                }) {
                    return Err(format!(
                        "Step {i}: unexpected {key}. Put tool fields under args."
                    ));
                }
                let op = step["op"].as_str().unwrap_or("");
                let tool = match op {
                    "verify_camera" => "camera_qa",
                    v => v,
                };
                // The object operation remains available only inside batch.
                if op == "object" && let Some(args) = step["args"].as_object() {
                    static FIELDS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
                    let schema = FIELDS.get_or_init(|| serde_json::to_value(
                        rmcp::schemars::schema_for!(bmcp_proto::ObjectArgs)).unwrap());
                    for key in args.keys() {
                        if schema["properties"].get(key).is_none() {
                            return Err(format!("Step {i}: invalid object field {key}."));
                        }
                    }
                }
                if let Some(def) = self.definitions.get(tool)
                    && let Some(args) = step["args"].as_object()
                {
                    for k in args.keys() {
                        if k == "repair" && op != tool {
                            continue;
                        }
                        if k == "instance" {
                            continue;
                        } // Keep the specific routing error from the batch handler.
                        if k == "response" || def["inputSchema"]["properties"].get(k).is_none() {
                            return Err(format!(
                                "Step {i}: invalid {op} field {k}. Use pro_info for {tool}."
                            ));
                        }
                    }
                }
            }
        }
        if name == "batch"
            && let Some(id) = a.remove("operation_id")
        {
            let id = id
                .as_str()
                .filter(|x| !x.is_empty() && x.len() <= 128)
                .ok_or("Invalid operation_id")?;
            if a.get("dry_run") != Some(&Value::Bool(true)) {
                let mut ids = self.ids.lock().unwrap();
                if ids.len() >= 16384 {
                    return Err("Operation ID capacity reached".into());
                }
                if !ids.insert(id.into()) {
                    return Err(
                        "Duplicate operation_id blocked. Inspect current state before retrying."
                            .into(),
                    );
                }
            }
        }
        Ok(Mode {
            name,
            full: detail == "full"
                || matches!(
                    a.get("action").and_then(Value::as_str),
                    Some("manual" | "api")
                ),
            issues: detail == "issues",
        })
    }
    pub fn finish(&self, m: Mode, r: CallToolResponse) -> CallToolResponse {
        let CallToolResponse::Complete(ref result) = r else {
            return r;
        };
        if m.full || result.is_error == Some(true) || result.content.len() != 1 {
            return r;
        }
        let Some(text) = result.content[0].as_text() else {
            return r;
        };
        let d = result.structured_content.as_ref().unwrap_or(&Value::Null);
        let mut out = match m.name.as_str() {
            "validate_scene" if d["failures"].is_array() => {
                let rows = d["failures"].as_array().unwrap();
                if m.issues || rows.len() <= 4 {
                    return CallToolResult::success(vec![ContentBlock::text(d.to_string())]).into();
                }
                json!({"pass":false,"frames":d["frames"],"count":rows.len(),"first":&rows[..4]})
            }
            "camera_qa" if d["frames"].is_array() => {
                let mut counts = std::collections::BTreeMap::new();
                let mut issues = vec![];
                for f in d["frames"].as_array().unwrap() {
                    for o in f["objects"].as_array().into_iter().flatten() {
                        for issue in o["issues"].as_array().into_iter().flatten() {
                            *counts
                                .entry(issue.as_str().unwrap_or("unknown"))
                                .or_insert(0usize) += 1;
                            if m.issues {
                                issues.push(json!([f["frame"], o["name"], issue]));
                            }
                        }
                    }
                }
                json!({"pass":d["pass"],"samples":d["frames"].as_array().unwrap().len(),"failed":d["failed_frames"].as_array().map(Vec::len),"first":d["first_failure"],"last":d["last_failure"],"worst":d["worst_frame"],"issue_counts":counts,"issues":issues,"camera_changes":d["camera_changes"]})
            }
            "batch" if d["results"].is_array() => {
                let mut v = d.clone();
                for row in v["results"].as_array_mut().unwrap() {
                    if row["ok"] == true {
                        row.as_object_mut().unwrap().remove("text");
                        if row["data"]["verified"] == true {
                            row["verified"] = json!(true);
                            row["repaired"] = row["data"]["repaired"].clone();
                        }
                        row.as_object_mut().unwrap().remove("data");
                    }
                }
                v
            }
            "file" if !d["blender_version"].is_null() => d.clone(),
            "scene" if text.text.contains("objects 1-") && !m.issues => {
                let mut lines = text.text.lines();
                let settings = lines.next().unwrap_or("");
                let file = lines.next().unwrap_or("");
                let active = lines.next().unwrap_or("");
                let header = lines.find(|l| l.starts_with("objects 1-")).unwrap_or("");
                let names = lines
                    .take(20)
                    .map(|l| l.split("  ").next().unwrap_or(l))
                    .collect::<Vec<_>>();
                json!({"settings":settings,"file":file,"active":active,"page":header,"names":names,"partial":true})
            }
            "inspect" if text.text.starts_with("<Object ") && !m.issues => {
                let fields = text
                    .text
                    .lines()
                    .skip(1)
                    .filter(|l| {
                        [
                            "geometry:",
                            "type:",
                            "dimensions:",
                            "location:",
                            "rotation_euler:",
                            "scale:",
                            "parent:",
                            "active_material:",
                        ]
                        .iter()
                        .any(|k| l.trim_start().starts_with(k))
                    })
                    .take(10)
                    .map(str::trim)
                    .collect::<Vec<_>>();
                json!({"object":text.text.lines().next(),"fields":fields,"partial":true})
            }
            "scene" | "inspect" if text.text.len() > 600 && !m.issues => {
                json!({"preview":text.text.lines().take(12).collect::<Vec<_>>().join("\n").chars().take(380).collect::<String>(),"partial":true})
            }
            _ => return r,
        };
        if let Some(rev) = d.get("revision") {
            out["revision"] = rev.clone();
        }
        let data = serde_json::to_string(result).unwrap();
        let Some(id) = self.reports.lock().unwrap().save(data) else {
            return r;
        };
        out["report"] = json!(id);
        CallToolResult::success(vec![ContentBlock::text(out.to_string())]).into()
    }
}
