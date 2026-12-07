//! Turns what the user pasted into a list of tracks to fetch.
//!
//! * Spotify links: Spotify streams are DRM-protected, so (like spotDL) we only read the
//!   track details from Spotify's public embed page and fetch the matching song from
//!   YouTube Music. No Spotify account or API key is needed.
//! * YouTube / YouTube Music links: used directly. Playlists are expanded with yt-dlp.
//! * Plain text: searched on YouTube Music.

use crate::i18n::t;
use crate::tools::Tools;
use crate::util::{self, hidden_command};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    /// Seconds, when known before downloading.
    pub duration: Option<f64>,
    pub cover_url: Option<String>,
    pub source: ItemSource,
    /// The link the user gave (or the playlist entry), for the record.
    pub origin: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ItemSource {
    /// A page yt-dlp can download directly.
    Url(String),
    /// Find this song on YouTube Music first.
    Match { artists: Vec<String>, free_text: bool },
    /// A YouTube Music result the user picked from the search list: download it as is
    /// and keep the names the list showed.
    Picked { video_id: String },
}

impl Item {
    pub fn from_candidate(c: &crate::ytmusic::Candidate) -> Item {
        let n = c.names();
        Item {
            title: n.title,
            artist: n.artist,
            album: n.album,
            duration: c.duration,
            cover_url: c.thumbnail.clone(),
            source: ItemSource::Picked { video_id: c.video_id.clone() },
            origin: format!("https://music.youtube.com/watch?v={}", c.video_id),
        }
    }

    pub fn is_spotify(&self) -> bool {
        self.origin.contains("spotify.com") || self.origin.starts_with("spotify:")
    }
}

pub enum Input {
    Spotify { kind: String, id: String, link: String },
    Url(String),
    Search(String),
}

/// Split what was pasted into separate inputs: several links at once are allowed.
pub fn split_inputs(text: &str) -> Vec<Input> {
    let text = text.trim();
    if text.is_empty() {
        return vec![];
    }
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let all_links = tokens.iter().all(|t| looks_like_link(t));
    if all_links {
        tokens.into_iter().map(classify).collect()
    } else {
        vec![Input::Search(text.to_string())]
    }
}

fn looks_like_link(t: &str) -> bool {
    t.starts_with("http://") || t.starts_with("https://") || t.starts_with("spotify:") || t.starts_with("www.")
        || t.starts_with("youtu.be/") || t.starts_with("open.spotify.com/") || t.starts_with("youtube.com/")
        || t.starts_with("music.youtube.com/")
}

pub fn classify(t: &str) -> Input {
    let t = t.trim();
    if let Some(rest) = t.strip_prefix("spotify:") {
        let mut parts = rest.split(':');
        if let (Some(kind), Some(id)) = (parts.next(), parts.next()) {
            return Input::Spotify { kind: kind.into(), id: id.into(), link: t.into() };
        }
    }
    if t.contains("open.spotify.com/") {
        let path = t.split("open.spotify.com/").nth(1).unwrap_or("");
        let path = path.split(['?', '#']).next().unwrap_or("");
        let segs: Vec<&str> = path
            .split('/')
            .filter(|s| !s.is_empty() && !s.starts_with("intl-") && *s != "embed")
            .collect();
        if segs.len() >= 2 && ["track", "album", "playlist"].contains(&segs[0]) {
            return Input::Spotify { kind: segs[0].into(), id: segs[1].into(), link: t.into() };
        }
    }
    let url = if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("spotify:") {
        t.to_string()
    } else {
        format!("https://{t}")
    };
    Input::Url(url)
}

pub fn resolve(input: &Input, tools: &Tools) -> Result<Vec<Item>, String> {
    match input {
        Input::Spotify { kind, id, link } => spotify(kind, id, link),
        Input::Url(u) if u.contains("spotify.link/") => {
            // Short share link: follow it to the real page, then resolve that.
            let html = util::http().get(u).call().map_err(|e| e.to_string())?
                .into_body().read_to_string().map_err(|e| e.to_string())?;
            let pos = html.find("open.spotify.com/").ok_or(t("could not follow the spotify.link short link", "เปิดลิงก์ย่อ spotify.link ไม่ได้"))?;
            let tail: String = html[pos..].chars().take_while(|c| !"\"'<> ".contains(*c)).collect();
            match classify(&tail) {
                Input::Spotify { kind, id, .. } => spotify(&kind, &id, u),
                _ => Err(t("could not follow the spotify.link short link", "เปิดลิงก์ย่อ spotify.link ไม่ได้").into()),
            }
        }
        Input::Url(u) => youtube(u, tools),
        Input::Search(q) => Ok(vec![Item {
            title: q.clone(),
            artist: String::new(),
            album: None,
            duration: None,
            cover_url: None,
            source: ItemSource::Match { artists: vec![], free_text: true },
            origin: q.clone(),
        }]),
    }
}

// ---------------------------------------------------------------- Spotify

fn spotify(kind: &str, id: &str, link: &str) -> Result<Vec<Item>, String> {
    let url = format!("https://open.spotify.com/embed/{kind}/{id}");
    let html = util::http()
        .get(&url)
        .header("Accept-Language", "en")
        .call()
        .map_err(|e| format!("Spotify: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Spotify: {e}"))?;
    let marker = "<script id=\"__NEXT_DATA__\" type=\"application/json\">";
    let start = html.find(marker).ok_or(t(
            "Spotify page did not contain track data (link private or removed?)",
            "หน้า Spotify ไม่มีข้อมูลเพลง (ลิงก์อาจเป็นส่วนตัวหรือถูกลบไปแล้ว)",
        ))? + marker.len();
    let end = html[start..].find("</script>").ok_or(t("Spotify page was cut short", "โหลดหน้า Spotify ไม่ครบ"))? + start;
    let data: Value = serde_json::from_str(&html[start..end]).map_err(|e| format!("Spotify data: {e}"))?;
    let entity = &data["props"]["pageProps"]["state"]["data"]["entity"];
    if entity.is_null() {
        return Err(t("Spotify returned no data for this link", "Spotify ไม่ส่งข้อมูลของลิงก์นี้มา").into());
    }
    let cover = best_image(&entity["visualIdentity"]["image"])
        .or_else(|| best_image(&entity["coverArt"]["sources"]));

    match kind {
        "track" => {
            let title = entity["name"].as_str().or(entity["title"].as_str()).unwrap_or("").to_string();
            let artists: Vec<String> = entity["artists"]
                .as_array()
                .map(|a| a.iter().filter_map(|x| x["name"].as_str().map(String::from)).collect())
                .unwrap_or_default();
            Ok(vec![Item {
                artist: artists.join(", "),
                title,
                album: None,
                duration: entity["duration"].as_f64().map(|ms| ms / 1000.0),
                cover_url: cover,
                source: ItemSource::Match { artists, free_text: false },
                origin: link.to_string(),
            }])
        }
        _ => {
            let is_album = kind == "album";
            let album = if is_album { entity["name"].as_str().map(String::from) } else { None };
            let list = entity["trackList"].as_array().ok_or(t("Spotify list has no tracks", "รายการ Spotify นี้ไม่มีเพลง"))?;
            let items: Vec<Item> = list
                .iter()
                .filter(|t| t["entityType"].as_str().unwrap_or("track") == "track")
                .map(|t| {
                    let artists: Vec<String> = t["subtitle"]
                        .as_str()
                        .unwrap_or("")
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    let track_link = t["uri"]
                        .as_str()
                        .and_then(|u| u.strip_prefix("spotify:track:"))
                        .map(|id| format!("https://open.spotify.com/track/{id}"))
                        .unwrap_or_else(|| link.to_string());
                    Item {
                        title: t["title"].as_str().unwrap_or("").to_string(),
                        artist: artists.join(", "),
                        album: album.clone(),
                        duration: t["duration"].as_f64().map(|ms| ms / 1000.0),
                        // Album art fits every album track; a playlist cover doesn't.
                        cover_url: if is_album { cover.clone() } else { None },
                        source: ItemSource::Match { artists, free_text: false },
                        origin: track_link,
                    }
                })
                .collect();
            if items.is_empty() {
                Err(t("Spotify list has no tracks", "รายการ Spotify นี้ไม่มีเพลง").into())
            } else {
                Ok(items)
            }
        }
    }
}

fn best_image(v: &Value) -> Option<String> {
    let arr = v.as_array()?;
    arr.iter()
        .max_by_key(|i| {
            i["maxWidth"].as_u64().or(i["width"].as_u64()).unwrap_or(0)
        })
        .and_then(|i| i["url"].as_str().map(String::from))
}

// ---------------------------------------------------------------- YouTube & others

fn is_single_video(u: &str) -> bool {
    u.contains("watch?v=") || u.contains("&v=") || u.contains("youtu.be/") || u.contains("/shorts/")
        || u.contains("/live/")
}

fn youtube(url: &str, tools: &Tools) -> Result<Vec<Item>, String> {
    let single = Item {
        title: url.to_string(),
        artist: String::new(),
        album: None,
        duration: None,
        cover_url: None,
        source: ItemSource::Url(url.to_string()),
        origin: url.to_string(),
    };
    if is_single_video(url) {
        return Ok(vec![single]);
    }
    // Could be a playlist, album, channel, or a page on another site: ask yt-dlp.
    let Some(exe) = &tools.ytdlp else { return Ok(vec![single]) };
    let mut cmd = hidden_command(exe);
    cmd.args(["--flat-playlist", "-J", "--no-warnings", "--playlist-end", "500"]);
    cmd.args(tools.js_args());
    cmd.arg(url);
    let mut json = String::new();
    let cancel = Arc::new(AtomicBool::new(false));
    util::run_streaming(cmd, &cancel, |l| {
        json.push_str(l);
        json.push('\n');
    })?;
    let v: Value = serde_json::from_str(json.trim()).map_err(|e| format!("yt-dlp output: {e}"))?;
    let Some(entries) = v["entries"].as_array() else { return Ok(vec![single]) };
    let list_title = v["title"].as_str().map(String::from);
    let items: Vec<Item> = entries
        .iter()
        .filter_map(|e| {
            let link = e["url"]
                .as_str()
                .filter(|u| u.starts_with("http"))
                .map(String::from)
                .or_else(|| e["id"].as_str().map(|id| format!("https://www.youtube.com/watch?v={id}")))?;
            // A list inside the list (albums in search results, channel playlists): skip it,
            // paste that link on its own to get its tracks.
            if link.contains("/browse/") || link.contains("/playlist?") || link.contains("/channel/") || link.contains("/@") {
                return None;
            }
            let artist = e["artists"][0].as_str()
                .or(e["channel"].as_str())
                .or(e["uploader"].as_str())
                .unwrap_or("")
                .trim_end_matches(" - Topic")
                .to_string();
            Some(Item {
                title: e["title"].as_str().unwrap_or(&link).to_string(),
                artist,
                album: list_title.clone().filter(|_| url.contains("music.youtube.com")),
                duration: e["duration"].as_f64(),
                cover_url: None,
                source: ItemSource::Url(link.clone()),
                origin: link,
            })
        })
        .collect();
    if items.is_empty() { Ok(vec![single]) } else { Ok(items) }
}
