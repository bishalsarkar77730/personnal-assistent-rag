use super::text::{fold, tokenize, within_distance};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    Shell(&'static str),
    Url(&'static str),
    HomeFolder(&'static str),
    AppId(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub launch: Launch,
    pub process: Option<&'static str>,
}

impl App {
    pub fn running(name: &str) -> Self {
        Self { id: name.split_whitespace().collect::<Vec<_>>().join(" "), launch: Launch::AppId(String::new()), process: None }
    }
}

struct Builtin {
    id: &'static str,
    aliases: &'static str,
    launch: Launch,
    process: Option<&'static str>,
}

const fn app(id: &'static str, aliases: &'static str, launch: Launch, process: Option<&'static str>) -> Builtin {
    Builtin { id, aliases, launch, process }
}

pub const BROWSER: &str = "browser";
pub const MUSIC: &str = "youtube music";

use Launch::{HomeFolder, Shell, Url};

static BUILTINS: &[Builtin] = &[
    app("chrome", "google chrome|krom|gugal krom", Shell("chrome"), Some("chrome.exe")),
    app(BROWSER, "brauzar|web browser|default browser", Url("https://www.google.com"), None),
    app("firefox", "mozilla firefox|fayarfoks", Shell("firefox"), Some("firefox.exe")),
    app("edge", "microsoft edge|ej", Shell("msedge"), Some("msedge.exe")),
    app("whatsapp", "whats app|vatsap|vatsaip", Shell("whatsapp:"), Some("WhatsApp.exe")),
    app("telegram", "teligram", Shell("tg:"), Some("Telegram.exe")),
    app("discord", "diskord", Shell("discord:"), Some("Discord.exe")),
    app("spotify", "spotifai", Shell("spotify:"), Some("Spotify.exe")),
    app("youtube", "yutub|you tube", Url("https://www.youtube.com"), None),
    app("youtube music", "yt music|yutub myujik", Url("https://music.youtube.com"), None),
    app("youtube studio", "yt studio|yutub studio", Url("https://studio.youtube.com"), None),
    app("netflix", "netfliks", Url("https://www.netflix.com"), None),
    app("prime video", "amazon prime", Url("https://www.primevideo.com"), None),
    app("gmail", "jimel|google mail", Url("https://mail.google.com"), None),
    app("google", "gugal", Url("https://www.google.com"), None),
    app("google docs", "docs|gugal doks", Url("https://docs.google.com"), None),
    app("google drive", "drive|gugal draiv", Url("https://drive.google.com"), None),
    app("google meet", "meet|gugal mit", Url("https://meet.google.com"), None),
    app("google calendar", "calendar|kailendar", Url("https://calendar.google.com"), None),
    app("github", "git hub|githab", Url("https://github.com"), None),
    app("notepad", "notpaid|note pad", Shell("notepad"), Some("notepad.exe")),
    app("calculator", "calc|kailkuletar", Shell("calc"), Some("CalculatorApp.exe")),
    app("paint", "ms paint|pent", Shell("mspaint"), Some("mspaint.exe")),
    app("explorer", "file explorer|windows explorer|files|fail eksplorar", Shell("explorer"), None),
    app("task manager", "task mainejar", Shell("taskmgr"), Some("Taskmgr.exe")),
    app("settings", "setting|windows settings|setings", Shell("ms-settings:"), Some("SystemSettings.exe")),
    app("control panel", "kantrol painal", Shell("control"), None),
    app("terminal", "windows terminal|tarminal", Shell("wt"), Some("WindowsTerminal.exe")),
    app("cmd", "command prompt", Shell("cmd"), Some("cmd.exe")),
    app("powershell", "power shell", Shell("powershell"), Some("powershell.exe")),
    app("snipping tool", "", Shell("snippingtool"), Some("SnippingTool.exe")),
    app("camera", "kaimra", Shell("microsoft.windows.camera:"), Some("WindowsCamera.exe")),
    app("clock", "ghadi", Shell("ms-clock:"), None),
    app("photos", "", Shell("ms-photos:"), Some("Photos.exe")),
    app("store", "microsoft store|windows store", Shell("ms-windows-store:"), None),
    app("maps", "", Url("https://www.google.com/maps"), None),
    app("vscode", "vs code|visual studio code|vi es kod", Shell("vscode:"), Some("Code.exe")),
    app("word", "ms word|microsoft word|vard", Shell("winword"), Some("WINWORD.EXE")),
    app("excel", "ms excel|microsoft excel|eksel", Shell("excel"), Some("EXCEL.EXE")),
    app("powerpoint", "power point|ppt|microsoft powerpoint", Shell("powerpnt"), Some("POWERPNT.EXE")),
    app("outlook", "aautluk", Shell("outlook"), Some("OUTLOOK.EXE")),
    app("downloads", "download|daunlod", HomeFolder("Downloads"), None),
    app("documents", "document|dokyument", HomeFolder("Documents"), None),
    app("desktop", "deskatop", HomeFolder("Desktop"), None),
    app("pictures", "picture|pikchar", HomeFolder("Pictures"), None),
    app("videos", "video", HomeFolder("Videos"), None),
    app("music folder", "", HomeFolder("Music"), None),
];

struct Entry {
    key: String,
    words: Vec<String>,
    app: App,
    builtin: bool,
}

pub struct AppIndex {
    entries: Vec<Entry>,
}

impl Default for AppIndex {
    fn default() -> Self {
        Self::new(std::iter::empty())
    }
}

impl AppIndex {
    pub fn new(installed: impl IntoIterator<Item = (String, String)>) -> Self {
        let installed: Vec<(String, String)> = installed.into_iter().collect();
        let joined = |name: &str| tokenize(name).into_iter().map(|t| t.key).collect::<String>();
        let mut entries = Vec::new();
        for b in BUILTINS {
            let own = match b.launch {
                Launch::Url(_) => installed.iter().find(|(name, id)| !id.trim().is_empty() && joined(name) == joined(b.id)),
                _ => None,
            };
            let launch = own.map_or_else(|| b.launch.clone(), |(_, id)| Launch::AppId(id.clone()));
            let app = App { id: b.id.into(), launch, process: b.process };
            for alias in std::iter::once(b.id).chain(b.aliases.split('|').filter(|a| !a.is_empty())) {
                entries.push(Entry { key: fold(alias), words: Vec::new(), app: app.clone(), builtin: true });
            }
        }
        for (name, app_id) in installed {
            let words: Vec<String> = tokenize(&name).into_iter().map(|t| t.key).collect();
            let noise = ["uninstall", "readme", "help", "documentation"];
            if words.is_empty() || noise.iter().any(|n| name.to_lowercase().contains(n)) {
                continue;
            }
            entries.push(Entry {
                key: words.concat(),
                words,
                app: App { id: name, launch: Launch::AppId(app_id), process: None },
                builtin: false,
            });
        }
        Self { entries }
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for e in &self.entries {
            let folder = matches!(e.app.launch, Launch::HomeFolder(_));
            if !folder && e.app.id != BROWSER && !names.iter().any(|n| n.eq_ignore_ascii_case(&e.app.id)) {
                names.push(e.app.id.clone());
            }
        }
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    pub fn named(&self, id: &str) -> Option<&App> {
        self.entries.iter().find(|e| e.builtin && e.app.id == id).map(|e| &e.app)
    }

    pub fn exact(&self, key: &str) -> Option<&App> {
        self.entries.iter().find(|e| e.key == key).map(|e| &e.app)
    }

    pub fn resolve(&self, words: &[&str]) -> Option<&App> {
        let key = words.concat();
        if key.is_empty() {
            return None;
        }
        if let Some(e) = self.entries.iter().find(|e| e.key == key) {
            return Some(&e.app);
        }
        let slack = match key.chars().count() {
            0..=4 => 0,
            5..=8 => 1,
            _ => 2,
        };
        if slack > 0
            && let Some(e) =
                (1..=slack).find_map(|d| self.entries.iter().find(|e| e.key.chars().count() > 4 && within_distance(&key, &e.key, d)))
        {
            return Some(&e.app);
        }
        if key.len() >= 4 {
            return self
                .entries
                .iter()
                .filter(|e| !e.builtin && e.words.len() > words.len() && e.words.iter().zip(words).all(|(a, b)| a == b))
                .min_by_key(|e| e.key.len())
                .map(|e| &e.app);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(index: &'a AppIndex, name: &str) -> Option<&'a str> {
        let t = tokenize(name);
        let w: Vec<&str> = t.iter().map(|t| t.key.as_str()).collect();
        index.resolve(&w).map(|a| a.id.as_str())
    }

    #[test]
    fn exact_beats_fuzzy_and_substrings_do_not_match() {
        let i = AppIndex::default();
        assert_eq!(find(&i, "youtube music"), Some("youtube music"));
        assert_eq!(find(&i, "youtube"), Some("youtube"));
        assert_eq!(find(&i, "photosynthesis"), None);
        assert_eq!(find(&i, "a bank account"), None);
        assert_eq!(find(&i, "do"), None);
    }

    #[test]
    fn an_installed_app_is_used_instead_of_its_website() {
        let i = AppIndex::new([("YouTube Music".to_string(), "Chrome._crx_music".to_string()), ("Netflix".to_string(), " ".to_string())]);
        let launch = |said: &str| {
            let keys: Vec<String> = tokenize(said).into_iter().map(|t| t.key).collect();
            i.resolve(&keys.iter().map(String::as_str).collect::<Vec<_>>()).map(|a| a.launch.clone())
        };
        assert_eq!(launch("youtube music"), Some(Launch::AppId("Chrome._crx_music".into())));
        assert_eq!(launch("yt music"), Some(Launch::AppId("Chrome._crx_music".into())));
        assert_eq!(i.named(MUSIC).map(|a| a.launch.clone()), Some(Launch::AppId("Chrome._crx_music".into())));
        assert_eq!(launch("youtube"), Some(Launch::Url("https://www.youtube.com")));
        assert_eq!(launch("netflix"), Some(Launch::Url("https://www.netflix.com")));
        assert_eq!(AppIndex::default().named(MUSIC).map(|a| a.launch.clone()), Some(Launch::Url("https://music.youtube.com")));
    }

    #[test]
    fn installed_apps_resolve_by_leading_words() {
        let i = AppIndex::new([
            ("Visual Studio 2022".to_string(), "vs".to_string()),
            ("Uninstall Visual Studio".to_string(), "bad".to_string()),
            ("OBS Studio".to_string(), "obs".to_string()),
        ]);
        assert_eq!(find(&i, "visual studio"), Some("Visual Studio 2022"));
        assert_eq!(find(&i, "obs studio"), Some("OBS Studio"));
        assert_eq!(find(&i, "vs code"), Some("vscode"));
    }

    #[test]
    fn the_shell_is_never_closable() {
        let i = AppIndex::default();
        assert_eq!(i.resolve(&[&fold("explorer")]).and_then(|a| a.process), None);
    }
}
