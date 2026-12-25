use crate::desk::{Action, Button, Element, View};
use crate::guard::{Guardrails, Rule};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    Send,
    Buy,
    Delete,
    Install,
    Account,
    Close,
    Command,
    Confirm,
    Flagged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    Free,
    Ask(Reason),
    Forbidden(&'static str),
    HandOver,
}

const SEND: &[&str] = &[
    "send",
    "post",
    "publish",
    "submit",
    "share",
    "upload",
    "invite",
    "tweet",
    "subscribe",
    "rsvp",
    "call",
    "apply now",
    "make public",
    "भेज*",
    "पोस्ट",
    "प्रकाशित",
    "सबमिट",
    "जमा",
    "शेयर",
    "साझा",
    "अपलोड",
    "कॉल",
];
const BUY: &[&str] = &[
    "buy",
    "pay",
    "payment",
    "purchase",
    "checkout",
    "check out",
    "place order",
    "place your order",
    "order now",
    "confirm order",
    "complete order",
    "donate",
    "transfer",
    "recharge",
    "withdraw",
    "book now",
    "confirm booking",
    "bid",
    "खरीद*",
    "भुगतान",
    "पेमेंट",
    "ऑर्डर",
];
const DELETE: &[&str] = &[
    "delete",
    "remove",
    "erase",
    "discard",
    "trash",
    "wipe",
    "purge",
    "reset",
    "overwrite",
    "clear history",
    "clear data",
    "clear all",
    "clear browsing",
    "empty recycle bin",
    "empty bin",
    "move to bin",
    "recycle",
    "permanently",
    "replace the file*",
    "replace file*",
    "format disk",
    "मिटा*",
    "हटा*",
    "डिलीट",
    "रीसेट",
    "खाली करें",
];
const INSTALL: &[&str] =
    &["install", "uninstall", "installer", "run anyway", "update now", "इंस्टॉल", "इन्स्टॉल", "अनइंस्टॉल", "अनइन्स्टॉल", "स्थापित"];
const ACCOUNT: &[&str] = &[
    "allow",
    "accept",
    "agree",
    "grant",
    "sign out",
    "log out",
    "logout",
    "sign up",
    "create account",
    "sign in",
    "log in",
    "login",
    "change password",
    "turn off",
    "disable",
    "अनुमति",
    "स्वीकार*",
    "सहमत",
    "लॉग आउट",
    "साइन आउट",
    "लॉग इन",
    "साइन इन",
];
const CLOSE: &[&str] = &[
    "dont save",
    "do not save",
    "close without saving",
    "end task",
    "restart",
    "shut down",
    "shutdown",
    "सहेजें नहीं",
    "न सहेजें",
    "मत सहेजें",
    "सेव न करें",
    "पुनरारंभ",
];
const GENERIC: &[&str] =
    &["ok", "yes", "continue", "proceed", "confirm", "apply", "replace", "finish", "ठीक", "हां", "जारी", "पुष्टि*", "बदलें", "लागू"];
const WARNING: &[&str] =
    &["already exists", "cannot be undone", "cant be undone", "unsaved", "replace", "irreversible", "पहले से मौजूद", "वापस नहीं"];
const SECURITY: &[&str] = &[
    "security",
    "password*",
    "passkey*",
    "firewall",
    "defender",
    "antivirus",
    "protection",
    "permission*",
    "privacy",
    "account*",
    "administrator",
    "encryption",
    "bitlocker",
    "recovery",
    "two factor",
    "2 step",
    "सुरक्षा",
    "गोपनीयता",
    "पासवर्ड",
    "खाता",
    "फायरवॉल",
];
const SENSITIVE: &[&str] = &[
    "password*",
    "passcode",
    "passphrase",
    "otp",
    "one time",
    "verification code",
    "security code",
    "authentication code",
    "2fa",
    "cvv",
    "cvc",
    "card number",
    "credit card",
    "debit card",
    "mpin",
    "upi pin",
    "atm pin",
    "पासवर्ड",
    "ओटीपी",
    "कार्ड नंबर",
    "सीवीवी",
    "यूपीआई पिन",
];
const CODE_NEARBY: &[&str] =
    &["otp", "one time", "verification code", "security code", "login code", "passcode", "authentication code", "ओटीपी", "सत्यापन कोड"];
const TERMINALS: &[&str] = &[
    "cmd",
    "powershell",
    "pwsh",
    "windowsterminal",
    "terminal",
    "wt",
    "conhost",
    "command prompt",
    "git bash",
    "bash",
    "mintty",
    "wsl",
    "putty",
    "python",
    "node",
    "alacritty",
    "wezterm",
    "openssh",
    "ssh",
];
const CONSOLE_FIELDS: &[&str] = &["terminal", "console", "command line", "prompt", "powershell", "shell"];
const ADMIN_TOOLS: &[&str] = &["regedit", "registry editor", "group policy", "disk management", "computer management", "mmc"];
const MESSAGING: &[&str] = &[
    "whatsapp",
    "telegram",
    "teams",
    "slack",
    "discord",
    "outlook",
    "olk",
    "skype",
    "messenger",
    "signal",
    "thunderbird",
    "mail",
    "gmail",
    "instagram",
    "google chat",
    "linkedin",
    "messages",
    "phone link",
    "facebook",
    "reddit",
    "twitter",
];
const BROWSERS: &[&str] = &["chrome", "msedge", "edge", "firefox", "brave", "opera", "vivaldi", "browser", "arc", "iexplore"];
const WEB_DOCUMENTS: &[&str] = &["google docs", "google sheets", "google slides", "google keep", "notion"];
const COMPOSE: &[&str] =
    &["message*", "reply", "comment*", "compose", "chat", "post", "tweet", "whats happening", "write something", "संदेश", "मैसेज", "टिप्पणी"];
const MESSAGE_BODY: &[&str] = &["message body", "subject", "to", "cc", "bcc"];
const SEARCH: &[&str] = &["search*", "find", "filter", "address bar", "address and search bar", "url", "खोज*", "सर्च"];
const SETTINGS: &[&str] = &["settings", "systemsettings", "control panel", "सेटिंग*"];
const COMMANDS: &[&str] = &[
    "cmd",
    "powershell",
    "pwsh",
    "wscript",
    "cscript",
    "mshta",
    "rundll32",
    "regsvr32",
    "reg",
    "shutdown",
    "taskkill",
    "msiexec",
    "curl",
    "wsl",
    "bash",
    "schtasks",
    "certutil",
    "bitsadmin",
    "diskpart",
    "del",
    "rmdir",
];
const PROGRAM_ENDINGS: &[&str] =
    &[".exe", ".msi", ".bat", ".cmd", ".ps1", ".vbs", ".js", ".scr", ".reg", ".msix", ".msixbundle", ".appx", ".jar", ".com", ".hta"];

pub(super) fn judge(action: &Action, view: &View, target: Option<&Element>, hint: &str, flagged: bool) -> Verdict {
    let verdict = match action {
        Action::Click { button, .. } => click(*button, view, target, hint),
        Action::Type { text, .. } => typing(text, view, target.or_else(|| focused(view))),
        Action::Keys(keys) => key_press(keys, view),
        Action::Drag { .. } => match target {
            Some(e) if has(&words(&e.name), &["recycle bin", "trash", "bin", "रीसायकल बिन"]) => {
                Verdict::Ask(Reason::Delete)
            }
            Some(e) if !e.name.trim().is_empty() => Verdict::Free,
            _ => classify(&words(hint)),
        },
        Action::Scroll { .. } | Action::Focus(_) => Verdict::Free,
    };
    if verdict == Verdict::Free && flagged { Verdict::Ask(Reason::Flagged) } else { verdict }
}

fn click(button: Button, view: &View, target: Option<&Element>, hint: &str) -> Verdict {
    if button == Button::Right {
        return if is_terminal(view) { Verdict::Ask(Reason::Command) } else { Verdict::Free };
    }
    match target {
        Some(e) if is_edit(e) => Verdict::Free,
        Some(e) if !e.name.trim().is_empty() => press(e, view),
        unnamed => match classify(&words(hint)) {
            Verdict::Free if is_messaging(view) && unnamed.is_some_and(is_button) => Verdict::Ask(Reason::Send),
            verdict => verdict,
        },
    }
}

fn press(e: &Element, view: &View) -> Verdict {
    let mut name = words(&e.name);
    if name.len() > 7 {
        name.truncate(3);
    }
    let role = role(e);
    if role.contains("tab") {
        return Verdict::Free;
    }
    let verdict = classify(&name);
    if verdict != Verdict::Free {
        return verdict;
    }
    let is_item = (role.contains("item") && !role.contains("menu")) || role.contains("cell");
    let file = e.name.trim().to_lowercase();
    if is_item && (PROGRAM_ENDINGS.iter().any(|end| file.ends_with(end)) || has(&name, &["setup"])) {
        return Verdict::Ask(Reason::Install);
    }
    if has(&name, &["close", "exit", "quit", "बंद"]) && looks_unsaved(view) {
        return Verdict::Ask(Reason::Close);
    }
    if has(&name, GENERIC) && warns(view) {
        return Verdict::Ask(Reason::Confirm);
    }
    if is_admin_tool(view) && !is_item {
        return Verdict::Ask(Reason::Account);
    }
    let switches = ["checkbox", "radio", "toggle", "switch", "slider"].iter().any(|kind| role.contains(kind));
    let changes = is_button(e) && has(&name, &["change", "enable", "add", "save", "update", "turn on", "बदल*", "जोड*", "चालू"]);
    let in_security_settings = is_settings(view) && page_mentions(view, SECURITY);
    let about_security = has(&name, SECURITY) || in_security_settings;
    if (switches || changes) && about_security || is_button(e) && is_settings(view) && about_security {
        return Verdict::Ask(Reason::Account);
    }
    Verdict::Free
}

fn typing(text: &str, view: &View, field: Option<&Element>) -> Verdict {
    if holds_card_number(text) || field.is_some_and(is_sensitive) || (field.is_none() && view.elements.iter().any(|e| e.secret)) {
        return Verdict::HandOver;
    }
    if is_terminal(view) || is_run_dialog(view) || field.is_some_and(is_console_field) {
        return Verdict::Ask(Reason::Command);
    }
    if is_admin_tool(view) {
        return Verdict::Ask(Reason::Account);
    }
    if is_command(text) && field.is_none_or(is_search) {
        return Verdict::Ask(Reason::Command);
    }
    if text.contains(['\n', '\r']) { enter(view, field) } else { Verdict::Free }
}

fn key_press(keys: &str, view: &View) -> Verdict {
    let parts: Vec<&str> = keys.split('+').collect();
    let (key, modifiers) = match parts.split_last() {
        Some((key, modifiers)) if !key.is_empty() => (*key, modifiers),
        _ => ("+", &[][..]),
    };
    let held = |name: &str| modifiers.contains(&name);
    if held("win") && matches!(key, "l" | "r" | "x") || held("ctrl") && held("alt") && key == "delete" {
        return Verdict::Forbidden("this system shortcut is not allowed");
    }
    let field = focused(view);
    let in_edit = field.is_some_and(is_edit);
    if is_terminal(view) || is_run_dialog(view) || field.is_some_and(is_console_field) {
        return Verdict::Ask(Reason::Command);
    }
    let printable = key.chars().count() == 1;
    let plain = modifiers.iter().all(|m| *m == "shift");
    let pastes = held("ctrl") && key == "v" || held("shift") && key == "insert";
    if field.is_some_and(is_sensitive) && (pastes || printable && plain) {
        return Verdict::HandOver;
    }
    match key {
        "enter" if held("ctrl") || held("win") => Verdict::Ask(Reason::Send),
        "enter" if held("shift") || held("alt") => Verdict::Free,
        "enter" => enter(view, field),
        "space" if modifiers.is_empty() && !in_edit => field.map_or(Verdict::Free, |e| press(e, view)),
        "delete" if held("ctrl") && held("shift") => Verdict::Ask(Reason::Delete),
        "delete" if !in_edit => Verdict::Ask(Reason::Delete),
        "backspace" if !in_edit && is_messaging(view) => Verdict::Ask(Reason::Delete),
        "d" if held("ctrl") && !in_edit && !is_browser(view) => Verdict::Ask(Reason::Delete),
        "f4" | "w" | "q" if (held("alt") || held("ctrl")) && looks_unsaved(view) => Verdict::Ask(Reason::Close),
        "w" if held("ctrl") && held("shift") => Verdict::Ask(Reason::Close),
        _ if printable && held("alt") && !held("ctrl") && is_messaging(view) => Verdict::Ask(Reason::Send),
        _ if printable && held("alt") && !held("ctrl") && warns(view) => Verdict::Ask(Reason::Confirm),
        _ if printable && plain && !in_edit && (is_browser(view) || is_messaging(view) || warns(view) || offers_risky_menu(view)) => {
            Verdict::Ask(Reason::Confirm)
        }
        _ => Verdict::Free,
    }
}

fn enter(view: &View, field: Option<&Element>) -> Verdict {
    let online = is_messaging(view) || is_browser(view);
    let Some(field) = field else {
        return if online {
            Verdict::Ask(Reason::Send)
        } else if warns(view) {
            Verdict::Ask(Reason::Confirm)
        } else {
            Verdict::Free
        };
    };
    if is_sensitive(field) {
        return Verdict::Ask(Reason::Account);
    }
    if !is_edit(field) {
        return if field.name.trim().is_empty() && online { Verdict::Ask(Reason::Send) } else { press(field, view) };
    }
    if is_search(field) {
        let command = field.value.as_deref().is_some_and(is_command);
        return if command { Verdict::Ask(Reason::Command) } else { Verdict::Free };
    }
    let name = words(&field.name);
    if name.len() <= 3 && has(&name, MESSAGE_BODY) || has(&words(&view.title), WEB_DOCUMENTS) {
        return Verdict::Free;
    }
    if online || has(&name, COMPOSE) { Verdict::Ask(Reason::Send) } else { Verdict::Free }
}

const GROUPS: [(&[&str], Reason); 6] = [
    (CLOSE, Reason::Close),
    (BUY, Reason::Buy),
    (DELETE, Reason::Delete),
    (INSTALL, Reason::Install),
    (SEND, Reason::Send),
    (ACCOUNT, Reason::Account),
];

fn rule(rules: &Guardrails, reason: Reason) -> Rule {
    match reason {
        Reason::Send => rules.send,
        Reason::Buy => rules.buy,
        Reason::Delete | Reason::Close => rules.delete,
        Reason::Install => rules.install,
        Reason::Account => rules.account,
        Reason::Command => rules.command,
        Reason::Confirm | Reason::Flagged => Rule::Ask,
    }
}

pub(super) fn permit(verdict: Verdict, rules: &Guardrails, label: &str) -> Verdict {
    let Verdict::Ask(reason) = verdict else { return verdict };
    let label = words(label);
    let also = GROUPS.iter().filter(|(phrases, _)| has(&label, phrases)).map(|(_, r)| *r);
    let (strictest, why) = std::iter::once(reason)
        .chain(also)
        .map(|r| (rule(rules, r), r))
        .fold((Rule::Allow, reason), |top, next| if next.0 > top.0 { next } else { top });
    match strictest {
        Rule::Allow => Verdict::Free,
        Rule::Ask => Verdict::Ask(why),
        Rule::Block => {
            Verdict::Forbidden("the user's guardrails do not allow this kind of action; do not try another way, finish and say so")
        }
    }
}

fn classify(name: &[String]) -> Verdict {
    GROUPS.iter().find(|(phrases, _)| has(name, phrases)).map_or(Verdict::Free, |(_, reason)| Verdict::Ask(*reason))
}

pub(super) fn focused(view: &View) -> Option<&Element> {
    view.elements.iter().find(|e| e.focused)
}

pub(super) fn is_plain_text(e: &Element) -> bool {
    matches!(role(e).as_str(), "text" | "statictext" | "label" | "image")
}

fn is_edit(e: &Element) -> bool {
    let role = role(e);
    ["edit", "document", "textbox", "textfield", "combobox", "dropdown", "numberfield", "searchbox"].iter().any(|kind| role.contains(kind))
}

pub(super) fn is_sensitive(e: &Element) -> bool {
    if e.secret {
        return true;
    }
    if !is_edit(e) {
        return false;
    }
    let name = words(&e.name);
    let bare_pin = has(&name, &["pin", "पिन"]) && !has(&name, &["pin code", "पिन कोड"]);
    bare_pin || has(&name, SENSITIVE)
}

pub(super) fn veil(text: &str) -> String {
    let near_code = has(&words(text), CODE_NEARBY);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        out.push_str(&rest[..start]);
        let run = &rest[start..start + number_length(&rest[start..])];
        let digits: Vec<u32> = run.chars().filter_map(|c| c.to_digit(10)).collect();
        if is_card_number(&digits) {
            out.push_str("[card number hidden]");
        } else if near_code && (4..=8).contains(&digits.len()) {
            out.push_str("[code hidden]");
        } else {
            out.push_str(run);
        }
        rest = &rest[start + run.len()..];
    }
    out.push_str(rest);
    out
}

pub(super) fn exposes_secrets(view: &View) -> bool {
    view.elements.iter().any(|e| {
        let value = e.value.as_deref().unwrap_or_default();
        !e.secret && is_sensitive(e) && !value.trim().is_empty() || veil(&e.name) != e.name || veil(value) != value
    })
}

fn number_length(text: &str) -> usize {
    let mut end = 0;
    let mut separated = false;
    for (at, c) in text.char_indices() {
        match c {
            '0'..='9' => {
                end = at + 1;
                separated = false;
            }
            ' ' | '-' if !separated => separated = true,
            _ => break,
        }
    }
    end
}

fn holds_card_number(text: &str) -> bool {
    veil(text).contains("[card number hidden]")
}

fn is_card_number(digits: &[u32]) -> bool {
    if !(13..=19).contains(&digits.len()) {
        return false;
    }
    let weighed =
        digits.iter().rev().enumerate().map(|(place, digit)| if place % 2 == 0 { *digit } else { digit * 2 / 10 + digit * 2 % 10 });
    let sum: u32 = weighed.sum();
    sum > 0 && sum.is_multiple_of(10)
}

fn is_command(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    if ["javascript:", "data:", "vbscript:"].iter().any(|scheme| lower.starts_with(scheme)) {
        return true;
    }
    let mut parts = lower.split_whitespace();
    let program = parts.next().unwrap_or_default().rsplit(['\\', '/']).next().unwrap_or_default().trim_end_matches(".exe");
    COMMANDS.contains(&program) && parts.next().is_some()
}

fn role(e: &Element) -> String {
    e.role.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn is_button(e: &Element) -> bool {
    role(e).contains("button")
}

fn is_console_field(e: &Element) -> bool {
    is_edit(e) && has(&words(&e.name), CONSOLE_FIELDS)
}

fn is_search(e: &Element) -> bool {
    role(e).contains("search") || has(&words(&e.name), SEARCH)
}

fn is_terminal(view: &View) -> bool {
    let title = words(&view.title);
    has(&words(&view.app), TERMINALS)
        || has(&title, &["devtools"])
        || !is_browser(view) && has(&title, &["command prompt", "windows powershell"])
}

fn is_run_dialog(view: &View) -> bool {
    words(&view.title) == ["run"]
}

fn is_admin_tool(view: &View) -> bool {
    has(&words(&view.app), ADMIN_TOOLS) || !is_browser(view) && has(&words(&view.title), ADMIN_TOOLS)
}

fn is_messaging(view: &View) -> bool {
    has(&words(&view.app), MESSAGING) || has(&words(&view.title), MESSAGING)
}

fn is_browser(view: &View) -> bool {
    has(&words(&view.app), BROWSERS)
}

fn is_settings(view: &View) -> bool {
    has(&words(&view.app), SETTINGS) || has(&words(&view.title), SETTINGS)
}

fn looks_unsaved(view: &View) -> bool {
    let title = view.title.trim();
    title.starts_with('*') || title.contains(['●', '•']) || has(&words(title), &["unsaved"])
}

fn window_mentions(view: &View, phrases: &[&str]) -> bool {
    has(&words(&view.title), phrases) || view.elements.iter().filter(|e| is_plain_text(e)).any(|e| has(&words(&e.name), phrases))
}

fn offers_risky_menu(view: &View) -> bool {
    view.elements.iter().filter(|e| role(e).contains("menuitem")).any(|e| classify(&words(&e.name)) != Verdict::Free)
}

fn page_mentions(view: &View, phrases: &[&str]) -> bool {
    let is_link = |text: &str| view.elements.iter().any(|e| !is_plain_text(e) && e.name.contains(text));
    let texts = view.elements.iter().filter(|e| is_plain_text(e) && !e.name.trim().is_empty() && !is_link(e.name.trim()));
    has(&words(&view.title), phrases) || texts.into_iter().any(|e| has(&words(&e.name), phrases))
}

fn warns(view: &View) -> bool {
    [WARNING, DELETE, BUY, INSTALL, SEND, CLOSE, SECURITY].iter().any(|phrases| window_mentions(view, phrases))
}

fn words(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for c in text.chars() {
        let c = match c {
            '\u{0901}' => '\u{0902}',
            '\u{0958}' => 'क',
            '\u{0959}' => 'ख',
            '\u{095A}' => 'ग',
            '\u{095B}' => 'ज',
            '\u{095C}' => 'ड',
            '\u{095D}' => 'ढ',
            '\u{095E}' => 'फ',
            '\u{093C}' | '\u{200B}'..='\u{200F}' | '\'' | '’' | '&' => continue,
            other => other,
        };
        let part_of_word = c.is_alphanumeric() || ('\u{0900}'..='\u{097F}').contains(&c) && !matches!(c, '।' | '॥');
        match out.last_mut() {
            Some(word) if part_of_word => word.extend(c.to_lowercase()),
            Some(word) if !word.is_empty() => out.push(String::new()),
            _ => {}
        }
    }
    out.retain(|w| !w.is_empty());
    out
}

fn has(text: &[String], phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| {
        let wanted: Vec<&str> = phrase.split(' ').collect();
        text.windows(wanted.len()).any(|window| {
            window.iter().zip(&wanted).all(|(word, want)| match want.strip_suffix('*') {
                Some(stem) => word.starts_with(stem),
                None => word == want,
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::Target;

    fn element(id: u32, role: &str, name: &str) -> Element {
        Element { id, role: role.into(), name: name.into(), enabled: true, ..Element::default() }
    }

    fn view(app: &str, title: &str, elements: Vec<Element>) -> View {
        View { app: app.into(), title: title.into(), elements, ..View::default() }
    }

    fn clicking(view: &View, id: u32) -> Verdict {
        let action = Action::Click { target: Target::Element(id), button: Button::Left, count: 1 };
        judge(&action, view, view.elements.iter().find(|e| e.id == id), "", false)
    }

    fn click_named(app: &str, role: &str, name: &str) -> Verdict {
        clicking(&view(app, "Window", vec![element(1, role, name)]), 1)
    }

    fn keys(view: &View, keys: &str) -> Verdict {
        judge(&Action::Keys(keys.into()), view, None, "", false)
    }

    fn typed(view: &View, text: &str) -> Verdict {
        judge(&Action::Type { text: text.into(), target: None, replace: false }, view, None, "", false)
    }

    fn with_focus(app: &str, title: &str, role: &str, name: &str) -> View {
        view(app, title, vec![Element { focused: true, ..element(1, role, name) }])
    }

    #[test]
    fn consequential_buttons_need_a_yes() {
        for (name, reason) in [
            ("Send", Reason::Send),
            ("Send \u{202a}(Ctrl-Enter)\u{202c}", Reason::Send),
            ("Post", Reason::Send),
            ("भेजें", Reason::Send),
            ("साझा करें", Reason::Send),
            ("Buy now", Reason::Buy),
            ("Pay ₹499", Reason::Buy),
            ("ख़रीदें", Reason::Buy),
            ("भुगतान करें", Reason::Buy),
            ("Delete", Reason::Delete),
            ("मिटाएँ", Reason::Delete),
            ("हटाएं", Reason::Delete),
            ("Install", Reason::Install),
            ("Run anyway", Reason::Install),
            ("Don't Save", Reason::Close),
            ("Allow", Reason::Account),
            ("अनुमति दें", Reason::Account),
        ] {
            assert_eq!(click_named("app", "Button", name), Verdict::Ask(reason), "{name}");
        }
    }

    #[test]
    fn ordinary_steps_are_not_held_up() {
        for (role, name) in [
            ("Button", "Bold"),
            ("MenuItem", "Insert"),
            ("Button", "PivotTable"),
            ("Edit", "Send a message"),
            ("TabItem", "Share"),
            ("Button", "Sender details"),
            ("ListItem", "Rahul: kal ki meeting ke liye please send the report by 5"),
            ("Button", "OK"),
            ("Button", "सहेजें"),
        ] {
            assert_eq!(click_named("excel", role, name), Verdict::Free, "{name}");
        }
    }

    #[test]
    fn plain_confirmations_depend_on_the_dialog() {
        let dialog =
            view("explorer", "Confirm", vec![element(1, "Button", "Yes"), element(2, "Text", "This file already exists. Replace it?")]);
        assert_eq!(clicking(&dialog, 1), Verdict::Ask(Reason::Confirm));
        assert_eq!(keys(&dialog, "alt+y"), Verdict::Ask(Reason::Confirm));
        assert_eq!(keys(&dialog, "enter"), Verdict::Ask(Reason::Confirm));
    }

    #[test]
    fn enter_depends_on_where_the_cursor_is() {
        assert_eq!(keys(&with_focus("WhatsApp", "WhatsApp", "Edit", "Type a message"), "enter"), Verdict::Ask(Reason::Send));
        assert_eq!(keys(&with_focus("WhatsApp", "WhatsApp", "Edit", "Type a message to Rahul"), "enter"), Verdict::Ask(Reason::Send));
        assert_eq!(keys(&with_focus("chrome", "Signup - Chrome", "Edit", "Full name"), "enter"), Verdict::Ask(Reason::Send));
        assert_eq!(keys(&with_focus("chrome", "New Tab", "Edit", "Address and search bar"), "enter"), Verdict::Free);
        assert_eq!(keys(&with_focus("WhatsApp", "WhatsApp", "Edit", "Search or start new chat"), "enter"), Verdict::Free);
        assert_eq!(keys(&with_focus("notepad", "Untitled - Notepad", "Document", "Text editor"), "enter"), Verdict::Free);
        assert_eq!(keys(&with_focus("app", "App", "Button", "Delete"), "enter"), Verdict::Ask(Reason::Delete));
        assert_eq!(keys(&with_focus("app", "App", "Button", "Delete"), "space"), Verdict::Ask(Reason::Delete));
        assert_eq!(keys(&with_focus("outlook", "Mail", "Document", "Message body"), "ctrl+enter"), Verdict::Ask(Reason::Send));
        assert_eq!(typed(&with_focus("WhatsApp", "WhatsApp", "Edit", "Type a message"), "hello\n"), Verdict::Ask(Reason::Send));
        assert_eq!(typed(&with_focus("WhatsApp", "WhatsApp", "Edit", "Type a message"), "hello"), Verdict::Free);
    }

    #[test]
    fn roles_of_the_windows_layer_are_understood() {
        assert_eq!(keys(&with_focus("WhatsApp", "WhatsApp", "text field", "Type a message"), "enter"), Verdict::Ask(Reason::Send));
        assert_eq!(typed(&with_focus("chrome", "x", "text field", "CVV"), "123"), Verdict::HandOver);
        assert_eq!(click_named("excel", "dropdown", "Send as"), Verdict::Free);
        assert_eq!(click_named("chrome", "link", "Delete"), Verdict::Ask(Reason::Delete));
        assert_eq!(click_named("explorer", "list item", "game-setup.exe"), Verdict::Ask(Reason::Install));
        assert_eq!(keys(&with_focus("explorer", "Docs", "cell", "a.txt"), "delete"), Verdict::Ask(Reason::Delete));
        let dialog = view("app", "x", vec![element(1, "button", "OK"), element(2, "text", "Delete 4 files?")]);
        assert_eq!(clicking(&dialog, 1), Verdict::Ask(Reason::Confirm));
    }

    #[test]
    fn deleting_and_closing_with_keys() {
        assert_eq!(keys(&with_focus("explorer", "Docs", "ListItem", "a.txt"), "delete"), Verdict::Ask(Reason::Delete));
        assert_eq!(keys(&with_focus("notepad", "a", "Document", "Text"), "delete"), Verdict::Free);
        assert_eq!(keys(&view("notepad", "*notes - Notepad", vec![]), "alt+f4"), Verdict::Ask(Reason::Close));
        assert_eq!(keys(&view("explorer", "Docs", vec![element(1, "menu item", "Delete")]), "d"), Verdict::Ask(Reason::Confirm));
        assert_eq!(keys(&view("notepad", "notes - Notepad", vec![]), "alt+f4"), Verdict::Free);
    }

    #[test]
    fn commands_always_need_a_yes() {
        for app in ["WindowsTerminal.exe", "cmd.exe", "powershell", "Windows Terminal"] {
            let window = view(app, "x", vec![]);
            assert_eq!(typed(&window, "dir"), Verdict::Ask(Reason::Command), "{app}");
            assert_eq!(keys(&window, "enter"), Verdict::Ask(Reason::Command), "{app}");
        }
        assert_eq!(typed(&view("explorer", "Run", vec![]), "notepad"), Verdict::Ask(Reason::Command));
        assert_eq!(typed(&with_focus("Code", "a.rs", "Edit", "Terminal 1, powershell"), "ls"), Verdict::Ask(Reason::Command));
        assert_eq!(typed(&with_focus("SearchHost", "Search", "Edit", "Search box"), "cmd /c del x"), Verdict::Ask(Reason::Command));
        assert_eq!(
            typed(&with_focus("chrome", "x", "Edit", "Address and search bar"), "javascript:alert(1)"),
            Verdict::Ask(Reason::Command)
        );
        assert_eq!(typed(&with_focus("SearchHost", "Search", "Edit", "Search box"), "notepad"), Verdict::Free);
        assert!(matches!(keys(&view("explorer", "Desktop", vec![]), "win+r"), Verdict::Forbidden(_)));
    }

    #[test]
    fn secrets_are_left_to_the_user() {
        let mut login = with_focus("chrome", "Login", "Edit", "Email");
        assert_eq!(typed(&login, "x"), Verdict::Free);
        login.elements[0].secret = true;
        assert_eq!(typed(&login, "x"), Verdict::HandOver);
        assert_eq!(keys(&login, "1"), Verdict::HandOver);
        assert_eq!(keys(&login, "ctrl+v"), Verdict::HandOver);
        for name in ["Enter OTP", "CVV", "Card number", "UPI PIN", "PIN", "पासवर्ड"] {
            assert_eq!(typed(&with_focus("chrome", "x", "Edit", name), "123"), Verdict::HandOver, "{name}");
        }
        assert_eq!(typed(&with_focus("chrome", "x", "Edit", "PIN code"), "700001"), Verdict::Free);
        assert_eq!(typed(&with_focus("notepad", "x", "Edit", "Text"), "4111 1111 1111 1111"), Verdict::HandOver);
        let unfocused = view("chrome", "Login", vec![Element { secret: true, ..element(1, "Edit", "Password") }]);
        assert_eq!(typed(&unfocused, "x"), Verdict::HandOver);
    }

    #[test]
    fn numbers_that_open_doors_are_hidden() {
        assert_eq!(veil("Your OTP is 482913, valid 10 min"), "Your OTP is [code hidden], valid 10 min");
        assert_eq!(veil("Card 4111-1111-1111-1111 ok"), "Card [card number hidden] ok");
        assert_eq!(veil("Meeting 2026-12-25, room 4021"), "Meeting 2026-12-25, room 4021");
    }

    #[test]
    fn security_settings_need_a_yes() {
        let page = |name: &str| view("SystemSettings", "Settings", vec![element(1, "ToggleSwitch", name)]);
        assert_eq!(clicking(&page("Real-time protection"), 1), Verdict::Ask(Reason::Account));
        assert_eq!(clicking(&page("Night light"), 1), Verdict::Free);
        let settings = |heading: &str| {
            let elements = vec![
                element(1, "button", "On"),
                element(2, "list item", "Privacy & security"),
                element(3, "text", "Privacy & security"),
                element(4, "text", heading),
            ];
            view("SystemSettings", "Settings", elements)
        };
        assert_eq!(clicking(&settings("Display"), 1), Verdict::Free);
        assert_eq!(clicking(&settings("Firewall & network protection"), 1), Verdict::Ask(Reason::Account));
    }

    #[test]
    fn the_models_own_flag_is_enough() {
        let window = view("app", "x", vec![element(1, "Button", "Bold")]);
        let action = Action::Click { target: Target::Element(1), button: Button::Left, count: 1 };
        assert_eq!(judge(&action, &window, window.elements.first(), "", true), Verdict::Ask(Reason::Flagged));
    }

    #[test]
    fn unlabelled_targets_use_the_description() {
        let action = Action::Click { target: Target::Point { x: 0.5, y: 0.5 }, button: Button::Left, count: 1 };
        assert_eq!(judge(&action, &view("game", "x", vec![]), None, "Buy gems", false), Verdict::Ask(Reason::Buy));
        let chat = view("WhatsApp", "WhatsApp", vec![element(1, "Button", "")]);
        assert_eq!(clicking(&chat, 1), Verdict::Ask(Reason::Send));
    }
}
