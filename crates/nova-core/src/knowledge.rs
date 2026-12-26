use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::embed::{Embedder, dot};
use crate::nlu::text::{fold, tokenize};

pub const MEMORY_FILE: &str = "learned_memories.txt";
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const FREQUENT_TTL: Duration = Duration::from_secs(48 * 3600);

const CONFIDENT: f32 = 0.44;
const COVERAGE_WEIGHT: f32 = 0.15;
const CONFIDENT_COVERAGE: f32 = 0.60;

#[derive(Debug, Clone)]
struct Chunk {
    source: String,
    text: String,
    hash: String,
    terms: HashMap<String, u32>,
    len: f32,
    vector: Option<Vec<f32>>,
}

#[derive(Debug, Clone)]
pub struct Found {
    pub source: String,
    pub text: String,
    pub cosine: Option<f32>,
    pub coverage: f32,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Stats {
    pub files: usize,
    pub chunks: usize,
    pub embedded: usize,
    pub memories: usize,
}

pub struct Knowledge {
    dir: PathBuf,
    db: Connection,
    embedder: Option<Arc<dyn Embedder>>,
    chunks: Vec<Chunk>,
}

impl Knowledge {
    pub fn open(dir: &Path, db_path: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let db = open_db(db_path).or_else(|e| {
            tracing::warn!(error = %e, "index unusable, rebuilding");
            let aside = db_path.with_extension("corrupt");
            let _ = fs::remove_file(&aside);
            fs::rename(db_path, &aside).context("cannot set damaged index aside")?;
            open_db(db_path)
        })?;
        let mut k = Self { dir: dir.into(), db, embedder: None, chunks: Vec::new() };
        k.reindex()?;
        Ok(k)
    }

    pub fn set_embedder(&mut self, e: Arc<dyn Embedder>) -> Result<()> {
        self.embedder = Some(e);
        self.reindex()
    }

    pub fn clear_embedder(&mut self) -> Result<()> {
        self.embedder = None;
        self.db.execute("DELETE FROM vectors", [])?;
        self.reindex()
    }

    pub fn reindex(&mut self) -> Result<()> {
        let mut chunks = Vec::new();
        for path in self.files()? {
            let source = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let text = match read_text(&path) {
                Ok(t) => t,
                Err(e) => {
                    tracing::warn!(file = %source, error = %e, "skipped");
                    continue;
                }
            };
            for text in split(&source, &text) {
                let mut terms: HashMap<String, u32> = HashMap::new();
                let mut len = 0.0;
                for t in terms_of(&text) {
                    *terms.entry(t).or_default() += 1;
                    len += 1.0;
                }
                let hash = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
                chunks.push(Chunk { source: source.clone(), text, hash, terms, len, vector: None });
            }
        }
        if let Some(e) = self.embedder.clone() {
            self.fill_vectors(&mut chunks, e.as_ref())?;
        }
        self.chunks = chunks;
        Ok(())
    }

    fn fill_vectors(&mut self, chunks: &mut [Chunk], e: &dyn Embedder) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut get = tx.prepare("SELECT vector FROM vectors WHERE hash = ?1 AND model = ?2")?;
            for c in chunks.iter_mut() {
                let blob: Option<Vec<u8>> = get.query_row(params![c.hash, e.id()], |r| r.get(0)).ok();
                c.vector = blob.map(|b| b.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect());
            }
            let missing: Vec<usize> = (0..chunks.len()).filter(|i| chunks[*i].vector.is_none()).collect();
            let mut put = tx.prepare("INSERT OR REPLACE INTO vectors (hash, model, vector) VALUES (?1, ?2, ?3)")?;
            for batch in missing.chunks(16) {
                let texts: Vec<String> = batch.iter().map(|i| chunks[*i].text.clone()).collect();
                for (i, v) in batch.iter().zip(e.passages(&texts)?) {
                    let blob: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
                    put.execute(params![chunks[*i].hash, e.id(), blob])?;
                    chunks[*i].vector = Some(v);
                }
            }
            let live: HashSet<&str> = chunks.iter().map(|c| c.hash.as_str()).collect();
            let stored: Vec<String> =
                tx.prepare("SELECT DISTINCT hash FROM vectors")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            for h in stored.iter().filter(|h| !live.contains(h.as_str())) {
                tx.execute("DELETE FROM vectors WHERE hash = ?1", [h])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn files(&self) -> Result<Vec<PathBuf>> {
        let mut out: Vec<PathBuf> = fs::read_dir(&self.dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && supported(p) && !stale(p))
            .collect();
        out.sort();
        Ok(out)
    }

    pub fn search(&self, query: &str, k: usize) -> Vec<Found> {
        if self.chunks.is_empty() {
            return Vec::new();
        }
        let terms: Vec<String> = terms_of(query).collect::<HashSet<_>>().into_iter().collect();
        let n = self.chunks.len() as f32;
        let idf: Vec<f32> = terms
            .iter()
            .map(|t| {
                let df = self.chunks.iter().filter(|c| c.terms.contains_key(t)).count() as f32;
                ((n - df + 0.5) / (df + 0.5) + 1.0).ln()
            })
            .collect();
        let total_idf: f32 = idf.iter().sum();
        let avg = self.chunks.iter().map(|c| c.len).sum::<f32>() / n;
        let qv =
            self.embedder.as_ref().and_then(|e| e.query(query).inspect_err(|e| tracing::warn!(error = %e, "query embedding failed")).ok());

        let mut scored: Vec<(f32, Found)> = self
            .chunks
            .iter()
            .map(|c| {
                let (mut bm25, mut hit) = (0.0, 0.0);
                for (t, w) in terms.iter().zip(&idf) {
                    if let Some(tf) = c.terms.get(t) {
                        let tf = *tf as f32;
                        bm25 += w * tf * 2.2 / (tf + 1.2 * (0.25 + 0.75 * c.len / avg.max(1.0)));
                        hit += w;
                    }
                }
                let cosine = qv.as_ref().zip(c.vector.as_ref()).map(|(q, v)| dot(q, v));
                let coverage = if total_idf > 0.0 { hit / total_idf } else { 0.0 };
                (bm25, Found { source: c.source.clone(), text: c.text.clone(), cosine, coverage })
            })
            .collect();

        let ranks = |key: &dyn Fn(&(f32, Found)) -> f32| {
            let mut order: Vec<usize> = (0..scored.len()).filter(|i| key(&scored[*i]) > 0.0).collect();
            order.sort_by(|a, b| key(&scored[*b]).total_cmp(&key(&scored[*a])));
            let mut rank = vec![0.0f32; scored.len()];
            for (r, i) in order.into_iter().enumerate() {
                rank[i] = 1.0 / (10.0 + r as f32);
            }
            rank
        };
        let (lexical, dense) = (ranks(&|s| s.0), ranks(&|s| s.1.cosine.unwrap_or(0.0)));
        for (i, s) in scored.iter_mut().enumerate() {
            s.0 = lexical[i] + dense[i];
        }
        scored.retain(|s| s.0 > 0.0);
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored.into_iter().take(k).map(|s| s.1).collect()
    }

    pub fn is_confident(query: &str, found: &[Found]) -> bool {
        if tokenize(query).iter().any(|t| LIVE.contains(&t.key)) {
            return false;
        }
        found.iter().take(3).any(|f| match f.cosine {
            Some(c) => c + COVERAGE_WEIGHT * f.coverage >= CONFIDENT,
            None => f.coverage >= CONFIDENT_COVERAGE,
        })
    }

    pub fn remember(&mut self, fact: &str) -> Result<usize> {
        let fact = fact.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure!(!fact.is_empty(), "nothing to remember");
        let known = self.memories();
        if known.iter().any(|m| m.to_lowercase() == fact.to_lowercase()) {
            return Ok(known.len());
        }
        let stamp = chrono::Local::now().format("%d %B %Y, %I:%M %p");
        let path = self.dir.join(MEMORY_FILE);
        let mut f = fs::OpenOptions::new().create(true).append(true).open(&path).context("cannot open memory file")?;
        write!(f, "[Memory saved on {stamp}] {fact}\n\n")?;
        f.sync_all()?;
        self.reindex()?;
        Ok(self.memories().len())
    }

    pub fn forget_exact(&mut self, memory: &str) -> Result<bool> {
        let memory = memory.trim().to_lowercase();
        Ok(!self.drop_memories(|fact| fact == memory)?.is_empty())
    }

    pub fn forget(&mut self, about: &str) -> Result<Vec<String>> {
        let about = about.to_lowercase();
        let words: Vec<&str> = about.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 3).collect();
        ensure!(!words.is_empty(), "say what to forget");
        self.drop_memories(|fact| words.iter().all(|w| fact.contains(w)))
    }

    fn drop_memories(&mut self, unwanted: impl Fn(&str) -> bool) -> Result<Vec<String>> {
        let fact = |line: &str| line.trim().strip_prefix("[Memory")?.split_once(']').map(|(_, f)| f.trim().to_lowercase());
        let path = self.dir.join(MEMORY_FILE);
        let text = fs::read_to_string(&path).unwrap_or_default();
        let mut kept = String::new();
        let mut gone = Vec::new();
        for block in text.split("\n\n").map(str::trim).filter(|b| !b.is_empty()) {
            match fact(block) {
                Some(f) if unwanted(&f) => gone.extend(block.split_once(']').map(|(_, f)| f.trim().to_string())),
                _ => {
                    kept.push_str(block);
                    kept.push_str("\n\n");
                }
            }
        }
        if !gone.is_empty() {
            fs::write(&path, kept).context("cannot rewrite memory file")?;
            self.reindex()?;
        }
        Ok(gone)
    }

    pub fn memories(&self) -> Vec<String> {
        let text = fs::read_to_string(self.dir.join(MEMORY_FILE)).unwrap_or_default();
        text.lines()
            .filter_map(|l| l.trim().strip_prefix("[Memory")?.split_once(']').map(|(_, f)| f.trim().to_string()))
            .filter(|f| !f.is_empty())
            .collect()
    }

    pub fn import(&mut self, from: &Path) -> Result<usize> {
        let sources: Vec<PathBuf> = if from.is_dir() {
            fs::read_dir(from)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file() && supported(p)).collect()
        } else {
            ensure!(supported(from), "only .txt and .md files can be added");
            vec![from.to_path_buf()]
        };
        let mut n = 0;
        for src in sources {
            let name = src.file_name().context("file has no name")?.to_string_lossy().into_owned();
            if from.is_dir() && name.starts_with("web_") {
                continue;
            }
            let text = read_text(&src).with_context(|| format!("cannot import {name}"))?;
            if name == MEMORY_FILE {
                n += self.merge_memories(&text)?;
                continue;
            }
            let mut dest = self.dir.join(&name);
            let mut i = 2;
            while dest.exists() && fs::read_to_string(&dest).ok().as_deref() != Some(text.as_str()) {
                let stem = Path::new(&name).file_stem().unwrap_or_default().to_string_lossy();
                let ext = Path::new(&name).extension().unwrap_or_default().to_string_lossy();
                dest = self.dir.join(format!("{stem} ({i}).{ext}"));
                i += 1;
            }
            fs::write(&dest, text)?;
            n += 1;
        }
        self.reindex()?;
        Ok(n)
    }

    fn merge_memories(&self, text: &str) -> Result<usize> {
        let path = self.dir.join(MEMORY_FILE);
        let existing = fs::read_to_string(&path).unwrap_or_default();
        let have: HashSet<&str> = existing.lines().map(str::trim).collect();
        let new: Vec<&str> = text.lines().map(str::trim).filter(|l| l.starts_with("[Memory") && !have.contains(l)).collect();
        let mut f = fs::OpenOptions::new().create(true).append(true).open(&path)?;
        for l in &new {
            write!(f, "{l}\n\n")?;
        }
        f.sync_all()?;
        Ok(usize::from(!new.is_empty()))
    }

    pub fn stats(&self) -> Stats {
        Stats {
            files: self.chunks.iter().map(|c| c.source.as_str()).collect::<HashSet<_>>().len(),
            chunks: self.chunks.len(),
            embedded: self.chunks.iter().filter(|c| c.vector.is_some()).count(),
            memories: self.memories().len(),
        }
    }
}

fn open_db(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    let check: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    ensure!(check == "ok", "integrity check failed: {check}");
    db.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS vectors (
             hash TEXT NOT NULL, model TEXT NOT NULL, vector BLOB NOT NULL, PRIMARY KEY (hash, model));",
    )?;
    Ok(db)
}

fn supported(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt") || e.eq_ignore_ascii_case("md"))
}

fn stale(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    let age = fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    name.starts_with("freq_") && age.is_some_and(|a| a > FREQUENT_TTL)
}

fn read_text(p: &Path) -> Result<String> {
    ensure!(fs::metadata(p)?.len() <= MAX_FILE_BYTES, "file is larger than 5 MB");
    let bytes = fs::read(p)?;
    Ok(String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).into_owned())
}

static STOP: LazyLock<HashSet<String>> = LazyLock::new(|| {
    "a an the is are was were be been am do does did have has had i you he she it we they me my your his her its our their
     of in on at to for from by with and or not no if so as this that these those there here what which who whom when where why how
     can could will would should may about tell please sir jarvis
     hai hain he tha the thi ho hoon hua hui ka ki ke ko se me mein main mai mera meri mere aap aapka tum tumhara kya kaun kab kahan
     kaise kaisa kyun aur ya par pe bhi to na nahi yeh ye woh wo us is iska uska batao bata do karo kar kitna kitne hota sab kuch"
        .split_whitespace()
        .map(fold)
        .collect()
});

static LIVE: LazyLock<HashSet<String>> = LazyLock::new(|| {
    "mausam weather temperature taapmaan barish news khabar samachar headlines score price bhav rate stock share bitcoin
     today aaj abhi latest live current"
        .split_whitespace()
        .map(fold)
        .collect()
});

fn terms_of(text: &str) -> impl Iterator<Item = String> {
    tokenize(text).into_iter().map(|t| stem(&t.key)).filter(|t| !STOP.contains(t))
}

fn stem(w: &str) -> String {
    for suffix in ["ing", "es", "s"] {
        if let Some(s) = w.strip_suffix(suffix)
            && s.chars().count() >= 4
        {
            return s.to_string();
        }
    }
    w.to_string()
}

const CHUNK_WORDS: usize = 120;

fn split(source: &str, text: &str) -> Vec<String> {
    if source == MEMORY_FILE {
        return text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
    }
    let text = text.replace("\r\n", "\n");
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let words = |s: &str| s.split_whitespace().count();
    for para in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        if words(para) > CHUNK_WORDS {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            let w: Vec<&str> = para.split_whitespace().collect();
            let mut i = 0;
            while i < w.len() {
                out.push(w[i..(i + CHUNK_WORDS).min(w.len())].join(" "));
                if i + CHUNK_WORDS >= w.len() {
                    break;
                }
                i += CHUNK_WORDS - 25;
            }
        } else if cur.is_empty() {
            cur = para.to_string();
        } else if words(&cur) < 12 {
            cur.push('\n');
            cur.push_str(para);
        } else {
            out.push(std::mem::replace(&mut cur, para.to_string()));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let (k, db) = (d.path().join("knowledge"), d.path().join("index.db"));
        fs::create_dir_all(&k).unwrap();
        (d, k, db)
    }

    struct Fake(AtomicUsize);
    impl Embedder for Fake {
        fn id(&self) -> &str {
            "fake"
        }
        fn passages(&self, t: &[String]) -> Result<Vec<Vec<f32>>> {
            self.0.fetch_add(t.len(), Ordering::SeqCst);
            Ok(t.iter().map(|t| vec![t.len() as f32, 1.0]).collect())
        }
        fn query(&self, _: &str) -> Result<Vec<f32>> {
            Ok(vec![0.0, 0.0])
        }
    }

    #[test]
    fn remembers_across_restarts_and_scripts() {
        let (_d, k, db) = setup();
        let mut kn = Knowledge::open(&k, &db).unwrap();
        kn.remember("meri gaadi ek red Honda City hai").unwrap();
        assert_eq!(kn.remember("doctor appointment Monday 5 PM").unwrap(), 2);
        drop(kn);
        let kn = Knowledge::open(&k, &db).unwrap();
        assert_eq!(kn.memories()[0], "meri gaadi ek red Honda City hai");
        assert!(kn.search("मेरी गाड़ी होंडा", 1)[0].text.contains("Honda"));
    }

    #[test]
    fn unchanged_text_is_not_embedded_again() {
        let (_d, k, db) = setup();
        fs::write(k.join("a.txt"), "one two three").unwrap();
        let fake = Arc::new(Fake(AtomicUsize::new(0)));
        let mut kn = Knowledge::open(&k, &db).unwrap();
        kn.set_embedder(fake.clone()).unwrap();
        kn.reindex().unwrap();
        assert_eq!(fake.0.load(Ordering::SeqCst), 1);
        fs::write(k.join("a.txt"), "changed").unwrap();
        kn.reindex().unwrap();
        assert_eq!(fake.0.load(Ordering::SeqCst), 2);
        let n: i64 = kn.db.query_row("SELECT count(*) FROM vectors", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "the stale vector is gone");
    }

    #[test]
    fn deleted_files_leave_the_index() {
        let (_d, k, db) = setup();
        fs::write(k.join("a.txt"), "zebra crossing").unwrap();
        let mut kn = Knowledge::open(&k, &db).unwrap();
        assert_eq!(kn.search("zebra", 3).len(), 1);
        fs::remove_file(k.join("a.txt")).unwrap();
        kn.reindex().unwrap();
        assert!(kn.search("zebra", 3).is_empty());
    }

    #[test]
    fn a_lesson_is_saved_once_and_can_be_forgotten() {
        let (_d, k, db) = setup();
        let mut kn = Knowledge::open(&k, &db).unwrap();
        assert_eq!(kn.remember("Use the YouTube Music app, not the browser").unwrap(), 1);
        assert_eq!(kn.remember("use the youtube  music app, not the browser").unwrap(), 1);
        assert_eq!(kn.remember("my car is a red Honda City").unwrap(), 2);
        assert!(kn.forget("is").is_err());
        assert!(kn.forget("bicycle").unwrap().is_empty());
        assert_eq!(kn.forget("music browser").unwrap(), ["Use the YouTube Music app, not the browser"]);
        assert_eq!(kn.memories(), ["my car is a red Honda City"]);
        assert!(kn.search("youtube music app", 3).iter().all(|f| !f.text.contains("YouTube")));
    }

    #[test]
    fn damaged_index_is_rebuilt_without_losing_knowledge() {
        let (_d, k, db) = setup();
        Knowledge::open(&k, &db).unwrap().remember("the wifi password is hunter2").unwrap();
        fs::write(&db, b"this is not a database at all, not even close").unwrap();
        let _ = fs::remove_file(db.with_extension("db-wal"));
        let kn = Knowledge::open(&k, &db).unwrap();
        assert!(Knowledge::is_confident("wifi password", &kn.search("wifi password", 1)));
    }

    #[test]
    fn import_never_overwrites_and_skips_old_web_cache() {
        let (d, k, db) = setup();
        let src = d.path().join("old");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("notes.txt"), "new text").unwrap();
        fs::write(src.join("web_x.txt"), "junk").unwrap();
        fs::write(src.join(MEMORY_FILE), "[Memory saved on 1 May] car is red\n\n").unwrap();
        fs::write(k.join("notes.txt"), "existing text").unwrap();
        let mut kn = Knowledge::open(&k, &db).unwrap();
        assert_eq!(kn.import(&src).unwrap(), 2);
        kn.import(&src).unwrap();
        assert_eq!(fs::read_to_string(k.join("notes.txt")).unwrap(), "existing text");
        assert_eq!(fs::read_to_string(k.join("notes (2).txt")).unwrap(), "new text");
        assert_eq!(kn.memories(), ["car is red"]);
        assert!(!k.join("web_x.txt").exists() && !k.join("notes (3).txt").exists());
    }

    #[test]
    fn long_text_is_split_without_losing_words() {
        let text: String = (0..400).map(|i| format!("w{i} ")).collect();
        let parts = split("x.txt", &text);
        assert!(parts.iter().all(|p| p.split_whitespace().count() <= CHUNK_WORDS));
        for i in 0..400 {
            assert!(parts.iter().any(|p| p.split_whitespace().any(|w| w == format!("w{i}"))));
        }
    }
}
