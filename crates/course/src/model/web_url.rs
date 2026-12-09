use super::objects::is_valid_web_url;

/// Normalizes a pasted web-object address or `<iframe>` embed snippet into a
/// clean `https://` URL, rewriting common YouTube, Vimeo, and Google Drive /
/// Docs / Sheets / Slides links into their embeddable equivalents.
///
/// Returns `None` if the input is empty, is an HTML snippet without a valid
/// `src` attribute, uses a non-`https://` scheme, or fails `is_valid_web_url`.
#[must_use]
pub fn normalize_web_url(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let candidate = if contains_ascii_ignore_case(trimmed, "<iframe") || trimmed.starts_with('<') {
        extract_iframe_src(trimmed)?
    } else {
        trimmed.to_owned()
    };

    let candidate = candidate.trim();
    let rest = strip_https_prefix(candidate)?;
    let normalized = format!("https://{rest}");
    if !is_valid_web_url(&normalized) {
        return None;
    }

    let out = rewrite_known_embed_url(rest).unwrap_or(normalized);
    is_valid_web_url(&out).then_some(out)
}

/// The video host a web-object address points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoHost {
    /// `youtube.com` or `youtube-nocookie.com` (and their `www.` forms).
    YouTube,
    /// `vimeo.com` or `player.vimeo.com`.
    Vimeo,
}

/// Splits an `https://` address into its lowercase host and the path, query and
/// fragment that follow. A host with user info or a port is not recognised.
fn split_https_host(url: &str) -> Option<(String, &str)> {
    let rest = strip_https_prefix(url.trim())?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    if authority.is_empty() || authority.contains(['@', ':']) {
        return None;
    }
    Some((authority.to_ascii_lowercase(), tail))
}

/// Which known video host `url` points at, matching the exact host names only
/// (look-alikes such as `youtube.com.evil.test` are not video hosts).
#[must_use]
pub fn video_host(url: &str) -> Option<VideoHost> {
    let (host, _) = split_https_host(url)?;
    match host.as_str() {
        "youtube.com" | "www.youtube.com" | "youtube-nocookie.com" | "www.youtube-nocookie.com" => {
            Some(VideoHost::YouTube)
        }
        "vimeo.com" | "www.vimeo.com" | "player.vimeo.com" => Some(VideoHost::Vimeo),
        _ => None,
    }
}

/// The `referrerpolicy` the player gives a web-object iframe. Video hosts need
/// to see where they are embedded (YouTube refuses embeds with no referrer), so
/// they get `strict-origin-when-cross-origin`; every other address keeps
/// `no-referrer`.
#[must_use]
pub fn embed_referrer_policy(url: &str) -> &'static str {
    if video_host(url).is_some() {
        "strict-origin-when-cross-origin"
    } else {
        "no-referrer"
    }
}

/// The YouTube video id of an embed address (`/embed/<id>`), if it has one.
#[must_use]
pub fn youtube_embed_id(url: &str) -> Option<String> {
    if video_host(url) != Some(VideoHost::YouTube) {
        return None;
    }
    let (_, tail) = split_https_host(url)?;
    let path = tail.split(['?', '#']).next()?;
    let id = path.strip_prefix("/embed/")?.split('/').next()?;
    (is_valid_youtube_id(id) && !id.eq_ignore_ascii_case("videoseries")).then(|| id.to_owned())
}

/// The normal watch page for a video embed address, used when the embed cannot
/// play (a course opened from disk has no referrer). `None` for anything that
/// is not a recognised YouTube or Vimeo embed.
#[must_use]
pub fn video_watch_url(embed_url: &str) -> Option<String> {
    let (host, tail) = split_https_host(embed_url)?;
    match video_host(embed_url)? {
        VideoHost::YouTube => {
            let id = youtube_embed_id(embed_url)?;
            let query = tail
                .split_once('?')
                .map(|(_, q)| q.split('#').next().unwrap_or(q));
            let start = query
                .and_then(|q| find_query_param(q, "start"))
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|&s| s > 0);
            Some(match start {
                Some(s) => format!("https://www.youtube.com/watch?v={id}&t={s}s"),
                None => format!("https://www.youtube.com/watch?v={id}"),
            })
        }
        VideoHost::Vimeo => {
            let path = tail.split(['?', '#']).next()?;
            let id = if host == "player.vimeo.com" {
                path.strip_prefix("/video/")?.split('/').next()?
            } else {
                path.strip_prefix('/')?.split('/').next()?
            };
            (!id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_digit()))
                .then(|| format!("https://vimeo.com/{id}"))
        }
    }
}

fn contains_ascii_ignore_case(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return false;
    }
    h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

fn strip_https_prefix(url: &str) -> Option<&str> {
    let prefix = url.get(..8)?;
    prefix.eq_ignore_ascii_case("https://").then(|| &url[8..])
}

/// Finds the opening `<iframe ...>` tag and extracts its `src` attribute value
/// (ignoring `data-src`, `srcdoc`, etc.), decoding basic HTML entities.
fn extract_iframe_src(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let tag_len = b"<iframe".len();
    let mut start = None;

    for (i, window) in bytes.windows(tag_len).enumerate() {
        if window.eq_ignore_ascii_case(b"<iframe") {
            let next = bytes.get(i + tag_len).copied();
            if next.is_some_and(|b| b.is_ascii_whitespace() || b == b'>' || b == b'/') {
                start = Some(i + tag_len);
                break;
            }
        }
    }

    let mut i = start?;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' {
            break;
        }
        if bytes[i] == b'/' {
            i += 1;
            continue;
        }

        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = input.get(name_start..i)?;

        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }

        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let raw_val = if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote = bytes[i];
                i += 1;
                let val_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                if i >= bytes.len() {
                    return None;
                }
                let val = input.get(val_start..i)?;
                i += 1;
                val
            } else {
                let val_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                input.get(val_start..i)?
            };

            if name.eq_ignore_ascii_case("src") {
                let decoded = decode_html_entities(raw_val);
                let trimmed = decoded.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_owned());
                }
                return None;
            }
        }
    }

    None
}

fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(tail) = strip_prefix_ascii_ignore_case(after, "&amp;") {
            out.push('&');
            rest = tail;
        } else if let Some(tail) = after.strip_prefix("&#38;") {
            out.push('&');
            rest = tail;
        } else if let Some(tail) = strip_prefix_ascii_ignore_case(after, "&#x26;") {
            out.push('&');
            rest = tail;
        } else {
            out.push('&');
            rest = &after[1..];
        }
    }
    out.push_str(rest);
    out
}

fn strip_prefix_ascii_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

fn rewrite_known_embed_url(rest: &str) -> Option<String> {
    let (before_frag, frag) = match rest.split_once('#') {
        Some((a, b)) => (a, Some(b)),
        None => (rest, None),
    };
    let (authority_path, query) = match before_frag.split_once('?') {
        Some((a, b)) => (a, Some(b)),
        None => (before_frag, None),
    };
    let (authority, path) = match authority_path.split_once('/') {
        Some((h, p)) => (h, p),
        None => (authority_path, ""),
    };

    let host = authority.to_ascii_lowercase();
    let trimmed_path = path.trim_end_matches('/');

    if let Some(youtube_url) = rewrite_youtube(&host, trimmed_path, query, frag) {
        return Some(youtube_url);
    }
    if let Some(vimeo_url) = rewrite_vimeo(&host, trimmed_path) {
        return Some(vimeo_url);
    }
    if let Some(google_url) = rewrite_google(&host, trimmed_path) {
        return Some(google_url);
    }

    None
}

fn rewrite_youtube(
    host: &str,
    trimmed_path: &str,
    query: Option<&str>,
    frag: Option<&str>,
) -> Option<String> {
    let id = match host {
        "youtu.be" | "www.youtu.be" => {
            let first = trimmed_path.split('/').next()?;
            is_valid_youtube_id(first).then_some(first)?
        }
        "youtube.com" | "www.youtube.com" | "m.youtube.com" => {
            if trimmed_path == "watch" {
                let v = query.and_then(|q| find_query_param(q, "v"))?;
                is_valid_youtube_id(v).then_some(v)?
            } else if let Some(rest) = trimmed_path.strip_prefix("shorts/") {
                let id = rest.split('/').next()?;
                is_valid_youtube_id(id).then_some(id)?
            } else {
                let rest = trimmed_path.strip_prefix("embed/")?;
                let id = rest.split('/').next()?;
                if id.eq_ignore_ascii_case("videoseries") {
                    return None;
                }
                is_valid_youtube_id(id).then_some(id)?
            }
        }
        "youtube-nocookie.com" | "www.youtube-nocookie.com" => {
            let rest = trimmed_path.strip_prefix("embed/")?;
            let id = rest.split('/').next()?;
            if id.eq_ignore_ascii_case("videoseries") {
                return None;
            }
            is_valid_youtube_id(id).then_some(id)?
        }
        _ => return None,
    };

    let start_secs = query
        .and_then(|q| {
            find_query_param(q, "start")
                .and_then(parse_youtube_time)
                .or_else(|| find_query_param(q, "t").and_then(parse_youtube_time))
        })
        .or_else(|| {
            frag.and_then(|f| find_query_param(f, "t"))
                .and_then(parse_youtube_time)
        });

    match start_secs {
        Some(secs) => Some(format!(
            "https://www.youtube-nocookie.com/embed/{id}?start={secs}"
        )),
        None => Some(format!("https://www.youtube-nocookie.com/embed/{id}")),
    }
}

fn rewrite_vimeo(host: &str, trimmed_path: &str) -> Option<String> {
    if !matches!(host, "vimeo.com" | "www.vimeo.com") {
        return None;
    }
    if trimmed_path.is_empty()
        || trimmed_path.len() > 32
        || !trimmed_path.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(format!("https://player.vimeo.com/video/{trimmed_path}"))
}

fn rewrite_google(host: &str, trimmed_path: &str) -> Option<String> {
    let mut parts = trimmed_path.split('/');
    match host {
        "drive.google.com" => {
            let (p0, p1, id, action, extra) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            );
            if p0 == Some("file")
                && p1 == Some("d")
                && extra.is_none()
                && matches!(action, Some("view" | "edit"))
                && let Some(id) = id
                && is_valid_google_id(id)
            {
                return Some(format!("https://drive.google.com/file/d/{id}/preview"));
            }
            None
        }
        "docs.google.com" => {
            let (kind, p1, id, action, extra) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            );
            if let Some(kind @ ("document" | "spreadsheets" | "presentation")) = kind
                && p1 == Some("d")
                && action == Some("edit")
                && extra.is_none()
                && let Some(id) = id
                && is_valid_google_id(id)
            {
                return Some(format!("https://docs.google.com/{kind}/d/{id}/preview"));
            }
            None
        }
        _ => None,
    }
}

fn find_query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
        {
            return Some(v);
        }
    }
    None
}

fn is_valid_youtube_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_valid_google_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn parse_youtube_time(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if s.bytes().all(|b| b.is_ascii_digit()) {
        return s.parse::<u64>().ok();
    }

    let mut total: u64 = 0;
    let mut current: Option<u64> = None;
    for b in s.bytes() {
        if b.is_ascii_digit() {
            let digit = u64::from(b - b'0');
            current = Some(
                current
                    .unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(digit),
            );
        } else {
            let val = current.take()?;
            let mult = match b {
                b'h' | b'H' => 3600,
                b'm' | b'M' => 60,
                b's' | b'S' => 1,
                _ => return None,
            };
            total = total.saturating_add(val.saturating_mul(mult));
        }
    }

    if current.is_some() {
        return None;
    }
    Some(total)
}
