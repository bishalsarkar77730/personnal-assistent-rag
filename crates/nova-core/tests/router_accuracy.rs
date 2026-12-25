#![allow(clippy::unwrap_used)]
use nova_core::embed::{Embedder, OnnxEmbedder};
use nova_core::router::{CLASSES, Router, argmax};

#[test]
fn trains_and_generalises() {
    let Ok(dir) = std::env::var("NOVA_EMBED_DIR") else {
        println!("NOVA_EMBED_DIR not set, skipped");
        return;
    };
    let e = OnnxEmbedder::load(dir.as_ref(), "test", "", "").unwrap();
    let t = std::time::Instant::now();
    let r = Router::train(&e, |p| {
        if p.epoch % 30 == 0 {
            println!("{p:?}");
        }
        true
    })
    .unwrap()
    .unwrap();
    println!("{} examples, held-back accuracy {:.1}%, {:?}", r.examples, r.accuracy * 100.0, t.elapsed());
    let unseen = [
        ("what's up buddy", "chat"),
        ("aap bahut ache ho", "chat"),
        ("मुझे तुमसे बात करनी है", "chat"),
        ("mujhe hasao", "chat"),
        ("open microsoft word", "system"),
        ("gaana band kar do", "system"),
        ("फोटो खींचो स्क्रीन की", "system"),
        ("start a countdown for 20 seconds", "system"),
        ("who discovered gravity", "knowledge"),
        ("chandigarh ka mausam", "knowledge"),
        ("आज सोने का भाव क्या है", "knowledge"),
        ("how many states are in india", "knowledge"),
    ];
    let ok = unseen
        .iter()
        .filter(|(q, want)| {
            let p = r.classify(&e.query(q).unwrap()).unwrap();
            let got = CLASSES[argmax(&p)];
            if got != *want {
                println!("  MISS {q}: {got} {p:?}");
            }
            got == *want
        })
        .count();
    println!("unseen {ok}/{}", unseen.len());
    assert!(ok >= 9);
}
