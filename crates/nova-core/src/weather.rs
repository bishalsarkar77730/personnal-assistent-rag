use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::header::USER_AGENT;
use serde::Serialize;
use serde_json::Value;

use crate::lang::pick;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub place: String,
    pub temperature_c: f64,
    pub feels_like_c: f64,
    pub humidity: u8,
    pub wind_kmh: f64,
    pub description: &'static str,
    pub today_max_c: f64,
    pub today_min_c: f64,
    pub rain_chance: u8,
    pub tomorrow_max_c: f64,
    pub tomorrow_min_c: f64,
    pub tomorrow_rain_chance: u8,
}

#[derive(Debug, Clone, PartialEq)]
struct Spot {
    name: String,
    latitude: f64,
    longitude: f64,
    population: u64,
}

#[derive(Debug, Clone, PartialEq)]
enum Article {
    Located(Spot),
    EnglishName(String),
    Missing,
}

const TIMEOUT: Duration = Duration::from_secs(8);
const WELL_KNOWN_POPULATION: u64 = 100_000;
const GEOCODING_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
const CURRENT_FIELDS: &str = "temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code";
const DAILY_FIELDS: &str = "temperature_2m_max,temperature_2m_min,precipitation_probability_max";

pub async fn current(http: &reqwest::Client, place: &str) -> Result<Report> {
    let place = place.trim();
    if place.is_empty() {
        bail!("no place was given for the weather");
    }
    match tokio::time::timeout(TIMEOUT, look_up(http, place)).await {
        Ok(report) => report,
        Err(_) => bail!("the weather service did not answer in time"),
    }
}

async fn look_up(http: &reqwest::Client, place: &str) -> Result<Report> {
    let spot = locate(http, place).await?;
    let (latitude, longitude) = (spot.latitude.to_string(), spot.longitude.to_string());
    let request = http.get(FORECAST_URL).query(&[
        ("latitude", latitude.as_str()),
        ("longitude", longitude.as_str()),
        ("current", CURRENT_FIELDS),
        ("daily", DAILY_FIELDS),
        ("timezone", "auto"),
        ("forecast_days", "2"),
    ]);
    let forecast = fetch(request).await.context("the weather service is not available")?;
    parse_forecast(spot.name, &forecast).context("the weather service sent an incomplete forecast")
}

async fn locate(http: &reqwest::Client, place: &str) -> Result<Spot> {
    let mut name = everyday_name(place).unwrap_or(place).to_string();
    let mut language = if place.chars().any(is_devanagari) { "hi" } else { "en" };
    loop {
        let query = [("name", name.as_str()), ("count", "5"), ("language", language), ("format", "json")];
        let geocoded = fetch(http.get(GEOCODING_URL).query(&query)).await;
        let best = geocoded.as_ref().ok().and_then(|found| best_match(found, &name));
        if let Some(spot) = best.as_ref().filter(|s| s.population >= WELL_KNOWN_POPULATION) {
            return Ok(spot.clone());
        }
        let article = find_article(http, language, &name).await;
        match (&article, best) {
            (Ok(Article::Located(spot)), _) => return Ok(spot.clone()),
            (_, Some(spot)) => return Ok(spot),
            (Ok(Article::EnglishName(english)), None) if language == "hi" => {
                name = english.clone();
                language = "en";
            }
            _ => {
                geocoded.context("the weather service is not available")?;
                article.context("the place could not be looked up right now")?;
                bail!("no place called \"{place}\" was found");
            }
        }
    }
}

async fn find_article(http: &reqwest::Client, language: &str, place: &str) -> Result<Article> {
    let title = title_case(place);
    let request = http.get(format!("https://{language}.wikipedia.org/w/api.php")).header(USER_AGENT, "nova-assistant/1.0").query(&[
        ("action", "query"),
        ("titles", title.as_str()),
        ("prop", "coordinates|langlinks"),
        ("lllang", "en"),
        ("redirects", "1"),
        ("format", "json"),
        ("formatversion", "2"),
    ]);
    Ok(parse_article(&fetch(request).await?))
}

async fn fetch(request: reqwest::RequestBuilder) -> Result<Value> {
    let response = request.send().await.map_err(reqwest::Error::without_url)?;
    let response = response.error_for_status().map_err(reqwest::Error::without_url)?;
    Ok(response.json().await.map_err(reqwest::Error::without_url)?)
}

fn everyday_name(place: &str) -> Option<&'static str> {
    const SPOKEN: &[(&str, &[&str])] = &[
        ("Delhi", &["dilli", "dehli", "new dilli", "nayi dilli"]),
        ("Mumbai", &["bambai", "bombay", "mumbayi"]),
        ("Kolkata", &["kolkatta", "kalkatta", "calcutta", "kolkaataa", "kalkata"]),
        ("Bengaluru", &["banglore", "bangalor", "bengaluru", "bangluru"]),
        ("Chennai", &["chenai", "chennai", "madras"]),
        ("Hyderabad", &["haidarabad", "hyderabad", "haidraabaad"]),
        ("Pune", &["poona", "pune"]),
        ("Lucknow", &["lakhnau", "lakhnow", "lucknow"]),
        ("Varanasi", &["banaras", "benaras", "kashi"]),
        ("Prayagraj", &["allahabad", "ilahabad", "prayagraj"]),
        ("Patna", &["patna", "patana"]),
        ("Siliguri", &["siliguri", "siligudi"]),
    ];
    let said = place.trim().to_lowercase();
    SPOKEN.iter().find(|(_, names)| names.contains(&said.as_str())).map(|(name, _)| *name)
}

fn best_match(found: &Value, place: &str) -> Option<Spot> {
    let wanted = comparable(place.split(',').next()?);
    found["results"]
        .as_array()?
        .iter()
        .filter(|r| r["name"].as_str().is_some_and(|n| comparable(n) == wanted))
        .filter(|r| r["feature_code"].as_str().is_some_and(|c| ["PPL", "PCL", "ADM", "ISL"].iter().any(|kind| c.starts_with(kind))))
        .find_map(|r| {
            let name = r["name"].as_str()?;
            let name = match r["country"].as_str().filter(|country| *country != name) {
                Some(country) => format!("{name}, {country}"),
                None => name.to_string(),
            };
            Some(Spot {
                name,
                latitude: r["latitude"].as_f64()?,
                longitude: r["longitude"].as_f64()?,
                population: r["population"].as_u64().unwrap_or(0),
            })
        })
}

fn parse_article(found: &Value) -> Article {
    let page = &found["query"]["pages"][0];
    let earth = page["coordinates"].as_array().into_iter().flatten().find(|c| c["globe"].as_str() == Some("earth"));
    let located = earth.and_then(|c| {
        Some(Spot { name: page["title"].as_str()?.to_string(), latitude: c["lat"].as_f64()?, longitude: c["lon"].as_f64()?, population: 0 })
    });
    match (located, page["langlinks"][0]["title"].as_str()) {
        (Some(spot), _) => Article::Located(spot),
        (None, Some(english)) => Article::EnglishName(english.to_string()),
        (None, None) => Article::Missing,
    }
}

fn parse_forecast(place: String, forecast: &Value) -> Option<Report> {
    let (now, daily) = (&forecast["current"], &forecast["daily"]);
    let day = |field: &str, index: usize| daily[field][index].as_f64();
    let rain = |index: usize| day("precipitation_probability_max", index).and_then(percent);
    Some(Report {
        place,
        temperature_c: now["temperature_2m"].as_f64()?,
        feels_like_c: now["apparent_temperature"].as_f64()?,
        humidity: percent(now["relative_humidity_2m"].as_f64()?)?,
        wind_kmh: now["wind_speed_10m"].as_f64()?,
        description: describe(now["weather_code"].as_u64()?),
        today_max_c: day("temperature_2m_max", 0)?,
        today_min_c: day("temperature_2m_min", 0)?,
        rain_chance: rain(0)?,
        tomorrow_max_c: day("temperature_2m_max", 1)?,
        tomorrow_min_c: day("temperature_2m_min", 1)?,
        tomorrow_rain_chance: rain(1)?,
    })
}

fn percent(value: f64) -> Option<u8> {
    (0.0..=100.0).contains(&value).then(|| value.round() as u8)
}

fn is_devanagari(c: char) -> bool {
    ('\u{0900}'..='\u{097F}').contains(&c)
}

fn comparable(name: &str) -> String {
    name.chars().filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation()).flat_map(char::to_lowercase).collect()
}

fn title_case(place: &str) -> String {
    let capitalised = |word: &str| {
        let mut letters = word.chars();
        letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default()
    };
    place.split_whitespace().map(capitalised).collect::<Vec<_>>().join(" ")
}

fn describe(code: u64) -> &'static str {
    match code {
        0 => pick("आसमान साफ़", "aasman saaf", "clear sky"),
        1 => pick("ज़्यादातर साफ़", "zyadatar saaf", "mostly clear"),
        2 => pick("थोड़े बादल", "thode baadal", "partly cloudy"),
        3 => pick("बादल छाए हैं", "baadal chhaye hain", "overcast"),
        45 => pick("कोहरा", "kohra", "fog"),
        48 => pick("जमा देने वाला कोहरा", "jama dene wala kohra", "freezing fog"),
        51 => pick("हल्की फुहार", "halki fuhaar", "light drizzle"),
        53 => pick("फुहार", "fuhaar", "drizzle"),
        55 => pick("तेज़ फुहार", "tez fuhaar", "heavy drizzle"),
        56 | 57 => pick("बर्फीली फुहार", "barfeeli fuhaar", "freezing drizzle"),
        61 => pick("हल्की बारिश", "halki baarish", "light rain"),
        63 => pick("बारिश", "baarish", "rain"),
        65 => pick("तेज़ बारिश", "tez baarish", "heavy rain"),
        66 | 67 => pick("बर्फीली बारिश", "barfeeli baarish", "freezing rain"),
        71 => pick("हल्की बर्फ़", "halki barf", "light snow"),
        73 => pick("बर्फ़बारी", "barfbaari", "snow"),
        75 => pick("भारी बर्फ़बारी", "bhaari barfbaari", "heavy snow"),
        77 => pick("बर्फ़ के कण", "barf ke kan", "snow grains"),
        80 => pick("हल्की बौछारें", "halki bauchhaarein", "light showers"),
        81 => pick("बौछारें", "bauchhaarein", "showers"),
        82 => pick("बहुत तेज़ बौछारें", "bahut tez bauchhaarein", "violent showers"),
        85 => pick("हल्की बर्फ़बारी", "halki barfbaari", "light snow showers"),
        86 => pick("तेज़ बर्फ़बारी", "tez barfbaari", "heavy snow showers"),
        95 => pick("आँधी-तूफ़ान", "aandhi-toofan", "thunderstorm"),
        96 | 99 => pick("ओलों के साथ तूफ़ान", "olon ke saath toofan", "thunderstorm with hail"),
        _ => pick("मौसम का हाल पता नहीं", "mausam ka haal pata nahi", "unknown conditions"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FORECAST: &str = r#"{"latitude":28.576448,"longitude":77.18678,"utc_offset_seconds":19800,"timezone":"Asia/Kolkata","current":{"time":"2026-12-25T16:45","interval":900,"temperature_2m":22.6,"apparent_temperature":24.5,"relative_humidity_2m":73,"wind_speed_10m":4.9,"weather_code":0},"daily":{"time":["2026-12-25","2026-12-26"],"temperature_2m_max":[23.8,24.2],"temperature_2m_min":[13.7,15.6],"precipitation_probability_max":[0,35]}}"#;
    const DELHI_HINDI: &str = r#"{"results":[{"id":1273294,"name":"दिल्ली","latitude":28.65195,"longitude":77.23149,"feature_code":"PPLA","country_code":"IN","population":11034555,"country":"भारत","admin1":"दिल्ली"}]}"#;
    const MUMBAI_ENCYCLOPEDIA: &str = r#"{"batchcomplete":true,"query":{"redirects":[{"from":"मुंबई","to":"मुम्बई"}],"pages":[{"pageid":1405,"ns":0,"title":"मुम्बई","coordinates":[{"lat":18.98,"lon":72.83,"primary":true,"globe":"earth"}]}]}}"#;

    fn parsed(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn reads_a_captured_forecast() {
        let report = parse_forecast("Delhi, India".into(), &parsed(FORECAST)).unwrap();
        assert_eq!(
            report,
            Report {
                place: "Delhi, India".into(),
                temperature_c: 22.6,
                feels_like_c: 24.5,
                humidity: 73,
                wind_kmh: 4.9,
                description: "aasman saaf",
                today_max_c: 23.8,
                today_min_c: 13.7,
                rain_chance: 0,
                tomorrow_max_c: 24.2,
                tomorrow_min_c: 15.6,
                tomorrow_rain_chance: 35,
            }
        );
    }

    #[test]
    fn missing_values_are_not_invented() {
        for field in ["/daily/precipitation_probability_max/1", "/current/temperature_2m", "/current/weather_code"] {
            let mut forecast = parsed(FORECAST);
            *forecast.pointer_mut(field).unwrap() = Value::Null;
            assert_eq!(parse_forecast("X".into(), &forecast), None, "{field}");
        }
    }

    #[test]
    fn finds_a_devanagari_place() {
        let spot = best_match(&parsed(DELHI_HINDI), "दिल्ली").unwrap();
        assert_eq!((spot.name.as_str(), spot.latitude), ("दिल्ली, भारत", 28.65195));
    }

    #[test]
    fn similar_names_and_airports_are_not_accepted() {
        let similar = json!({"results": [
            {"name": "Genoa", "latitude": 44.4, "longitude": 8.9, "feature_code": "PPLA", "population": 580097, "country": "Italy"},
            {"name": "Goa", "latitude": 13.6, "longitude": 123.4, "feature_code": "PPLA3", "population": 20936, "country": "Philippines"}]});
        assert_eq!(best_match(&similar, "goa").unwrap().name, "Goa, Philippines");
        let airport = json!({"results": [{"name": "Kota", "latitude": 1.0, "longitude": 2.0, "feature_code": "AIRP"}]});
        assert_eq!(best_match(&airport, "Kota"), None);
        assert_eq!(best_match(&json!({"generationtime_ms": 0.2}), "Zzqqxx"), None);
    }

    #[test]
    fn reads_encyclopedia_articles() {
        let mumbai = Spot { name: "मुम्बई".into(), latitude: 18.98, longitude: 72.83, population: 0 };
        assert_eq!(parse_article(&parsed(MUMBAI_ENCYCLOPEDIA)), Article::Located(mumbai));
        let bengaluru = json!({"query": {"pages": [{"title": "बेंगलुरु", "langlinks": [{"lang": "en", "title": "Bengaluru"}]}]}});
        assert_eq!(parse_article(&bengaluru), Article::EnglishName("Bengaluru".into()));
        assert_eq!(parse_article(&json!({"query": {"pages": [{"title": "Zzqqxx", "missing": true}]}})), Article::Missing);
    }

    #[test]
    fn titles_are_capitalised() {
        assert_eq!(title_case("new  delhi"), "New Delhi");
        assert_eq!(title_case("मुंबई"), "मुंबई");
    }

    #[tokio::test]
    #[ignore = "needs internet"]
    async fn live_weather() {
        let http = reqwest::Client::new();
        for place in ["Kolkata", "dilli", "goa", "Bangalore", "दिल्ली", "मुंबई", "बेंगलुरु", "गोवा", "Salem"]
        {
            println!("{:?}", current(&http, place).await.unwrap());
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        let error = current(&http, "Zzqqxxplace").await.unwrap_err();
        assert_eq!(error.to_string(), "no place called \"Zzqqxxplace\" was found");
    }
}
