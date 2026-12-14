//! Several tool calls in one round trip. Every step is parsed and checked
//! before any runs. Atomic batches then run as one undo step that is rolled
//! back as a whole when a step fails; others run step by step, each as its
//! own call would.

use super::{exec, run_body, run_op};
use crate::error::{OpErr, OpResult, invalid};
use crate::px::{Px, bpy};
use crate::transport::Job;
use crate::{ctx, runtime, snapshot};
use bmcp_proto::{
    BatchArgs, BatchStep, Blob, ExecArgs, FailKind, Failure, FileAction, MAX_BATCH_STEPS, Op, Reply,
};
use pyo3::prelude::*;
use serde_json::{Value, json};

/// Characters of each step's text kept in the summary (the structured
/// results carry it in full).
const STEP_TEXT_LIMIT: usize = 4000;

struct Planned<'a> {
    index: usize,
    step: &'a BatchStep,
    op: Op,
}

impl Planned<'_> {
    fn tag(&self) -> String {
        tag(self.index, self.step)
    }
}

fn tag(index: usize, step: &BatchStep) -> String {
    match &step.id {
        Some(id) => format!("[{index}] {} ({id})", step.op),
        None => format!("[{index}] {}", step.op),
    }
}

/// How a failure reads, matching the prefixes the server puts on errors.
fn failure_text(f: &Failure) -> String {
    match f.kind {
        FailKind::Python => f.message.clone(),
        FailKind::Denied => format!("Denied: {}", f.message),
        FailKind::Invalid => format!("Invalid arguments: {}", f.message),
        FailKind::Cancelled => format!("Cancelled: {}", f.message),
        FailKind::Internal => format!("Internal error: {}", f.message),
    }
}

/// Results of the steps that ran, as structured data and as text.
#[derive(Default)]
struct Results {
    json: Vec<Value>,
    text: String,
    blobs: Vec<Blob>,
}

impl Results {
    fn push(&mut self, p: &Planned<'_>, outcome: Result<Reply, &Failure>) {
        let (ok, text, data) = match outcome {
            Ok(reply) => {
                for mut blob in reply.blobs {
                    blob.name = format!("{}_{}", p.index, blob.name);
                    self.blobs.push(blob);
                }
                (true, reply.text.trim().to_string(), reply.data)
            }
            Err(f) => (false, failure_text(f).trim().to_string(), None),
        };
        self.text.push_str(&format!(
            "{}: {}\n",
            p.tag(),
            if ok { "ok" } else { "FAILED" }
        ));
        for line in exec::clip(&text, STEP_TEXT_LIMIT).lines() {
            self.text.push_str(&format!("  {line}\n"));
        }
        self.json.push(json!({
            "index": p.index,
            "id": p.step.id,
            "op": p.step.op,
            "ok": ok,
            "text": text,
            "data": data,
        }));
    }

    fn reply(self, header: String, a: &BatchArgs, revisions: (u64, u64), committed: bool) -> Reply {
        Reply {
            text: format!("{header}\n{}", self.text),
            data: Some(json!({
                "revision_before": revisions.0,
                "revision_after": revisions.1,
                "dry_run": a.dry_run,
                "atomic": a.atomic,
                "committed": committed,
                "results": self.json,
            })),
            blobs: self.blobs,
        }
    }
}

pub fn run(py: Python<'_>, job: &Job, a: &BatchArgs) -> OpResult {
    let revision = runtime::revision();
    if let Some(expected) = a.expected_revision
        && expected != revision
    {
        return Err(invalid(format!(
            "revision conflict: expected {expected}, current {revision}. The scene changed since the batch was planned: read it again (scene and file show the revision) and resubmit. Nothing was run."
        )));
    }
    if a.steps.is_empty() {
        return Err(invalid("a batch needs at least one step"));
    }
    if a.steps.len() > MAX_BATCH_STEPS {
        return Err(invalid(format!(
            "a batch holds at most {MAX_BATCH_STEPS} steps, this one has {}",
            a.steps.len()
        )));
    }

    for (i, s) in a.steps.iter().enumerate() {
        if is_gate(s) && (!a.atomic || i + 1 != a.steps.len()) {
            return Err(invalid(
                "Verification must be the final step of an atomic batch",
            ));
        }
    }
    let mut planned = Vec::with_capacity(a.steps.len());
    let mut problems = Vec::new();
    let mut denied = false;
    for (index, step) in a.steps.iter().enumerate() {
        match plan(py, job, a, step) {
            Ok(op) => planned.push(Planned { index, step, op }),
            Err(f) => {
                denied |= f.kind == FailKind::Denied;
                problems.push(format!("{}: {}", tag(index, step), f.message));
            }
        }
    }
    if !problems.is_empty() {
        return Err(Failure::new(
            if denied {
                FailKind::Denied
            } else {
                FailKind::Invalid
            },
            format!(
                "{} of {} step(s) cannot run, so none did:\n{}",
                problems.len(),
                a.steps.len(),
                problems.join("\n")
            ),
        )
        .into());
    }

    if a.dry_run {
        Ok(dry_run(a, &planned, revision))
    } else if a.atomic {
        atomic(py, job, a, &planned, revision)
    } else {
        sequential(py, job, a, &planned, revision)
    }
}

/// Parses a step and refuses what it could not do, without running it.
fn plan(py: Python<'_>, job: &Job, a: &BatchArgs, step: &BatchStep) -> Result<Op, Failure> {
    let op = step
        .to_op()
        .map_err(|m| Failure::new(FailKind::Invalid, m))?;
    let repair = repair_for(step, &op).map_err(|e| Failure::new(FailKind::Invalid, e))?;
    if job.conn.read_only && (op.mutates() || repair.is_some()) {
        return Err(Failure::new(
            FailKind::Denied,
            "it modifies the scene and the server is in read-only mode.",
        ));
    }
    match &op {
        Op::Exec(e) => exec::precheck(py, job, e).map_err(|err| err.into_failure(py))?,
        Op::File(f) if a.atomic && matches!(f.action, FileAction::Open | FileAction::New) => {
            return Err(Failure::new(
                FailKind::Invalid,
                "opening or starting a file replaces the undo history, so it cannot be part of an atomic batch. Use atomic=false or a call of its own.",
            ));
        }
        _ => {}
    }
    Ok(op)
}

fn dry_run(a: &BatchArgs, planned: &[Planned<'_>], revision: u64) -> Reply {
    let mut text = format!(
        "Dry run: all {} step(s) are valid and allowed. Nothing ran (revision {revision}).\n",
        planned.len()
    );
    let mut results = Vec::with_capacity(planned.len());
    for p in planned {
        let what = if p.op.mutates() || p.step.args.contains_key("repair") {
            "valid, changes the scene"
        } else {
            "valid, reads only"
        };
        text.push_str(&format!("{}: {what}\n", p.tag()));
        results.push(json!({
            "index": p.index,
            "id": p.step.id,
            "op": p.step.op,
            "ok": true,
            "text": what,
            "data": null,
        }));
    }
    Reply {
        text,
        data: Some(json!({
            "revision_before": revision,
            "revision_after": revision,
            "dry_run": true,
            "atomic": a.atomic,
            "committed": false,
            "results": results,
        })),
        blobs: Vec::new(),
    }
}

/// A step inside an atomic batch: its body only, since the batch owns the
/// undo step and the rollback.
fn run_nested(py: Python<'_>, job: &Job, op: &Op) -> OpResult {
    match op {
        // read_only makes exec skip its own undo step, rollback and diff;
        // it does not limit what the script may do.
        Op::Exec(e) => exec::run(
            py,
            job,
            &ExecArgs {
                read_only: true,
                ..e.clone()
            },
        ),
        op => run_body(py, job, op),
    }
}

fn atomic(
    py: Python<'_>,
    job: &Job,
    a: &BatchArgs,
    planned: &[Planned<'_>],
    revision_before: u64,
) -> OpResult {
    let before = snapshot::take(py)?;
    let ov = ctx::enter(py)?;
    if planned
        .iter()
        .any(|p| p.op.mutates() || p.step.args.contains_key("repair"))
    {
        ctx::ensure_baseline(py);
    }
    let mut results = Results::default();
    let mut failed: Option<(&Planned<'_>, Failure)> = None;
    let mut ran_change = false;
    for p in planned {
        if runtime::cancelled() {
            failed = Some((p, Failure::new(FailKind::Cancelled, "cancelled")));
            break;
        }
        ran_change |= p.op.mutates();
        match super::contain_panics(|| {
            if is_gate(p.step) {
                verify(py, job, p, &mut ran_change)
            } else {
                run_nested(py, job, &p.op)
            }
        }) {
            Ok(reply) => results.push(p, Ok(reply)),
            Err(e) => {
                failed = Some((p, e.into_failure(py)));
                break;
            }
        }
    }
    let rolled_back = match &failed {
        None => {
            if ran_change {
                runtime::scene_changed();
                let _ = bpy(py).and_then(|b| b.path("context.view_layer")?.call_method0("update"));
                ctx::undo_push(
                    py,
                    &format!("MCP: {}", a.label.as_deref().unwrap_or("batch")),
                );
            }
            false
        }
        Some(_) => {
            // An interrupt that arrived late must not land in the rollback.
            runtime::clear_interrupt(py);
            !ran_change || ctx::rollback(py)
        }
    };
    ov.exit();
    let after = snapshot::take(py)?;
    let diff = snapshot::diff(&before, &after);

    let Some((at, failure)) = failed else {
        let revision_after = runtime::revision();
        let header = if ran_change {
            format!(
                "Batch committed: {} step(s) as one undo step \"{}\", revision {revision_before} -> {revision_after}.",
                planned.len(),
                a.label.as_deref().unwrap_or("batch")
            )
        } else {
            format!(
                "Batch ran {} step(s) that only read; nothing changed (revision {revision_after}).",
                planned.len()
            )
        };
        let mut reply = results.reply(header, a, (revision_before, revision_after), true);
        if let Some(d) = diff {
            reply.text.push_str(&format!("changes:\n{d}\n"));
        }
        return Ok(reply);
    };

    let mut message = format!(
        "Batch step {} of {} failed: {}\n",
        at.tag(),
        planned.len(),
        failure.message.trim_end()
    );
    if !results.text.is_empty() {
        message.push_str(&format!("Steps that had run before it:\n{}", results.text));
    }
    match (rolled_back, diff) {
        (true, None) => message.push_str(&format!(
            "The whole batch was rolled back: no step is applied and the scene is unchanged (revision {}).",
            runtime::revision()
        )),
        (true, Some(d)) => {
            runtime::scene_changed();
            message.push_str(&format!(
                "The batch was rolled back, but these changes remain:\n{d}"
            ));
        }
        (false, d) => {
            runtime::scene_changed();
            message.push_str("Rollback was not possible: partial changes may remain.");
            if let Some(d) = d {
                message.push_str(&format!("\nchanges:\n{d}"));
            }
        }
    }
    Err(OpErr::Fail(Failure::new(failure.kind, message)))
}

fn sequential(
    py: Python<'_>,
    job: &Job,
    a: &BatchArgs,
    planned: &[Planned<'_>],
    revision_before: u64,
) -> OpResult {
    let mut results = Results::default();
    let mut failures = 0;
    let mut skipped = 0;
    let mut cancelled = false;
    for p in planned {
        if cancelled || runtime::cancelled() {
            cancelled = true;
            skipped += 1;
            results.push(p, Err(&Failure::new(FailKind::Cancelled, "not run")));
            continue;
        }
        match run_op(py, job, &p.op) {
            Ok(reply) => results.push(p, Ok(reply)),
            Err(e) => {
                let failure = e.into_failure(py);
                failures += 1;
                cancelled = failure.kind == FailKind::Cancelled;
                results.push(p, Err(&failure));
            }
        }
    }
    let revision_after = runtime::revision();
    let header = format!(
        "Batch ran {} step(s) one by one, each its own undo step: {} succeeded, {failures} failed{}. Revision {revision_before} -> {revision_after}.",
        planned.len(),
        planned.len() - failures - skipped,
        if skipped > 0 {
            format!(", {skipped} not run (cancelled)")
        } else {
            String::new()
        }
    );
    Ok(results.reply(
        header,
        a,
        (revision_before, revision_after),
        failures == 0 && !cancelled,
    ))
}
fn is_gate(step: &BatchStep) -> bool {
    matches!(step.op.as_str(), "verify_camera" | "verify_collision")
}

// Only one explicitly supplied local translation of a named subject is allowed.
fn repair_for(step: &BatchStep, op: &Op) -> Result<Option<Op>, String> {
    if !is_gate(step) {
        return Ok(None);
    }
    let (subjects, keys): (&[String], &[&str]) = match op {
        Op::CameraQa(a) => (
            &a.objects,
            &["camera", "start", "end", "step", "margin", "occluders"],
        ),
        Op::CollisionAdvanced(a) => (&a.objects, &["supports", "ground_z", "action", "tolerance"]),
        _ => return Err("Expected QA operation".into()),
    };
    if subjects.is_empty()
        || step
            .args
            .keys()
            .any(|k| k != "repair" && k != "objects" && !keys.contains(&k.as_str()))
    {
        return Err("Empty subjects or unknown verification field".into());
    }
    let Some(r) = step.args.get("repair") else {
        return Ok(None);
    };
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Move {
        object: String,
        location: [f64; 3],
    }
    let m: Move = serde_json::from_value(r.clone()).map_err(|e| e.to_string())?;
    if subjects.len() != 1 || subjects[0] != m.object || m.object.trim().is_empty() {
        return Err("Repair requires exactly one matching subject".into());
    }
    Ok(Some(Op::Set(bmcp_proto::SetArgs {
        target: format!("object:{}", m.object),
        values: serde_json::Map::from_iter([("location".into(), json!(m.location))]),
    })))
}

fn passed(op: &Op, d: &Value) -> bool {
    match op {
        Op::CameraQa(_) => d["pass"] == true,
        Op::CollisionAdvanced(a) => {
            [
                "floating_count",
                "over_tolerance",
                "depth_unavailable",
                "degenerate_skipped",
            ]
            .iter()
            .all(|k| d[*k] == 0)
                && (a.action != bmcp_proto::CollisionAction::Intersections
                    || d["surface_pairs"] == 0)
                && d["objects"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().all(|o| o["below_ground"] == false))
        }
        _ => false,
    }
}
fn verify(py: Python<'_>, job: &Job, p: &Planned<'_>, changed: &mut bool) -> OpResult {
    let check = || -> OpResult {
        bpy(py)?
            .path("context.view_layer")?
            .call_method0("update")?;
        run_nested(py, job, &p.op)
    };
    let mut reply = check()?;
    let mut repaired = false;
    if !reply.data.as_ref().is_some_and(|d| passed(&p.op, d)) {
        if let Some(repair) = repair_for(p.step, &p.op).map_err(invalid)? {
            if runtime::cancelled() {
                return Err(invalid("Cancelled before repair"));
            }
            *changed = true;
            run_nested(py, job, &repair)?;
            repaired = true;
            reply = check()?;
        }
        if !reply.data.as_ref().is_some_and(|d| passed(&p.op, d)) {
            return Err(invalid(format!(
                "Verification failed (repair attempted: {repaired}). {}",
                reply.text
            )));
        }
    }
    reply.text = format!("Verified. Repair applied: {repaired}.");
    reply.data = Some(json!({"verified":true,"repaired":repaired,"check":reply.data}));
    Ok(reply)
}
