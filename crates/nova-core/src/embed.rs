use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use fastembed::{InitOptionsUserDefined, Pooling, TextEmbedding, TokenizerFiles, UserDefinedEmbeddingModel};
use parking_lot::Mutex;

pub trait Embedder: Send + Sync {
    fn id(&self) -> &str;
    fn passages(&self, texts: &[String]) -> Result<Vec<Vec<f32>>>;
    fn query(&self, text: &str) -> Result<Vec<f32>>;
}

pub struct OnnxEmbedder {
    id: String,
    query_prefix: &'static str,
    passage_prefix: &'static str,
    model: Mutex<TextEmbedding>,
}

impl OnnxEmbedder {
    pub fn load(dir: &Path, id: &str, query_prefix: &'static str, passage_prefix: &'static str) -> Result<Self> {
        let read = |f: &str| std::fs::read(dir.join(f)).with_context(|| format!("cannot read {f}"));
        let model = UserDefinedEmbeddingModel::new(
            read("model.onnx")?,
            TokenizerFiles {
                tokenizer_file: read("tokenizer.json")?,
                config_file: read("config.json")?,
                special_tokens_map_file: read("special_tokens_map.json")?,
                tokenizer_config_file: read("tokenizer_config.json")?,
            },
        )
        .with_pooling(Pooling::Mean);
        let options = InitOptionsUserDefined::new()
            .with_environment(crate::onnx::environment()?)
            .with_max_length(512)
            .with_intra_threads(crate::onnx::threads());
        let model = TextEmbedding::try_new_from_user_defined(model, options).context("cannot load embedding model")?;
        Ok(Self { id: id.into(), query_prefix, passage_prefix, model: Mutex::new(model) })
    }

    fn run(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        let mut v = self.model.lock().embed(texts, Some(16)).context("embedding failed")?;
        v.iter_mut().for_each(|v| normalize(v));
        Ok(v)
    }
}

impl Embedder for OnnxEmbedder {
    fn id(&self) -> &str {
        &self.id
    }
    fn passages(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        self.run(texts.iter().map(|t| format!("{}{t}", self.passage_prefix)).collect())
    }
    fn query(&self, text: &str) -> Result<Vec<f32>> {
        self.run(vec![format!("{}{text}", self.query_prefix)])?.pop().context("no embedding returned")
    }
}

pub struct LazyEmbedder {
    id: String,
    dir: PathBuf,
    paused: AtomicBool,
    loaded: Mutex<Option<(OnnxEmbedder, Instant)>>,
}

impl LazyEmbedder {
    pub fn new(dir: PathBuf, id: &str) -> Self {
        Self { id: id.into(), dir, paused: AtomicBool::new(false), loaded: Mutex::new(None) }
    }

    pub fn pause(&self, on: bool) {
        self.paused.store(on, Ordering::SeqCst);
        if on {
            *self.loaded.lock() = None;
        }
    }

    pub fn unload_after(&self, idle: Duration) {
        if let Some(mut slot) = self.loaded.try_lock()
            && slot.as_ref().is_some_and(|(_, used)| used.elapsed() > idle)
        {
            *slot = None;
        }
    }

    fn with<T>(&self, run: impl FnOnce(&OnnxEmbedder) -> Result<T>) -> Result<T> {
        if self.paused.load(Ordering::SeqCst) {
            bail!("paused while a game is running");
        }
        let mut slot = self.loaded.lock();
        let entry = match slot.take() {
            Some((model, _)) => slot.insert((model, Instant::now())),
            None => slot.insert((OnnxEmbedder::load(&self.dir, &self.id, "", "")?, Instant::now())),
        };
        run(&entry.0)
    }
}

impl Embedder for LazyEmbedder {
    fn id(&self) -> &str {
        &self.id
    }
    fn passages(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        self.with(|m| m.passages(texts))
    }
    fn query(&self, text: &str) -> Result<Vec<f32>> {
        self.with(|m| m.query(text))
    }
}

pub fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
