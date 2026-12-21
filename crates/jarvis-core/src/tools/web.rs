//! Web tools: search, read pages, weather (no API keys required).

use super::*;
use crate::util;
use serde_json::json;
use std::time::Duration;

pub(super) fn register(r: &mut ToolRegistry) {
    r.add(Arc::new(WebSearch));
    r.add(Arc::new(FetchUrl));
    r.add(Arc::new(Weather));
}

const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

struct WebSearch;

#[derive(serde::Serialize)]
struct Hit {
    title: String,
    url: String,
    snippet: String,
}

async fn tavily(http: &reqwest::Client, key: &str, query: &str, n: usize) -> Result<Vec<Hit>> {
    let v: Value = http
        .post("https://api.tavily.com/search")
        .bearer_auth(key)
        .json(&json!({"query": query, "max_results": n}))
        .timeout(Duration::from_secs(25))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(v["results"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| Hit {
                    title: r["title"].as_str().unwrap_or("").into(),
                    url: r["url"].as_str().unwrap_or("").into(),
                    snippet: util::truncate(r["content"].as_str().unwrap_or(""), 400),
                })
                .collect()
        })
        .unwrap_or_default())
}

async fn duckduckgo(http: &reqwest::Client, query: &str, n: usize, lang: crate::i18n::Lang) -> Result<Vec<Hit>> {
    let region = match lang {
        crate::i18n::Lang::Es => "es-es",
        crate::i18n::Lang::En => "us-en",
    };
    let html = http
        .post("https://html.duckduckgo.com/html/")
        .header("User-Agent", BROWSER_UA)
        .form(&[("q", query), ("kl", region)])
        .timeout(Duration::from_secs(20))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let link = regex::Regex::new(r#"(?s)<a[^>]*class="result__a"[^>]*href="([^"]+)"[^>]*>(.*?)</a>"#).unwrap();
    let snip = regex::Regex::new(r#"(?s)class="result__snippet"[^>]*>(.*?)</(?:a|div|td)>"#).unwrap();
    let tags = regex::Regex::new(r"<[^>]+>").unwrap();
    let snippets: Vec<String> =
        snip.captures_iter(&html).map(|c| util::decode_entities(&tags.replace_all(&c[1], "")).trim().to_string()).collect();
    let mut hits = Vec::new();
    for (i, c) in link.captures_iter(&html).enumerate() {
        let raw = util::decode_entities(&c[1]);
        let url = resolve_ddg(&raw);
        if url.contains("duckduckgo.com/y.js") {
            continue; // ad
        }
        hits.push(Hit {
            title: util::decode_entities(&tags.replace_all(&c[2], "")).trim().to_string(),
            url,
            snippet: snippets.get(i).cloned().unwrap_or_default(),
        });
        if hits.len() >= n {
            break;
        }
    }
    Ok(hits)
}

fn resolve_ddg(href: &str) -> String {
    let full = if href.starts_with("//") { format!("https:{href}") } else { href.to_string() };
    if let Ok(u) = url::Url::parse(&full) {
        if let Some((_, v)) = u.query_pairs().find(|(k, _)| k == "uddg") {
            return v.into_owned();
        }
    }
    full
}

#[async_trait]
impl Tool for WebSearch {
    fn name(&self) -> String {
        "web_search".into()
    }
    fn description(&self) -> String {
        "Search the web for up-to-date information (news, facts, prices, docs). Returns titles, URLs and \
         snippets; follow up with fetch_url to read a page."
            .into()
    }
    fn schema(&self) -> Value {
        schema(json!({"query": {"type": "string"}, "max_results": {"type": "integer", "description": "Default 6"}}), &["query"])
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let q = req_str(&args, "query")?;
        let n = arg_f64(&args, "max_results").unwrap_or(6.0).clamp(1.0, 15.0) as usize;
        let hits = match std::env::var("TAVILY_API_KEY").ok().filter(|k| !k.is_empty()) {
            Some(k) => tavily(&ctx.http, &k, &q, n).await,
            None => duckduckgo(&ctx.http, &q, n, ctx.lang()).await,
        };
        match hits {
            Ok(h) if h.is_empty() => {
                Ok(ToolOutput::error("no results (the search engine may be rate-limiting; try fetch_url on a known site)"))
            }
            Ok(h) => Ok(ToolOutput::json(&h)),
            Err(e) => Ok(ToolOutput::error(format!("search failed: {e}"))),
        }
    }
}

struct FetchUrl;

#[async_trait]
impl Tool for FetchUrl {
    fn name(&self) -> String {
        "fetch_url".into()
    }
    fn description(&self) -> String {
        "Download a web page or JSON/text resource and return its readable text content.".into()
    }
    fn schema(&self) -> Value {
        schema(json!({"url": {"type": "string"}, "max_chars": {"type": "integer", "description": "Default 12000"}}), &["url"])
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let url = req_str(&args, "url")?;
        let max = arg_f64(&args, "max_chars").unwrap_or(12000.0).clamp(500.0, 60000.0) as usize;
        let resp = ctx.http.get(&url).header("User-Agent", BROWSER_UA).timeout(Duration::from_secs(30)).send().await;
        let resp = match resp {
            Ok(r) => r,
            Err(e) => return Ok(ToolOutput::error(format!("fetch failed: {e}"))),
        };
        let status = resp.status();
        let ctype = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let body = resp.text().await.unwrap_or_default();
        let text = if ctype.contains("html") || body.trim_start().starts_with('<') { util::html_to_text(&body) } else { body };
        let out = format!("HTTP {status} — {url}\n\n{}", util::truncate(&text, max));
        Ok(ToolOutput { text: out, image: None, is_error: !status.is_success() })
    }
}

struct Weather;

fn weather_desc(code: i64, lang: crate::i18n::Lang) -> &'static str {
    use crate::i18n::Lang::*;
    match (code, lang) {
        (0, Es) => "despejado",
        (0, En) => "clear sky",
        (1..=2, Es) => "parcialmente nublado",
        (1..=2, En) => "partly cloudy",
        (3, Es) => "nublado",
        (3, En) => "overcast",
        (45 | 48, Es) => "niebla",
        (45 | 48, En) => "fog",
        (51..=57, Es) => "llovizna",
        (51..=57, En) => "drizzle",
        (61..=67, Es) => "lluvia",
        (61..=67, En) => "rain",
        (71..=77, Es) => "nieve",
        (71..=77, En) => "snow",
        (80..=82, Es) => "chubascos",
        (80..=82, En) => "rain showers",
        (85..=86, Es) => "chubascos de nieve",
        (85..=86, En) => "snow showers",
        (95..=99, Es) => "tormenta",
        (95..=99, En) => "thunderstorm",
        (_, Es) => "desconocido",
        (_, En) => "unknown",
    }
}

#[async_trait]
impl Tool for Weather {
    fn name(&self) -> String {
        "weather".into()
    }
    fn description(&self) -> String {
        "Current weather and 3-day forecast for a city (Open-Meteo). If no location is given the user's \
         configured home location is used."
            .into()
    }
    fn schema(&self) -> Value {
        schema(json!({"location": {"type": "string", "description": "City name, e.g. 'Madrid' or 'Malibu'"}}), &[])
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let lang = ctx.lang();
        let location = arg_str(&args, "location")
            .or_else(|| ctx.config.read().ok().and_then(|c| c.location.clone()))
            .ok_or_else(|| anyhow::anyhow!("no location given and no home location configured"))?;
        let geo: Value = ctx
            .http
            .get("https://geocoding-api.open-meteo.com/v1/search")
            .query(&[("name", location.as_str()), ("count", "1"), ("language", lang.code())])
            .timeout(Duration::from_secs(20))
            .send()
            .await?
            .json()
            .await?;
        let Some(place) = geo["results"].get(0) else {
            return Ok(ToolOutput::error(format!("location `{location}` not found")));
        };
        let (lat, lon) = (place["latitude"].as_f64().unwrap_or(0.0), place["longitude"].as_f64().unwrap_or(0.0));
        let wx: Value = ctx
            .http
            .get("https://api.open-meteo.com/v1/forecast")
            .query(&[
                ("latitude", lat.to_string()),
                ("longitude", lon.to_string()),
                ("current", "temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,precipitation".into()),
                ("daily", "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset".into()),
                ("timezone", "auto".into()),
                ("forecast_days", "3".into()),
            ])
            .timeout(Duration::from_secs(20))
            .send()
            .await?
            .json()
            .await?;
        let cur = &wx["current"];
        let daily = &wx["daily"];
        let days: Vec<Value> = (0..3)
            .map(|i| {
                json!({
                    "date": daily["time"][i],
                    "summary": weather_desc(daily["weather_code"][i].as_i64().unwrap_or(-1), lang),
                    "max_c": daily["temperature_2m_max"][i],
                    "min_c": daily["temperature_2m_min"][i],
                    "rain_probability_pct": daily["precipitation_probability_max"][i],
                    "sunrise": daily["sunrise"][i], "sunset": daily["sunset"][i],
                })
            })
            .collect();
        Ok(ToolOutput::json(&json!({
            "place": format!("{}, {}", place["name"].as_str().unwrap_or(""), place["country"].as_str().unwrap_or("")),
            "now": {
                "summary": weather_desc(cur["weather_code"].as_i64().unwrap_or(-1), lang),
                "temperature_c": cur["temperature_2m"], "feels_like_c": cur["apparent_temperature"],
                "humidity_pct": cur["relative_humidity_2m"], "wind_kmh": cur["wind_speed_10m"],
                "precipitation_mm": cur["precipitation"],
            },
            "forecast": days,
        })))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ddg_redirects_are_resolved() {
        let u = super::resolve_ddg("//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.rust-lang.org%2F&rut=abc");
        assert_eq!(u, "https://www.rust-lang.org/");
    }
}
