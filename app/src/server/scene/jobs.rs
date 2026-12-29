//! At most one in-flight import and one bounded, short-lived result. The
//! cancellation gate and the transition to commit share a mutex.
use super::*;
use std::time::{Duration, Instant};

struct Job {
    id: String,
    phase: &'static str,
    cancel: bool,
    started: Instant,
    result: Option<Result<Value, String>>,
}
static JOB: Mutex<Option<Job>> = Mutex::new(None);

pub(super) fn begin(name: &str, a: &Value) -> Result<Value, String> {
    let op = match name {
        "model_preflight" => "model_preflight",
        "model_import" => "model_import",
        _ => return Err("Unsupported background job".into()),
    };
    let mut args = a.clone();
    if op == "model_import" && args.get("revision").is_none() {
        args["revision"] = json!(live::document());
    }
    let id = transfer::handle()?;
    let mut slot = JOB.lock().map_err(|_| "Import worker unavailable")?;
    if slot.as_ref().is_some_and(|j| j.result.is_none()) {
        return Err("Studio busy, retry shortly".into());
    }
    *slot = Some(Job {
        id: id.clone(),
        phase: "queued",
        cancel: false,
        started: Instant::now(),
        result: None,
    });
    let key = id.clone();
    if std::thread::Builder::new()
        .name("model-import".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(|| run(op, &args, Some(&key)))
                .unwrap_or_else(|_| Err("Invalid model geometry".into()));
            if let Ok(mut guard) = JOB.lock() {
                if let Some(job) = guard.as_mut().filter(|job| job.id == key) {
                    job.phase = if job.cancel {
                        "cancelled"
                    } else if result.is_ok() {
                        "finished"
                    } else {
                        "failed"
                    };
                    job.result = Some(if job.cancel {
                        Err("Import cancelled".into())
                    } else {
                        result
                    });
                }
            }
        })
        .is_err()
    {
        *slot = None;
        return Err("Cannot start import worker".into());
    }
    Ok(json!({"job_id":id,"phase":"queued","committed":false}))
}
pub(super) fn stage(key: Option<&str>, phase: &'static str) -> Result<(), String> {
    let Some(key) = key else { return Ok(()) };
    let mut slot = JOB.lock().map_err(|_| "Import worker unavailable")?;
    let job = slot
        .as_mut()
        .filter(|job| job.id == key)
        .ok_or("Unknown import job")?;
    if job.cancel {
        return Err("Import cancelled".into());
    }
    job.phase = phase;
    Ok(())
}
pub(super) fn status(a: &Value) -> Result<Value, String> {
    let mut slot = JOB.lock().map_err(|_| "Import worker unavailable")?;
    if slot
        .as_ref()
        .is_some_and(|j| j.result.is_some() && j.started.elapsed() > Duration::from_secs(900))
    {
        *slot = None;
    }
    let job = slot
        .as_mut()
        .filter(|job| job.id == a["job_id"])
        .ok_or("Unknown or expired import job")?;
    if a["cancel"] == true && job.phase != "commit" && job.result.is_none() {
        job.cancel = true;
    }
    let mut result = json!({"phase":job.phase,"job_id":job.id,"cancel_requested":job.cancel,"done":job.result.is_some()});
    match &job.result {
        Some(Ok(value)) => result["result"] = value.clone(),
        Some(Err(e)) => result["error"] = failure(e)["structuredContent"]["error"].take(),
        None => {}
    }
    Ok(result)
}
