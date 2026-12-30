use thiserror::Error;
use url::Url;

const YOUTUBE_HOSTS: &[&str] = &[
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtu.be",
    "www.youtu.be",
];

/// Début du titre provisoire d'une playlist dont on ne connaît que l'identifiant.
pub const PLAYLIST_FALLBACK_PREFIX: &str = "Playlist (";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UrlError {
    #[error("le lien est vide")]
    Empty,
    #[error("ce lien n'est pas valide")]
    InvalidFormat,
    #[error("seuls les liens http et https sont acceptés")]
    UnsupportedScheme,
    #[error("seuls les liens YouTube sont acceptés")]
    UnsupportedHost,
    #[error("ce lien YouTube ne contient ni vidéo ni playlist")]
    MissingMediaId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YouTubeLink {
    pub normalized_url: String,
    pub fallback_title: String,
    pub is_playlist: bool,
}

pub fn parse_youtube_url(raw: &str) -> Result<YouTubeLink, UrlError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(UrlError::Empty);
    }

    let candidate = if has_explicit_scheme(trimmed) {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };

    let parsed = Url::parse(&candidate).map_err(|_| UrlError::InvalidFormat)?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err(UrlError::UnsupportedScheme),
    }

    let host = parsed
        .host_str()
        .map(str::to_ascii_lowercase)
        .ok_or(UrlError::InvalidFormat)?;
    if !YOUTUBE_HOSTS.contains(&host.as_str()) {
        return Err(UrlError::UnsupportedHost);
    }

    let video_id = extract_video_id(&parsed, &host);
    let playlist_id = query_param(&parsed, "list");

    if video_id.is_none() && playlist_id.is_none() {
        return Err(UrlError::MissingMediaId);
    }

    let is_playlist = video_id.is_none() && playlist_id.is_some();
    let fallback_title = match (&video_id, &playlist_id) {
        (Some(vid), _) => format!("YouTube ({vid})"),
        (None, Some(list)) => format!("{PLAYLIST_FALLBACK_PREFIX}{list})"),
        (None, None) => return Err(UrlError::MissingMediaId),
    };

    Ok(YouTubeLink {
        normalized_url: parsed.into(),
        fallback_title,
        is_playlist,
    })
}

fn has_explicit_scheme(raw: &str) -> bool {
    let prefix = raw.split(['/', '?', '#']).next().unwrap_or("");
    if let Some((scheme, _)) = prefix.split_once(':') {
        !scheme.is_empty()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
            && scheme.as_bytes()[0].is_ascii_alphabetic()
    } else {
        false
    }
}

fn query_param(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, v)| k == key && !v.trim().is_empty())
        .map(|(_, v)| v.into_owned())
}

fn extract_video_id(url: &Url, host: &str) -> Option<String> {
    if host == "youtu.be" || host == "www.youtu.be" {
        return first_non_empty_segment(url);
    }

    if let Some(v) = query_param(url, "v") {
        return Some(v);
    }

    let mut segments = url.path_segments()?.filter(|s| !s.is_empty());
    let first = segments.next()?;
    if matches!(first, "shorts" | "live" | "embed") {
        return segments.next().map(str::to_owned);
    }

    None
}

fn first_non_empty_segment(url: &Url) -> Option<String> {
    url.path_segments()?
        .find(|s| !s.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_watch_url() {
        let link = parse_youtube_url("https://www.youtube.com/watch?v=jfKfPfyJRdk").unwrap();
        assert_eq!(
            link.normalized_url,
            "https://www.youtube.com/watch?v=jfKfPfyJRdk"
        );
        assert_eq!(link.fallback_title, "YouTube (jfKfPfyJRdk)");
        assert!(!link.is_playlist);
    }

    #[test]
    fn parses_short_youtu_be_url_without_scheme() {
        let link = parse_youtube_url("  youtu.be/dQw4w9WgXcQ?t=42  ").unwrap();
        assert_eq!(link.normalized_url, "https://youtu.be/dQw4w9WgXcQ?t=42");
        assert_eq!(link.fallback_title, "YouTube (dQw4w9WgXcQ)");
        assert!(!link.is_playlist);
    }

    #[test]
    fn parses_live_and_shorts_and_music_urls() {
        let live = parse_youtube_url("https://youtube.com/live/4xDzrJKXOOY").unwrap();
        assert_eq!(live.fallback_title, "YouTube (4xDzrJKXOOY)");

        let shorts = parse_youtube_url("https://www.youtube.com/shorts/abc123XYZ").unwrap();
        assert_eq!(shorts.fallback_title, "YouTube (abc123XYZ)");

        let music = parse_youtube_url("https://music.youtube.com/watch?v=xyz987").unwrap();
        assert_eq!(music.fallback_title, "YouTube (xyz987)");
    }

    #[test]
    fn parses_playlist_url() {
        let link = parse_youtube_url("https://www.youtube.com/playlist?list=PL12345").unwrap();
        assert!(link.is_playlist);
        assert_eq!(link.fallback_title, "Playlist (PL12345)");
    }

    #[test]
    fn rejects_empty_invalid_and_non_youtube_urls() {
        assert_eq!(parse_youtube_url("   "), Err(UrlError::Empty));
        assert_eq!(
            parse_youtube_url("file:///etc/passwd"),
            Err(UrlError::UnsupportedScheme)
        );
        assert_eq!(
            parse_youtube_url("https://example.com/watch?v=123"),
            Err(UrlError::UnsupportedHost)
        );
        assert_eq!(
            parse_youtube_url("https://www.youtube.com/"),
            Err(UrlError::MissingMediaId)
        );
    }

    #[test]
    fn preserves_video_id_case_with_uppercase_host_and_hybrid_playlist_param() {
        let link =
            parse_youtube_url("HTTPS://WWW.YOUTUBE.COM/watch?v=AbC123xYz&list=PL999").unwrap();
        assert!(!link.is_playlist);
        assert_eq!(link.fallback_title, "YouTube (AbC123xYz)");
        assert_eq!(
            link.normalized_url,
            "https://www.youtube.com/watch?v=AbC123xYz&list=PL999"
        );
    }

    #[test]
    fn rejects_mpv_flag_injection_and_dangerous_schemes() {
        for payload in [
            "--script=/tmp/evil.lua",
            "-v",
            "--ytdl-raw-options=exec=touch /tmp/pwned",
            "https://youtube.com.evil.com/watch?v=abc",
        ] {
            assert!(
                parse_youtube_url(payload).is_err(),
                "payload should be rejected: {payload}"
            );
        }
        assert_eq!(
            parse_youtube_url("javascript:alert(1)"),
            Err(UrlError::UnsupportedScheme)
        );
        assert_eq!(
            parse_youtube_url("data:text/html,<h1>hi</h1>"),
            Err(UrlError::UnsupportedScheme)
        );
    }
}
