//! Clipboard monitor: notices copied download links (by file extension) and magnet links.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(feature = "clipboard")]
use std::time::Duration;

/// Extract downloadable URLs from clipboard text.
///
/// A URL qualifies when its path ends with one of `extensions`, or it is a magnet link.
/// At most 200 URLs are returned (pasting a huge list is the batch dialog's job).
pub fn extract_urls(text: &str, extensions: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for token in
        text.split(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '<' || c == '>')
    {
        let token = token.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '[' | ']'));
        if token.starts_with("magnet:?") {
            out.push(token.to_string());
        } else if (token.starts_with("http://")
            || token.starts_with("https://")
            || token.starts_with("ftp://"))
            && url::Url::parse(token).is_ok()
        {
            if is_youtube_video(token) || is_telegram_post(token) || crate::hosters::detect(token).is_some() {
                out.push(token.to_string());
                if out.len() >= 200 {
                    break;
                }
                continue;
            }
            let path = token.split(['?', '#']).next().unwrap_or("");
            let last = path.rsplit('/').next().unwrap_or("");
            if let Some((_, ext)) = last.rsplit_once('.')
                && extensions.iter().any(|e| extension_matches(e, ext))
            {
                out.push(token.to_string());
            }
        }
        if out.len() >= 200 {
            break;
        }
    }
    out.dedup();
    out
}

/// Destino: a link to a YouTube video (watch, Shorts, live or youtu.be), as "Copy link address"
/// gives it. Copying one opens the download window with the qualities.
pub fn is_youtube_video(link: &str) -> bool {
    let Ok(u) = url::Url::parse(link) else {
        return false;
    };
    if !matches!(u.scheme(), "http" | "https") {
        return false;
    }
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .or_else(|| host.strip_prefix("music."))
        .unwrap_or(&host);
    let mut segments = u.path_segments().into_iter().flatten().filter(|s| !s.is_empty());
    let first = segments.next().unwrap_or("");
    let second = segments.next().unwrap_or("");
    let id = |s: &str| s.len() >= 6 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    match host {
        "youtu.be" => id(first),
        "youtube.com" | "youtube-nocookie.com" => match first {
            "watch" => u.query_pairs().any(|(k, v)| k == "v" && id(&v)),
            "shorts" | "live" | "embed" => id(second),
            _ => false,
        },
        _ => false,
    }
}

/// Destino: a post of a public Telegram channel (`t.me/canal/123`): its video downloads like
/// a YouTube one.
pub fn is_telegram_post(link: &str) -> bool {
    let Ok(u) = url::Url::parse(link) else {
        return false;
    };
    if !matches!(u.scheme(), "http" | "https") {
        return false;
    }
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    if !matches!(host.trim_start_matches("www."), "t.me" | "telegram.me") {
        return false;
    }
    let segs: Vec<&str> = u.path_segments().into_iter().flatten().filter(|s| !s.is_empty()).collect();
    // t.me/canal/123 and t.me/s/canal/123 (the web preview); not t.me/c/… (private groups).
    let segs = match segs.as_slice() {
        ["s", rest @ ..] => rest.to_vec(),
        other => other.to_vec(),
    };
    matches!(segs.as_slice(), [channel, post]
        if *channel != "c" && *channel != "joinchat" && !channel.starts_with('+')
            && channel.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !post.is_empty() && post.chars().all(|c| c.is_ascii_digit()))
}

/// The address yt-dlp knows a Telegram post by: `https://t.me/canal/123` (also for
/// `t.me/s/canal/123` and `telegram.me/…`).
pub fn telegram_post_url(link: &str) -> Option<String> {
    if !is_telegram_post(link) {
        return None;
    }
    let u = url::Url::parse(link).ok()?;
    let segs: Vec<&str> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    let segs = if segs.first() == Some(&"s") { &segs[1..] } else { &segs[..] };
    Some(format!("https://t.me/{}/{}", segs[0], segs[1]))
}

/// One entry of the captured extensions: a name (`zip`) or, as in the browser extension, a
/// pattern with `*` / `?` (`0??` for split archives, #277).
fn extension_matches(entry: &str, ext: &str) -> bool {
    if entry.contains(['*', '?']) {
        crate::manager::wildcard(entry, ext)
    } else {
        entry.eq_ignore_ascii_case(ext)
    }
}

/// Background clipboard poller. Dropping the handle stops it.
pub struct ClipboardMonitor {
    stop: Arc<AtomicBool>,
}

impl ClipboardMonitor {
    /// Spawn the poller. `extensions` is re-read on every change so settings apply live.
    pub fn spawn<E, F>(extensions: E, on_urls: F) -> Self
    where
        E: Fn() -> Option<Vec<String>> + Send + 'static,
        F: Fn(Vec<String>) + Send + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::Builder::new()
            .name("prism-clipboard".into())
            .spawn(move || {
                #[cfg(not(feature = "clipboard"))]
                {
                    let _ = (&flag, &extensions, &on_urls);
                    tracing::info!("clipboard watching is not part of this build");
                }
                #[cfg(feature = "clipboard")]
                watch(flag, extensions, on_urls);
            })
            .ok();
        Self { stop }
    }
}

#[cfg(feature = "clipboard")]
fn watch<E, F>(flag: Arc<AtomicBool>, extensions: E, on_urls: F)
where
    E: Fn() -> Option<Vec<String>> + Send + 'static,
    F: Fn(Vec<String>) + Send + 'static,
{
    {
        {
                let Ok(mut clipboard) = arboard::Clipboard::new() else {
                    tracing::warn!("clipboard unavailable; monitor disabled");
                    return;
                };
                // Ignore whatever is on the clipboard at startup.
                let mut last = clipboard.get_text().unwrap_or_default();
                let mut stamp = change_stamp();
                while !flag.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(700));
                    // Only read the contents after the system says they changed, and never
                    // read what password managers mark as concealed.
                    let now = change_stamp();
                    if now.is_some() && now == stamp {
                        continue;
                    }
                    if is_concealed() {
                        stamp = now;
                        continue;
                    }
                    // Another app may hold the clipboard for a moment: retry on the next tick.
                    let Ok(text) = clipboard.get_text() else {
                        continue;
                    };
                    stamp = now;
                    if text == last {
                        continue;
                    }
                    last = text;
                    // `None` means monitoring is switched off in settings right now.
                    let Some(exts) = extensions() else { continue };
                    let urls = extract_urls(&last, &exts);
                    if !urls.is_empty() {
                        on_urls(urls);
                    }
                }
        }
    }
}

/// A counter the OS bumps on every clipboard change (`None`: not available, read every time).
#[cfg_attr(not(feature = "clipboard"), allow(dead_code))]
#[cfg(windows)]
#[cfg_attr(not(feature = "clipboard"), allow(dead_code))]
fn change_stamp() -> Option<i64> {
    // SAFETY: no arguments; returns 0 when the caller has no window station access.
    let n = unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() };
    (n != 0).then_some(n as i64)
}

#[cfg(target_os = "macos")]
#[allow(unused_unsafe)]
#[cfg_attr(not(feature = "clipboard"), allow(dead_code))]
fn change_stamp() -> Option<i64> {
    let pb = unsafe { objc2_app_kit::NSPasteboard::generalPasteboard() };
    Some(unsafe { pb.changeCount() } as i64)
}

#[cfg(not(any(windows, target_os = "macos")))]
#[cfg_attr(not(feature = "clipboard"), allow(dead_code))]
fn change_stamp() -> Option<i64> {
    None
}

/// Content marked secret by password managers (nspasteboard.org / Windows exclusion format).
#[cfg(windows)]
#[cfg_attr(not(feature = "clipboard"), allow(dead_code))]
fn is_concealed() -> bool {
    use windows_sys::Win32::System::DataExchange::{
        IsClipboardFormatAvailable, RegisterClipboardFormatW,
    };
    let name: Vec<u16> = "ExcludeClipboardContentFromMonitorProcessing\0"
        .encode_utf16()
        .collect();
    // SAFETY: NUL-terminated UTF-16 string; both calls only query clipboard metadata.
    unsafe {
        let fmt = RegisterClipboardFormatW(name.as_ptr());
        fmt != 0 && IsClipboardFormatAvailable(fmt) != 0
    }
}

#[cfg(target_os = "macos")]
#[allow(unused_unsafe)]
#[cfg_attr(not(feature = "clipboard"), allow(dead_code))]
fn is_concealed() -> bool {
    let pb = unsafe { objc2_app_kit::NSPasteboard::generalPasteboard() };
    let Some(types) = (unsafe { pb.types() }) else {
        return false;
    };
    types.iter().any(|t| {
        let t = t.to_string();
        t == "org.nspasteboard.ConcealedType" || t == "org.nspasteboard.TransientType"
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
#[cfg_attr(not(feature = "clipboard"), allow(dead_code))]
fn is_concealed() -> bool {
    false
}

impl Drop for ClipboardMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_matching_links() {
        let exts = vec!["zip".to_string(), "mp4".to_string()];
        let text = "see https://ex.com/a.zip, and (https://ex.com/v.MP4?x=1) not https://ex.com/page.html \
                    magnet:?xt=urn:btih:abc";
        assert_eq!(
            extract_urls(text, &exts),
            vec![
                "https://ex.com/a.zip",
                "https://ex.com/v.MP4?x=1",
                "magnet:?xt=urn:btih:abc"
            ]
        );
        assert!(extract_urls("hello world", &exts).is_empty());
    }

    /// Destino: "Copy link address" on a YouTube video opens the download window.
    #[test]
    fn a_copied_youtube_video_link_is_taken() {
        let exts = vec!["zip".to_string()];
        for link in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?v=dQw4w9WgXcQ&list=PL123&index=2",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ&t=42s",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?si=abc",
            "https://www.youtube.com/shorts/aBcDeF12345",
            "https://www.youtube.com/live/aBcDeF12345",
        ] {
            assert_eq!(extract_urls(link, &exts), vec![link], "{link}");
        }
        for not_video in [
            "https://www.youtube.com/",
            "https://www.youtube.com/@canal",
            "https://www.youtube.com/results?search_query=musica",
            "https://www.youtube.com/playlist?list=PL123",
            "https://www.youtube.com/watch",
            "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
            "youtube.com/watch?v=dQw4w9WgXcQ",
        ] {
            assert!(extract_urls(not_video, &exts).is_empty(), "{not_video}");
        }
    }

    /// Destino: a public Telegram post opens the video window too.
    #[test]
    fn a_copied_telegram_post_link_is_taken() {
        let exts = vec!["zip".to_string()];
        for link in ["https://t.me/canalpublico/1234", "https://t.me/s/canalpublico/1234", "https://telegram.me/canal_2/9?single"] {
            assert_eq!(extract_urls(link, &exts), vec![link], "{link}");
        }
        // Destino: links to file-sharing sites too.
        for link in ["https://drive.google.com/file/d/1KSic4sXyF3hTgQbGijMpa3D3TGJUU097/view?usp=sharing", "https://mega.nz/file/AbCdEfGh#KEYkeyKEY", "https://www.mediafire.com/file/78hr88aajwcde2q/apostila.pdf/file"] {
            assert_eq!(extract_urls(link, &exts), vec![link], "{link}");
        }
        assert_eq!(telegram_post_url("https://t.me/s/canalpublico/1234").as_deref(), Some("https://t.me/canalpublico/1234"));
        assert_eq!(telegram_post_url("https://telegram.me/canal_2/9?single").as_deref(), Some("https://t.me/canal_2/9"));
        for not_post in ["https://t.me/canalpublico", "https://t.me/c/123456/789", "https://t.me/+AbCdEf", "https://t.me/joinchat/abc", "https://t.me/canal/abc"] {
            assert!(extract_urls(not_post, &exts).is_empty(), "{not_post}");
        }
    }

    /// Patterns work as in the browser extension: `0??` takes the parts of a split archive (#277).
    #[test]
    fn a_pattern_takes_split_archive_parts() {
        let exts = vec!["0??".to_string(), "zip".to_string()];
        let text = "https://ex.com/big.7z.001 https://ex.com/big.7z.002 https://ex.com/big.7z.1 https://ex.com/a.0123 https://ex.com/b.ZIP";
        assert_eq!(
            extract_urls(text, &exts),
            vec![
                "https://ex.com/big.7z.001",
                "https://ex.com/big.7z.002",
                "https://ex.com/b.ZIP"
            ]
        );
    }
}
