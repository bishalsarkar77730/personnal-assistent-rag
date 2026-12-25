use std::time::{Duration, Instant};

use parking_lot::Mutex;
use quick_xml::Reader;
use quick_xml::events::Event as XmlEvent;
use scraper::{Html, Selector};
use serde_json::{Value, json};
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

pub struct Web {
    http: reqwest::Client,
    refused_until: Mutex<Option<Instant>>,
}

const REFUSED_FOR: Duration = Duration::from_secs(1800);

const MAX_HITS: usize = 5;

impl Default for Web {
    fn default() -> Self {
        let http = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http, refused_until: Mutex::default() }
    }
}

impl Web {
    pub async fn search(&self, query: &str) -> Vec<Hit> {
        let pages = async {
            if self.refused_until.lock().is_some_and(|t| Instant::now() < t) {
                return Vec::new();
            }
            match self.duckduckgo(query).await {
                Ok(Some(hits)) => hits,
                Ok(None) => {
                    tracing::warn!("DuckDuckGo is refusing automatic searches from this connection");
                    *self.refused_until.lock() = Some(Instant::now() + REFUSED_FOR);
                    Vec::new()
                }
                Err(e) => {
                    tracing::warn!(error = %e.without_url(), "DuckDuckGo failed");
                    Vec::new()
                }
            }
        };
        let quiet = |name: &'static str, found: reqwest::Result<Vec<Hit>>| {
            found.unwrap_or_else(|e| {
                tracing::warn!(source = name, error = %e.without_url(), "search source failed");
                Vec::new()
            })
        };
        let (pages, news, facts) =
            tokio::join!(pages, async { quiet("news", self.news(query).await) }, async { quiet("Wikipedia", self.wikipedia(query).await) });
        let room = if pages.is_empty() { MAX_HITS } else { 2 };
        pages.into_iter().chain(news.into_iter().take(room)).chain(facts).collect()
    }

    async fn duckduckgo(&self, query: &str) -> reqwest::Result<Option<Vec<Hit>>> {
        let resp = self.http.post("https://html.duckduckgo.com/html/").form(&[("q", query)]).send().await?.error_for_status()?;
        if resp.status().as_u16() != 200 {
            return Ok(None);
        }
        Ok(Some(parse_duckduckgo(&resp.text().await?)))
    }

    async fn news(&self, query: &str) -> reqwest::Result<Vec<Hit>> {
        let language = if query.chars().any(crate::nlu::text::is_devanagari) { "hi" } else { "en" };
        let (locale, edition) = (format!("{language}-IN"), format!("IN:{language}"));
        let request = self.http.get("https://news.google.com/rss/search").query(&[
            ("q", query),
            ("hl", locale.as_str()),
            ("gl", "IN"),
            ("ceid", edition.as_str()),
        ]);
        Ok(parse_news(&request.send().await?.error_for_status()?.text().await?))
    }

    async fn wikipedia(&self, query: &str) -> reqwest::Result<Vec<Hit>> {
        let host = if query.chars().any(crate::nlu::text::is_devanagari) { "hi" } else { "en" };
        let v: Value = self
            .http
            .get(format!("https://{host}.wikipedia.org/w/api.php"))
            .query(&[
                ("action", "query"),
                ("generator", "search"),
                ("gsrsearch", query),
                ("gsrlimit", "3"),
                ("prop", "extracts|info"),
                ("exintro", "1"),
                ("explaintext", "1"),
                ("exchars", "600"),
                ("inprop", "url"),
                ("format", "json"),
                ("formatversion", "2"),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let mut pages: Vec<&Value> = v["query"]["pages"].as_array().into_iter().flatten().collect();
        pages.sort_by_key(|p| p["index"].as_i64());
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        Ok(pages.into_iter().map(|p| Hit { title: s(&p["title"]), url: s(&p["fullurl"]), snippet: s(&p["extract"]) }).collect())
    }

    pub async fn song_url(&self, query: &str) -> Option<String> {
        let body = json!({
            "context": {"client": {"clientName": "WEB_REMIX", "clientVersion": "1.20261201.01.00", "hl": "en"}},
            "query": query,
            "params": "EgWKAQIIAWoMEA4QChADEAQQCRAF",
        });
        let resp = self
            .http
            .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
            .header("Origin", "https://music.youtube.com")
            .json(&body)
            .send()
            .await
            .ok()?;
        let v: Value = resp.error_for_status().ok()?.json().await.ok()?;
        let id = first_video_id(&v)?;
        Some(format!("https://music.youtube.com/watch?v={id}"))
    }
}

fn first_video_id(v: &Value) -> Option<&str> {
    match v {
        Value::Object(m) => m
            .get("videoId")
            .and_then(Value::as_str)
            .filter(|id| id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .or_else(|| m.values().find_map(first_video_id)),
        Value::Array(a) => a.iter().find_map(first_video_id),
        _ => None,
    }
}

fn parse_news(feed: &str) -> Vec<Hit> {
    let mut reader = Reader::from_str(feed);
    let (mut hits, mut open) = (Vec::new(), Vec::<String>::new());
    let (mut title, mut link, mut date) = (String::new(), String::new(), String::new());
    while hits.len() < MAX_HITS {
        let text = match reader.read_event() {
            Ok(XmlEvent::Start(tag)) => {
                open.push(tag.name().as_ref().to_owned());
                continue;
            }
            Ok(XmlEvent::End(_)) => {
                if open.pop().as_deref() == Some("item") {
                    if !title.is_empty() && link.starts_with("https://") {
                        let snippet = format!("News, {}", date.trim());
                        hits.push(Hit { title: std::mem::take(&mut title), url: std::mem::take(&mut link), snippet });
                    }
                    (title, link, date) = Default::default();
                }
                continue;
            }
            Ok(XmlEvent::Text(text)) => text.to_string(),
            Ok(XmlEvent::CData(text)) => text.to_string(),
            Ok(XmlEvent::GeneralRef(name)) => match &name[..] {
                "amp" => "&".into(),
                "apos" | "#39" => "'".into(),
                "quot" | "#34" => "\"".into(),
                _ => " ".into(),
            },
            Ok(XmlEvent::Eof) | Err(_) => break,
            Ok(_) => continue,
        };
        if let [.., parent, field] = open.as_slice()
            && parent == "item"
        {
            match field.as_str() {
                "title" => title.push_str(&text),
                "link" => link.push_str(&text),
                "pubDate" => date.push_str(&text),
                _ => {}
            }
        }
    }
    hits
}

fn parse_duckduckgo(html: &str) -> Vec<Hit> {
    let sel = |s: &str| Selector::parse(s).expect("static selector");
    let (result, link, snippet) = (sel(".result:not(.result--ad)"), sel("a.result__a"), sel(".result__snippet"));
    let text = |e: scraper::ElementRef| e.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    Html::parse_document(html)
        .select(&result)
        .filter_map(|r| {
            let a = r.select(&link).next()?;
            Some(Hit {
                title: text(a),
                url: target_url(a.value().attr("href")?)?,
                snippet: r.select(&snippet).next().map(text).unwrap_or_default(),
            })
        })
        .take(MAX_HITS)
        .collect()
}

fn target_url(href: &str) -> Option<String> {
    let url = Url::parse("https://duckduckgo.com").ok()?.join(href).ok()?;
    if url.domain() == Some("duckduckgo.com") {
        let (_, inner) = url.query_pairs().find(|(k, _)| k == "uddg")?;
        return inner.starts_with("http").then(|| inner.into_owned());
    }
    matches!(url.scheme(), "http" | "https").then(|| url.into())
}

pub fn google_url(query: &str) -> String {
    with_query("https://www.google.com/search", "q", query)
}

pub fn youtube_search_url(query: &str) -> String {
    with_query("https://music.youtube.com/search", "q", query)
}

fn with_query(base: &str, key: &str, value: &str) -> String {
    Url::parse_with_params(base, [(key, value)]).map(String::from).unwrap_or_else(|_| base.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_link_styles_and_skips_ads() {
        let html = r##"
          <div class="result result--ad"><a class="result__a" href="https://ad.example/">Ad</a></div>
          <div class="result"><a class="result__a" href="https://a.example/x">A <b>one</b></a>
            <a class="result__snippet">first   <b>hit</b></a></div>
          <div class="result"><a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fb.example%2F%3Fq%3D1&rut=z">B</a></div>
          <div class="result"><a class="result__a" href="javascript:alert(1)">C</a></div>"##;
        let hits = parse_duckduckgo(html);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].title.as_str(), hits[0].snippet.as_str()), ("A one", "first hit"));
        assert_eq!(hits[1].url, "https://b.example/?q=1");
    }

    #[test]
    fn reads_a_news_feed() {
        let feed = r#"<?xml version="1.0"?><rss><channel><title>Feed</title><link>https://news.example/</link>
          <item><title>India &amp; Sri Lanka</title><link>https://news.example/1</link><pubDate>Fri, 25 Dec 2026</pubDate>
            <source url="https://x.example">X</source></item>
          <item><title>No link</title></item>
          <item><title>Second</title><link>https://news.example/2</link></item></channel></rss>"#;
        let hits = parse_news(feed);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].title.as_str(), hits[0].snippet.as_str()), ("India & Sri Lanka", "News, Fri, 25 Dec 2026"));
        assert_eq!(hits[1].url, "https://news.example/2");
        assert!(parse_news("<rss><item><title>x").is_empty());
    }

    #[test]
    fn queries_are_escaped() {
        assert_eq!(google_url("a&b=c d"), "https://www.google.com/search?q=a%26b%3Dc+d");
    }

    #[test]
    fn video_ids_are_validated() {
        let v = json!({"x": [{"videoId": "../../evil"}, {"y": {"videoId": "XPDec1vxj6s"}}]});
        assert_eq!(first_video_id(&v), Some("XPDec1vxj6s"));
    }
}
