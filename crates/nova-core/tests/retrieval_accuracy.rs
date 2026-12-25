#![allow(clippy::unwrap_used)]
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nova_core::embed::OnnxEmbedder;
use nova_core::knowledge::Knowledge;

const DEV: &str = include_str!("fixtures/retrieval_dev.tsv");
const HOLDOUT: &str = include_str!("fixtures/retrieval_holdout.tsv");

fn open(tmp: &Path) -> Knowledge {
    let mut k = Knowledge::open(&tmp.join("k"), &tmp.join("i.db")).unwrap();
    k.import(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kb")).unwrap();
    k
}

fn score(name: &str, k: &Knowledge, data: &str) -> (f32, f32) {
    let (mut top1, mut top3, mut answerable, mut decided, mut n) = (0, 0, 0, 0, 0);
    for line in data.lines() {
        let (q, want) = line.split_once('\t').unwrap();
        let found = k.search(q, 3);
        let known = want != "-";
        n += 1;
        let conf = Knowledge::is_confident(q, &found);
        decided += i32::from(conf == known);
        let cos = found.iter().filter_map(|f| f.cosine).fold(0.0f32, f32::max);
        let cov = found.iter().map(|f| f.coverage).fold(0.0f32, f32::max);
        let hit1 = found.first().is_some_and(|f| f.text.contains(want));
        let hit3 = found.iter().any(|f| f.text.contains(want));
        if known {
            answerable += 1;
            top1 += i32::from(hit1);
            top3 += i32::from(hit3);
        }
        println!(
            "  {} cos={cos:.3} cov={cov:.2} {}{} {q}",
            if known { "K" } else { "-" },
            if !known {
                " "
            } else if hit1 {
                "1"
            } else if hit3 {
                "3"
            } else {
                "X"
            },
            if conf == known { " " } else { "!" }
        );
    }
    let f = |a: i32, b: i32| a as f32 / b as f32;
    println!("{name}: top1 {top1}/{answerable} top3 {top3}/{answerable} decision {decided}/{n}");
    (f(top3, answerable), f(decided, n))
}

#[test]
fn keyword_fallback() {
    let tmp = tempfile::tempdir().unwrap();
    let k = open(tmp.path());
    let (top3, _) = score("bm25 dev", &k, DEV);
    assert!(top3 >= 0.5);
}

#[test]
fn hybrid() {
    let Ok(dir) = std::env::var("NOVA_EMBED_DIR") else {
        println!("NOVA_EMBED_DIR not set, skipped");
        return;
    };
    let e5 = dir.contains("e5");
    let (q, p) = if e5 { ("query: ", "passage: ") } else { ("", "") };
    let tmp = tempfile::tempdir().unwrap();
    let mut k = open(tmp.path());
    let t = std::time::Instant::now();
    k.set_embedder(Arc::new(OnnxEmbedder::load(Path::new(&dir), "test", q, p).unwrap())).unwrap();
    println!("load + index: {:?}", t.elapsed());
    let dev = score("hybrid dev", &k, DEV);
    let hold = score("hybrid holdout", &k, HOLDOUT);
    if std::env::var("NOVA_EXPLORE").is_err() {
        assert!(dev.0 >= 0.85 && dev.1 >= 0.85, "dev {dev:?}");
        assert!(hold.0 >= 0.85 && hold.1 >= 0.7, "holdout {hold:?}");
    }
}
