use nova_core::assistant::Assistant;
use nova_core::system::{self, MediaKey};
use nova_core::web::google_url;
use serde::Serialize;
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::window::WindowBuilder;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl};
use url::Url;

const BAR_HEIGHT: f64 = 52.0;
const HOME: &str = "https://www.google.com";
const ARGS: &str = "--autoplay-policy=no-user-gesture-required --disk-cache-size=104857600 --disable-features=msWebOOUI,msPdfOOUI";

#[derive(Clone, Serialize)]
struct Page {
    url: String,
    title: Option<String>,
    loading: bool,
}

fn allowed(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "about" | "blob" | "data")
}

pub fn open(app: &AppHandle, url: &str) {
    let Ok(url) = Url::parse(url) else { return };
    let handle = app.clone();
    let result = app.run_on_main_thread(move || {
        if let Err(e) = open_now(&handle, url) {
            tracing::error!(error = %e, "browser window failed");
        }
    });
    if let Err(e) = result {
        tracing::error!(error = %e, "main thread unavailable");
    }
}

fn open_now(app: &AppHandle, url: Url) -> tauri::Result<()> {
    if let (Some(window), Some(page)) = (app.get_window("browser"), app.get_webview("browser-page")) {
        page.navigate(url)?;
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    let window = WindowBuilder::new(app, "browser").title("Nova").inner_size(1100.0, 760.0).min_inner_size(360.0, 320.0).build()?;
    let bar = WebviewBuilder::new("browser-bar", WebviewUrl::App("browser-bar.html".into())).data_directory(crate::shell::web_folder(app));
    window.add_child(bar, LogicalPosition::new(0.0, 0.0), LogicalSize::new(1100.0, BAR_HEIGHT))?;

    let popup = app.clone();
    let page = WebviewBuilder::new("browser-page", WebviewUrl::External(url))
        .data_directory(app.state::<Assistant>().paths().browser())
        .additional_browser_args(ARGS)
        .on_navigation(allowed)
        .on_new_window(move |url, _| {
            if let Some(page) = popup.get_webview("browser-page").filter(|_| allowed(&url)) {
                let _ = page.navigate(url);
            }
            NewWindowResponse::Deny
        })
        .on_document_title_changed(|view, title| {
            let _ = view.window().set_title(&title);
            let url = view.url().map(String::from).unwrap_or_default();
            let _ = view.app_handle().emit_to("browser-bar", "browser", Page { url, title: Some(title), loading: false });
        })
        .on_page_load(|view, load| {
            let page = Page { url: load.url().to_string(), title: None, loading: load.event() == PageLoadEvent::Started };
            let _ = view.app_handle().emit_to("browser-bar", "browser", page);
        });
    window.add_child(page, LogicalPosition::new(0.0, BAR_HEIGHT), LogicalSize::new(1100.0, 760.0 - BAR_HEIGHT))?;
    layout(app);
    Ok(())
}

pub fn layout(app: &AppHandle) {
    let (Some(window), Some(bar), Some(page)) =
        (app.get_window("browser"), app.get_webview("browser-bar"), app.get_webview("browser-page"))
    else {
        return;
    };
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else { return };
    let size = size.to_logical::<f64>(scale);
    if size.width < 1.0 || size.height <= BAR_HEIGHT {
        return;
    }
    let _ = bar.set_size(LogicalSize::new(size.width, BAR_HEIGHT));
    let _ = page.set_position(LogicalPosition::new(0.0, BAR_HEIGHT));
    let _ = page.set_size(LogicalSize::new(size.width, size.height - BAR_HEIGHT));
}

#[tauri::command]
pub fn browser_nav(app: AppHandle, action: String) -> Result<(), String> {
    let page = app.get_webview("browser-page").ok_or("The browser is closed.")?;
    match action.as_str() {
        "back" => page.eval("history.back()"),
        "forward" => page.eval("history.forward()"),
        "reload" => page.reload(),
        "home" => page.navigate(Url::parse(HOME).map_err(|e| e.to_string())?),
        _ => return Err("Unknown action.".into()),
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn browser_go(app: AppHandle, text: String) -> Result<(), String> {
    let page = app.get_webview("browser-page").ok_or("The browser is closed.")?;
    page.navigate(address(&text)).map_err(|e| e.to_string())
}

fn address(text: &str) -> Url {
    let text = text.trim();
    let web = |s: &str| Url::parse(s).ok().filter(|u| matches!(u.scheme(), "http" | "https"));
    let looks_like_host =
        !text.contains(char::is_whitespace) && text.split('/').next().is_some_and(|h| h.contains('.') && !h.ends_with('.'));
    web(text)
        .or_else(|| looks_like_host.then(|| web(&format!("https://{text}"))).flatten())
        .or_else(|| web(&google_url(text)))
        .unwrap_or_else(|| Url::parse(HOME).expect("static url"))
}

#[tauri::command(async)]
pub fn media(key: String) -> Result<(), String> {
    let key = match key.as_str() {
        "play_pause" => MediaKey::PlayPause,
        "next" => MediaKey::Next,
        "previous" => MediaKey::Previous,
        _ => return Err("Unknown key.".into()),
    };
    system::media(key).map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn address_field_accepts_links_hosts_and_searches() {
        assert_eq!(address("https://a.in/x").as_str(), "https://a.in/x");
        assert_eq!(address("github.com/rust").as_str(), "https://github.com/rust");
        assert!(address("kaise ho 2.0").as_str().starts_with("https://www.google.com/search"));
        assert!(address("javascript:alert(1)").as_str().starts_with("https://www.google.com/search"));
        assert!(address("file:///c:/x").as_str().starts_with("https://www.google.com/search"));
    }
}
