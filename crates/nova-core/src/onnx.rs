use anyhow::{Context, Result, anyhow};
use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use parking_lot::Mutex;
use std::path::Path;

static SHARED: Mutex<Option<Environment>> = Mutex::new(None);

pub fn environment() -> Result<Environment> {
    let mut shared = SHARED.lock();
    if let Some(ready) = shared.as_ref() {
        return Ok(ready.clone());
    }
    let fresh = ort::init().with_name("nova").with_telemetry(false).build().context("the model runtime did not start")?;
    *shared = Some(fresh.clone());
    Ok(fresh)
}

pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 4))
}

pub fn open(model: &Path) -> Result<Session> {
    let problem = |e: String| anyhow!("cannot load {}: {e}", model.display());
    Session::builder(&environment()?)?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| problem(e.to_string()))?
        .with_intra_threads(threads())
        .map_err(|e| problem(e.to_string()))?
        .commit_from_file(model)
        .map_err(|e| problem(e.to_string()))
}
