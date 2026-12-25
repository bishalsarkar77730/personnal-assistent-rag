use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};

pub struct RemoteFile {
    pub path: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub struct Bundle {
    pub name: &'static str,
    pub dir: &'static str,
    pub files: &'static [RemoteFile],
}

impl Bundle {
    pub fn dir(&self, models: &Path) -> PathBuf {
        models.join(self.dir)
    }

    pub fn total(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    pub fn installed(&self, models: &Path) -> bool {
        self.files.iter().all(|f| std::fs::metadata(self.dir(models).join(f.path)).is_ok_and(|m| m.len() == f.size))
    }

    pub async fn install(&self, models: &Path, progress: impl Fn(u64)) -> Result<PathBuf> {
        let dir = self.dir(models);
        std::fs::create_dir_all(&dir)?;
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(30)).build()?;
        let mut done = 0;
        for f in self.files {
            let dest = dir.join(f.path);
            if !std::fs::metadata(&dest).is_ok_and(|m| m.len() == f.size) {
                let mut attempt = 0;
                loop {
                    attempt += 1;
                    match fetch(&http, f, &dest, |n| progress(done + n)).await {
                        Ok(()) => break,
                        Err(e) if attempt < 5 => {
                            tracing::warn!(file = f.path, attempt, error = %format!("{e:#}"), "download interrupted");
                            tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
                        }
                        Err(e) => return Err(e.context(format!("cannot download {}", self.name))),
                    }
                }
            }
            done += f.size;
            progress(done);
        }
        Ok(dir)
    }
}

async fn fetch(http: &reqwest::Client, f: &RemoteFile, dest: &Path, progress: impl Fn(u64)) -> Result<()> {
    let part = dest.with_extension("part");
    let mut have = std::fs::metadata(&part).map_or(0, |m| m.len());
    if have > f.size {
        std::fs::remove_file(&part)?;
        have = 0;
    }
    if have < f.size {
        let mut req = http.get(f.url);
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let resp = req.send().await?.error_for_status()?;
        let resumed = resp.status().as_u16() == 206;
        if !resumed {
            have = 0;
        }
        let mut out = std::fs::OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(&part)?;
        let mut body = resp.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk?;
            have += chunk.len() as u64;
            ensure!(have <= f.size, "{} is larger than expected", f.path);
            out.write_all(&chunk).context("disk write failed")?;
            progress(have);
        }
        out.sync_all()?;
        ensure!(have == f.size, "connection closed early");
    }
    let (p, want) = (part.clone(), f.sha256);
    let ok = tokio::task::spawn_blocking(move || sha256(&p).map(|h| h == want)).await??;
    if !ok {
        std::fs::remove_file(&part)?;
        bail!("{} failed its integrity check", f.path);
    }
    std::fs::rename(&part, dest)?;
    Ok(())
}

fn sha256(path: &Path) -> Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
