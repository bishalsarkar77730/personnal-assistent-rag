use super::numbers::{numeral, word_number};
use super::text::Token;
use super::{
    ALL_THINGS, AUX, BRIGHT, CLOSE, DEVICE, Intent, LEVEL_GLUE, LOCK, LOWER, MUTE, POLITE, PowerAction, QUANTITY, RAISE, SHOT, STATUS_GLUE,
    STATUS_NOUN, VOLUME, Vocab, any, has, raw,
};

fn only(ts: &[Token], sets: &[&Vocab]) -> bool {
    ts.iter().all(|t| sets.iter().any(|s| has(s, t)))
}

enum Level {
    Up,
    Down,
    Set(u8),
}

fn level(text: &str, ts: &[Token], noun: &Vocab) -> Option<Level> {
    let is_level_word = |t: &Token| {
        is!(
            Some(t),
            "percent percentage pratishat parsent persent set rakho rakh keep par pe per at level tak full max maximum min minimum zero half aadha sabse"
        )
    };
    let value = |t: &Token| {
        if is!(Some(t), "full max maximum") {
            Some(100.0)
        } else if is!(Some(t), "min minimum") {
            Some(0.0)
        } else if is!(Some(t), "half aadha") {
            Some(50.0)
        } else if is!(Some(t), "do ek one a an") {
            None
        } else {
            numeral(text, t).or_else(|| word_number(raw(text, t), &t.key).map(|n| n as f64))
        }
    };
    let numbers: Vec<f64> = ts.iter().filter_map(value).collect();
    let known = |t: &Token| {
        has(noun, t)
            || has(&RAISE, t)
            || has(&LOWER, t)
            || has(&LEVEL_GLUE, t)
            || has(&AUX, t)
            || has(&DEVICE, t)
            || is_level_word(t)
            || value(t).is_some()
    };
    let relative = ts.iter().any(|t| is!(Some(t), "by se"));
    if !ts.iter().all(|t| known(t) || is!(Some(t), "by se")) {
        return None;
    }
    let (up, down) = (any(&RAISE, ts), any(&LOWER, ts));
    let absolute = ts.iter().any(|t| is!(Some(t), "to rakho rakh keep tak par pe per at set full max maximum min minimum half aadha"));
    match numbers.as_slice() {
        [n] if !relative && (absolute || !(up || down)) => (0.0..=100.0).contains(n).then(|| Level::Set(n.round() as u8)),
        [_] | [] if up && !down => Some(Level::Up),
        [_] | [] if down && !up => Some(Level::Down),
        _ => None,
    }
}

fn brightness(text: &str, ts: &[Token]) -> Option<Intent> {
    let screen = ts.iter().any(|t| is!(Some(t), "screen skrin display monitor"));
    let compared = |t: &Token| is!(Some(t), "brighter dimmer dim bright");
    if screen && ts.iter().any(compared) && ts.iter().all(|t| compared(t) || has(&DEVICE, t) || has(&LEVEL_GLUE, t) || has(&AUX, t)) {
        let up = ts.iter().any(|t| is!(Some(t), "brighter bright"));
        return Some(if up { Intent::BrightnessUp } else { Intent::BrightnessDown });
    }
    if !any(&BRIGHT, ts) {
        return None;
    }
    Some(match level(text, ts, &BRIGHT)? {
        Level::Up => Intent::BrightnessUp,
        Level::Down => Intent::BrightnessDown,
        Level::Set(n) => Intent::SetBrightness(n),
    })
}

fn volume(text: &str, ts: &[Token]) -> Option<Intent> {
    if !any(&VOLUME, ts) {
        return None;
    }
    if is!(ts.first(), "awaaz sound volume") && only(ts, &[&VOLUME, &CLOSE, &AUX]) && any(&CLOSE, ts) {
        return Some(Intent::Mute);
    }
    if any(&RAISE, ts) && only(ts, &[&VOLUME, &RAISE, &LEVEL_GLUE]) {
        return Some(Intent::VolumeUp);
    }
    if any(&LOWER, ts) && only(ts, &[&VOLUME, &LOWER, &LEVEL_GLUE]) {
        return Some(Intent::VolumeDown);
    }
    Some(match level(text, ts, &VOLUME)? {
        Level::Up => Intent::VolumeUp,
        Level::Down => Intent::VolumeDown,
        Level::Set(n) => Intent::SetVolume(n),
    })
}

fn power(ts: &[Token]) -> Option<Intent> {
    let pc = |t: &Token| {
        is!(
            Some(t),
            "pc computer kampyutar kanpyutar kampyuter kanpyuter laptop laiptop system sistam desktop workstation machine windows device"
        )
    };
    let has_pc = ts.iter().any(pc);
    let pair = |a: fn(Option<&Token>) -> bool, b: fn(Option<&Token>) -> bool| ts.windows(2).any(|w| a(w.first()) && b(w.get(1)));
    let one = |f: fn(Option<&Token>) -> bool| ts.iter().any(|t| f(Some(t)));
    let glue = |t: &Token| {
        is!(
            Some(t),
            "karo kar do de dena dijiye karna kardo the my mera mere meri apna ko please pls now abhi ab it to mode zara jara sir jarvis bhai lo"
        )
    };
    let verb = |t: &Token| {
        is!(
            Some(t),
            "shutdown shatdaun shatdown shut down daun restart ristart reboot ributt ribut sleep sula sulao hibernate turn switch power off of band put into in mein me men daal dalo daalo"
        )
    };
    if !ts.iter().all(|t| pc(t) || glue(t) || verb(t)) {
        return None;
    }
    let shut = one(|t| is!(t, "shutdown shatdaun shatdown")) || pair(|t| is!(t, "shut shat"), |t| is!(t, "down daun"));
    let off = one(|t| is!(t, "off")) || one(|t| is!(t, "band"));
    let restart = one(|t| is!(t, "restart ristart reboot ribut"));
    let sleep = one(|t| is!(t, "sleep sula sulao hibernate"));
    let bare = !ts.iter().any(|t| is!(Some(t), "it to the my put into in turn switch"));
    let action = match (shut || off, restart, sleep) {
        (true, false, false) if has_pc || shut && bare => PowerAction::Shutdown,
        (false, true, false) if has_pc || bare => PowerAction::Restart,
        (false, false, true) if has_pc || bare => PowerAction::Sleep,
        _ => return None,
    };
    Some(Intent::Power(action))
}

fn desktop(ts: &[Token]) -> Option<Intent> {
    let glue = |t: &Token| has(&AUX, t) || has(&POLITE, t) || is!(Some(t), "windows window vindo apps app go me karke");
    let minimise = |t: &Token| is!(Some(t), "minimize minimise minimaij minimaiz");
    let show = |t: &Token| is!(Some(t), "show dikhao dikha go");
    let desktop = |t: &Token| is!(Some(t), "desktop deskatop");
    let hides = ts.iter().any(minimise) && any(&ALL_THINGS, ts) && ts.iter().all(|t| minimise(t) || has(&ALL_THINGS, t) || glue(t));
    let shows = ts.iter().any(show) && ts.iter().any(desktop) && ts.iter().all(|t| show(t) || desktop(t) || glue(t));
    (hides || shows).then_some(Intent::ShowDesktop)
}

pub(super) fn controls(text: &str, ts: &[Token]) -> Option<Intent> {
    if let Some(i) = brightness(text, ts).or_else(|| volume(text, ts)) {
        return Some(i);
    }
    if any(&MUTE, ts) && only(ts, &[&MUTE, &VOLUME, &LEVEL_GLUE, &AUX, &DEVICE]) {
        return Some(Intent::Mute);
    }
    let spaced = ts.windows(2).any(|w| is!(w.first(), "screen skrin") && is!(w.get(1), "shot"));
    if (any(&SHOT, ts) || spaced) && ts.len() <= 6 {
        return Some(Intent::Screenshot);
    }
    if any(&LOCK, ts) && only(ts, &[&LOCK, &DEVICE, &AUX, &LEVEL_GLUE]) {
        return Some(Intent::Lock);
    }
    power(ts).or_else(|| desktop(ts))
}

pub(super) fn status(ts: &[Token]) -> Option<Intent> {
    let hardware = any(&STATUS_NOUN, ts) || ts.windows(2).any(|w| is!(w.first(), "disk") && is!(w.get(1), "space"));
    let about_pc = any(&DEVICE, ts) && ts.iter().any(|t| is!(Some(t), "status stetas health haal performance"));
    let closed = ts.iter().all(|t| has(&STATUS_NOUN, t) || has(&STATUS_GLUE, t) || has(&QUANTITY, t) || has(&DEVICE, t) || has(&POLITE, t));
    (closed && (about_pc || hardware && any(&QUANTITY, ts))).then_some(Intent::SystemStatus)
}
