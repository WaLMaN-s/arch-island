use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time: f64,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct LyricsResult {
    pub synced: Vec<LyricLine>,
    pub plain: Option<String>,
}

#[derive(Deserialize)]
struct LrcLibResponse {
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
}

fn strip_parens(s: &str) -> String {
    let mut out = String::new();
    let mut depth_round = 0i32;
    let mut depth_square = 0i32;
    for ch in s.chars() {
        match ch {
            '(' => depth_round += 1,
            ')' => depth_round = (depth_round - 1).max(0),
            '[' => depth_square += 1,
            ']' => depth_square = (depth_square - 1).max(0),
            _ if depth_round == 0 && depth_square == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn clean_title_and_artist(title: &str, artist: &str) -> (String, String) {
    let mut ct = strip_parens(title);
    if let Some(pos) = ct.find('|') {
        ct = ct[..pos].to_string();
    }
    for noise in [
        "official music video",
        "official video",
        "official audio",
        "lyric video",
        "lyrics",
        "visualizer",
        "remastered",
    ] {
        let lower = ct.to_lowercase();
        if let Some(idx) = lower.find(noise) {
            ct.replace_range(idx..idx + noise.len(), "");
        }
    }
    let mut ct = ct.trim_matches(|c: char| c.is_whitespace() || c == '-' || c == '–' || c == ':').to_string();

    let mut ca = artist.trim().to_string();
    if let Some(stripped) = ca.strip_suffix(" - Topic") {
        ca = stripped.trim().to_string();
    }
    if let Some(first) = ca.split(',').next() {
        ca = first.trim().to_string();
    }

    if let Some((left, right)) = ct.split_once(" - ") {
        let l = left.trim();
        let r = right.trim();
        if !l.is_empty() && !r.is_empty() {
            if ca.is_empty() || ca == "USB / Local Audio" || ca.to_lowercase().contains(&l.to_lowercase()) {
                ca = l.to_string();
                ct = r.to_string();
            } else {
                ct = r.to_string();
            }
        }
    }

    (ct.trim().to_string(), ca.trim().to_string())
}

pub fn parse_lrc(lrc_text: &str) -> Vec<LyricLine> {
    let mut offset_sec = 0.0f64;
    let mut result = Vec::new();
    for line in lrc_text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(end_bracket) = trimmed.find(']') else {
            continue;
        };
        let ts = trimmed[1..end_bracket].trim();
        if let Some(ms_str) = ts
            .strip_prefix("offset:")
            .or_else(|| ts.strip_prefix("OFFSET:"))
        {
            if let Ok(ms) = ms_str.trim().parse::<f64>() {
                offset_sec = ms / 1000.0;
            }
            continue;
        }
        let text = trimmed[end_bracket + 1..].trim();
        if text.is_empty() {
            continue;
        }
        let Some((min_s, sec_ms)) = ts.split_once(':') else {
            continue;
        };
        let Ok(mins) = min_s.parse::<f64>() else {
            continue;
        };
        let Ok(secs) = sec_ms.parse::<f64>() else {
            continue;
        };
        result.push(LyricLine {
            time: (mins * 60.0 + secs).max(0.0),
            text: text.to_string(),
        });
    }
    if offset_sec.abs() > 0.001 {
        for line in &mut result {
            // Standard LRC [offset:+ms] shifts timestamps earlier by offset_ms.
            line.time = (line.time - offset_sec).max(0.0);
        }
    }
    result.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    result
}

pub fn fetch_lyrics(title: &str, artist: &str, duration_sec: f64) -> Option<LyricsResult> {
    let (clean_title, clean_artist) = clean_title_and_artist(title, artist);
    if clean_title.is_empty() {
        return None;
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(6))
        .build();

    if !clean_artist.is_empty() && clean_artist != "USB / Local Audio" {
        let mut req = agent
            .get("https://lrclib.net/api/get")
            .query("track_name", &clean_title)
            .query("artist_name", &clean_artist);
        if duration_sec > 5.0 {
            req = req.query("duration", &format!("{}", duration_sec.round() as i64));
        }
        if let Ok(resp) = req.call() {
            if let Ok(data) = resp.into_json::<LrcLibResponse>() {
                if data.synced_lyrics.is_some() || data.plain_lyrics.is_some() {
                    return Some(LyricsResult {
                        synced: data.synced_lyrics.as_deref().map(parse_lrc).unwrap_or_default(),
                        plain: data.plain_lyrics,
                    });
                }
            }
        }
    }

    let query = if !clean_artist.is_empty() && clean_artist != "USB / Local Audio" {
        format!("{} {}", clean_title, clean_artist)
    } else {
        clean_title.clone()
    };

    if let Ok(resp) = agent
        .get("https://lrclib.net/api/search")
        .query("q", &query)
        .call()
    {
        if let Ok(list) = resp.into_json::<Vec<LrcLibResponse>>() {
            let best = if duration_sec > 5.0 {
                list.iter()
                    .filter(|item| item.synced_lyrics.is_some())
                    .min_by(|a, b| {
                        let da = a.duration.map(|d| (d - duration_sec).abs()).unwrap_or(9999.0);
                        let db = b.duration.map(|d| (d - duration_sec).abs()).unwrap_or(9999.0);
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .or_else(|| list.iter().find(|item| item.plain_lyrics.is_some()))
            } else {
                list.iter()
                    .find(|item| item.synced_lyrics.is_some())
                    .or_else(|| list.iter().find(|item| item.plain_lyrics.is_some()))
            };
            if let Some(item) = best {
                return Some(LyricsResult {
                    synced: item.synced_lyrics.as_deref().map(parse_lrc).unwrap_or_default(),
                    plain: item.plain_lyrics.clone(),
                });
            }
        }
    }

    None
}
