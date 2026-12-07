//! YouTube Music search, used to find the audio for Spotify tracks and typed song names.
//!
//! YouTube Music's own web client asks `youtubei/v1/search` with a "songs only" filter;
//! those results are the official studio uploads (the "Artist - Topic" tracks), which is
//! what we want. Candidates are scored on title, artist and duration.

use crate::i18n::tf;
use crate::util;
use serde_json::{Value, json};

const SONGS_FILTER: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D";
const VIDEOS_FILTER: &str = "EgWKAQIQAWoKEAkQChAFEAMQBA%3D%3D";

#[derive(Clone, Debug)]
pub struct Candidate {
    pub video_id: String,
    pub title: String,
    pub artists: String,
    pub album: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    /// Small picture for the search list: a 120 px cover, or a 16:9 frame for videos.
    pub list_thumb: Option<String>,
    pub is_song: bool,
}

/// What the search list shows for a result, and the names its file gets.
pub struct Names {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    /// For videos posted by someone other than the artist.
    pub uploader: Option<String>,
}

impl Candidate {
    /// Songs as listed. Videos: "Artist - Title" is split out of the video title,
    /// because the channel is often just whoever uploaded it.
    pub fn names(&self) -> Names {
        if self.is_song {
            return Names { title: self.title.clone(), artist: self.artists.clone(), album: self.album.clone(), uploader: None };
        }
        let title = crate::pipeline::clean_video_title(&self.title);
        let channel = self.artists.trim_end_matches(" - Topic").trim_end_matches("VEVO").trim().to_string();
        if let Some((a, t)) = title.split_once(" - ").or_else(|| title.split_once(" – "))
            && !a.trim().is_empty()
            && !t.trim().is_empty()
        {
            let artist = a.trim().to_string();
            let uploader = (!channel.is_empty() && !channel.eq_ignore_ascii_case(&artist)).then_some(channel);
            return Names { title: t.trim().to_string(), artist, album: None, uploader };
        }
        Names { title, artist: channel, album: None, uploader: None }
    }
}

#[derive(Clone, Debug)]
pub struct Match {
    pub candidate: Candidate,
    pub score: f32,
}

impl Match {
    pub fn low_confidence(&self) -> bool {
        self.score < 0.55
    }
}

pub fn search(query: &str, songs: bool) -> Result<Vec<Candidate>, String> {
    let body = json!({
        "context": { "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": "1.20241111.01.00",
            "hl": "en",
            "gl": "US"
        }},
        "query": query,
        "params": if songs { SONGS_FILTER } else { VIDEOS_FILTER },
    });
    let v: Value = util::http()
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .send_json(&body)
        .map_err(|e| tf(format!("YouTube Music search failed: {e}"), format!("ค้นหาใน YouTube Music ไม่สำเร็จ: {e}")))?
        .into_body()
        .read_json()
        .map_err(|e| tf(format!("YouTube Music search failed: {e}"), format!("ค้นหาใน YouTube Music ไม่สำเร็จ: {e}")))?;
    let mut out = Vec::new();
    collect(&v, songs, &mut out);
    Ok(out)
}

fn collect(v: &Value, songs: bool, out: &mut Vec<Candidate>) {
    match v {
        Value::Object(map) => {
            if let Some(r) = map.get("musicResponsiveListItemRenderer") {
                if let Some(c) = parse_item(r, songs) {
                    out.push(c);
                }
                return;
            }
            for x in map.values() {
                collect(x, songs, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect(x, songs, out)),
        _ => {}
    }
}

fn runs_text(v: &Value) -> String {
    v["runs"]
        .as_array()
        .map(|r| r.iter().filter_map(|x| x["text"].as_str()).collect::<String>())
        .unwrap_or_default()
}

fn parse_item(r: &Value, songs: bool) -> Option<Candidate> {
    let video_id = r["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| {
            r["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]
                ["playNavigationEndpoint"]["watchEndpoint"]["videoId"]
                .as_str()
        })?
        .to_string();
    let cols = r["flexColumns"].as_array()?;
    let col = |i: usize| -> String {
        cols.get(i)
            .map(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))
            .unwrap_or_default()
    };
    let title = col(0);
    let meta = col(1);
    let parts: Vec<&str> = meta.split(" • ").map(str::trim).collect();
    let duration = parts.iter().rev().find_map(|p| parse_clock(p));
    let mut fields: Vec<&str> = parts.into_iter().filter(|p| parse_clock(p).is_none()).collect();
    // Unfiltered results start with the type ("Song", "Video").
    if matches!(fields.first(), Some(&"Song") | Some(&"Video")) {
        fields.remove(0);
    }
    let artists = fields.first().map(|s| s.to_string()).unwrap_or_default();
    let album = if songs { fields.get(1).map(|s| s.to_string()) } else { None };
    let list_thumb = r["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"]
        .as_array()
        .and_then(|a| a.last())
        .and_then(|t| t["url"].as_str())
        .map(String::from);
    let thumbnail = list_thumb.as_deref().map(upsize_thumb);
    Some(Candidate { video_id, title, artists, album, duration, thumbnail, list_thumb, is_song: songs })
}

/// Song thumbnails are served with a size suffix like `=w60-h60-l90-rj`; ask for a big one.
fn upsize_thumb(url: &str) -> String {
    if url.contains("googleusercontent.com")
        && let Some(i) = url.rfind("=w") {
            return format!("{}=w800-h800-l90-rj", &url[..i]);
        }
    url.to_string()
}

fn parse_clock(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    Some(parts.iter().fold(0.0, |acc, p| acc * 60.0 + p.parse::<f64>().unwrap_or(0.0)))
}

// ---------------------------------------------------------------- matching

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn tokens(s: &str) -> Vec<String> {
    normalize(s).split(' ').filter(|t| !t.is_empty()).map(String::from).collect()
}

/// "Hungry Like the Wolf - 2009 Remaster" → "Hungry Like the Wolf";
/// "Song (feat. X)" → "Song". Remixes, live and edits are kept: they are different recordings.
pub fn clean_title(title: &str) -> String {
    let mut t = title.to_string();
    if let Some(i) = t.find(" - ") {
        let suffix = t[i + 3..].to_lowercase();
        if ["remaster", "mono", "stereo", "deluxe", "single version", "album version"].iter().any(|w| suffix.contains(w)) {
            t.truncate(i);
        }
    }
    for open in ['(', '['] {
        let close = if open == '(' { ')' } else { ']' };
        loop {
            let Some(s) = t.find(open) else { break };
            let Some(e) = t[s..].find(close).map(|e| e + s) else { break };
            let inner = t[s + 1..e].to_lowercase();
            if inner.starts_with("feat") || inner.starts_with("ft.") || inner.starts_with("with ") || inner.contains("remaster") {
                t.replace_range(s..=e, "");
            } else {
                break;
            }
        }
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

const VARIANT_WORDS: &[&str] = &[
    "live", "remix", "cover", "karaoke", "instrumental", "sped", "slowed", "nightcore", "acoustic",
    "reverb", "8d", "boosted", "mashup", "tribute", "lyrics", "piano", "orchestral", "demo",
];

pub fn score(want_title: &str, want_artists: &[String], want_duration: Option<f64>, c: &Candidate) -> f32 {
    let wt = tokens(&clean_title(want_title));
    let ct = tokens(&c.title);
    let title = if wt.is_empty() {
        0.5
    } else {
        let inter = wt.iter().filter(|t| ct.contains(t)).count() as f32;
        let recall = inter / wt.len() as f32;
        let precision = if ct.is_empty() { 0.0 } else { inter / ct.len() as f32 };
        0.7 * recall + 0.3 * precision
    };

    let cand_artists = normalize(&format!("{} {}", c.artists, c.title));
    let artist = if want_artists.is_empty() {
        0.5
    } else {
        let hits = want_artists.iter().filter(|a| {
            let n = normalize(a);
            !n.is_empty() && cand_artists.contains(&n)
        }).count();
        let first = want_artists.first().map(|a| cand_artists.contains(&normalize(a))).unwrap_or(false);
        let frac = hits as f32 / want_artists.len() as f32;
        if first { frac.max(0.75) } else { frac }
    };

    let dur = match (want_duration, c.duration) {
        (Some(a), Some(b)) => {
            let d = (a - b).abs() as f32;
            if d <= 2.0 { 1.0 } else { (1.0 - (d - 2.0) / 12.0).max(0.0) }
        }
        _ => 0.5,
    };

    let want_norm = normalize(want_title);
    let mut penalty: f32 = 0.0;
    for w in VARIANT_WORDS {
        if ct.iter().any(|t| t == w) && !want_norm.split(' ').any(|t| t == *w) {
            penalty += 0.25;
        }
    }
    // Qualifiers in brackets the wanted title doesn't have: "(Classic Version)", "(Sped Up)"…
    let neutral = ["remaster", "remastered", "official", "audio", "video", "music", "hd", "hq", "4k", "feat", "ft", "with", "lyric", "visualizer", "explicit", "clean"];
    let extra = bracket_words(&c.title)
        .into_iter()
        .filter(|t| !want_norm.split(' ').any(|w| w == t))
        .filter(|t| !neutral.contains(&t.as_str()) && !t.chars().all(|ch| ch.is_ascii_digit()))
        .count();
    penalty += 0.08 * extra as f32;
    let song_bonus = if c.is_song { 0.05 } else { 0.0 };
    0.4 * title + 0.3 * artist + 0.3 * dur - penalty.min(0.5) + song_bonus
}

fn bracket_words(title: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    for ch in title.chars() {
        match ch {
            '(' | '[' => {
                depth += 1;
                cur.push(' ');
            }
            ')' | ']' => {
                depth -= 1;
                cur.push(' ');
            }
            c if depth > 0 => cur.push(c),
            _ => {}
        }
    }
    out.extend(tokens(&cur));
    out
}

/// Find the best YouTube Music upload for a track.
pub fn find(title: &str, artists: &[String], duration: Option<f64>, free_text: bool) -> Result<Match, String> {
    if free_text {
        let mut songs = search(title, true)?;
        if songs.is_empty() {
            songs = search(title, false)?;
        }
        let first = songs.into_iter().next().ok_or_else(|| tf(format!("nothing found on YouTube Music for \"{title}\""), format!("ไม่พบ \"{title}\" ใน YouTube Music")))?;
        return Ok(Match { candidate: first, score: 1.0 });
    }
    let query = match artists.first() {
        Some(a) => format!("{a} {}", clean_title(title)),
        None => clean_title(title),
    };
    let rank = |cands: Vec<Candidate>| -> Option<Match> {
        cands
            .into_iter()
            .take(10)
            .map(|c| Match { score: score(title, artists, duration, &c), candidate: c })
            .max_by(|a, b| a.score.total_cmp(&b.score))
    };
    let mut best = rank(search(&query, true)?);
    // Some originals aren't in the "songs" catalogue in every region (only a re-recording
    // is), but their official video is. Look at videos too unless the song match is clear.
    if best.as_ref().is_none_or(|m| m.score < 0.95)
        && let Ok(videos) = search(&query, false)
            && let Some(v) = rank(videos)
                && best.as_ref().is_none_or(|b| v.score > b.score) {
                    best = Some(v);
                }
    best.ok_or_else(|| tf(format!("nothing found on YouTube Music for \"{query}\""), format!("ไม่พบ \"{query}\" ใน YouTube Music")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock() {
        assert_eq!(parse_clock("3:34"), Some(214.0));
        assert_eq!(parse_clock("1:02:03"), Some(3723.0));
        assert_eq!(parse_clock("2B plays"), None);
    }

    #[test]
    fn titles() {
        assert_eq!(clean_title("Hungry Like the Wolf - 2009 Remaster"), "Hungry Like the Wolf");
        assert_eq!(clean_title("Song (feat. Someone)"), "Song");
        assert_eq!(clean_title("Song - Live at Wembley"), "Song - Live at Wembley");
    }

    #[test]
    fn video_names() {
        let v = |t: &str, a: &str| Candidate {
            video_id: "x".into(), title: t.into(), artists: a.into(), album: None,
            duration: None, thumbnail: None, list_thumb: None, is_song: false,
        };
        let n = v("Beyoncé - Heaven (Official Video)", "Peter Greene").names();
        assert_eq!((n.artist.as_str(), n.title.as_str(), n.uploader.as_deref()), ("Beyoncé", "Heaven", Some("Peter Greene")));
        let n = v("Heaven", "Bryan Adams").names();
        assert_eq!((n.artist.as_str(), n.title.as_str(), n.uploader), ("Bryan Adams", "Heaven", None));
        let n = v("Rick Astley - Never Gonna Give You Up (Official Music Video)", "RickAstleyVEVO").names();
        assert_eq!((n.artist.as_str(), n.title.as_str()), ("Rick Astley", "Never Gonna Give You Up"));
    }

    #[test]
    fn prefers_original_over_live() {
        let mk = |t: &str, a: &str, d: f64| Candidate {
            video_id: "x".into(), title: t.into(), artists: a.into(), album: None,
            duration: Some(d), thumbnail: None, list_thumb: None, is_song: true,
        };
        let artists = vec!["Rick Astley".to_string()];
        let orig = score("Never Gonna Give You Up", &artists, Some(213.5), &mk("Never Gonna Give You Up", "Rick Astley", 214.0));
        let live = score("Never Gonna Give You Up", &artists, Some(213.5), &mk("Never Gonna Give You Up (Live)", "Rick Astley", 230.0));
        let cover = score("Never Gonna Give You Up", &artists, Some(213.5), &mk("Never Gonna Give You Up", "Metallized", 270.0));
        assert!(orig > live && orig > cover, "{orig} {live} {cover}");
        let heaven = vec!["Bryan Adams".to_string()];
        let classic = score("Heaven", &heaven, Some(243.4), &mk("Heaven (Classic Version)", "Bryan Adams", 264.0));
        let video = Candidate { is_song: false, ..mk("Heaven", "Bryan Adams", 241.0) };
        let video = score("Heaven", &heaven, Some(243.4), &video);
        assert!(video > classic, "{video} {classic}");
    }
}
