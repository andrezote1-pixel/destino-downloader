//! Destino: links to file-sharing sites (Google Drive, MediaFire, Mega, Pixeldrain, Dropbox).
//!
//! A link to such a site opens a web page, not the file. Like JDownloader's host plugins, this
//! finds the real file (or every file of a shared folder) so the download is the file itself.
//! Mega's files come encrypted: the key travels in the link (after `#`), and Destino decrypts
//! the file itself once it is downloaded ([`mega_decrypt_file`]).

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use serde_json::Value;

/// A file-sharing link Destino knows how to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    DriveFile(String),
    DriveFolder(String),
    /// A Google Docs document, spreadsheet or presentation: (`document`|`spreadsheets`|`presentation`, id).
    GoogleDoc(&'static str, String),
    MediafireFile(String),
    MediafireFolder(String),
    PixeldrainFile(String),
    PixeldrainList(String),
    Dropbox(String),
    MegaFile { handle: String, key: String },
    MegaFolder { handle: String, key: String, file: Option<String> },
}

/// A file found behind a link.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// What to download.
    pub url: String,
    pub name: Option<String>,
    pub size: Option<u64>,
    /// Mega: the file's key (hex), to decrypt it once downloaded.
    pub mega_key: Option<String>,
}

/// What a link holds: one file, or the files of a folder (`title` = the folder's name).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resolved {
    pub title: Option<String>,
    pub files: Vec<Found>,
}

fn segments(u: &url::Url) -> Vec<String> {
    u.path_segments()
        .map(|s| s.filter(|x| !x.is_empty()).map(str::to_string).collect())
        .unwrap_or_default()
}

fn is_id(s: &str) -> bool {
    s.len() >= 8 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Which file-sharing link this is (`None` for any other address).
pub fn detect(link: &str) -> Option<Link> {
    let u = url::Url::parse(link.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let host = u.host_str()?.to_ascii_lowercase();
    let host = host.trim_start_matches("www.");
    let segs = segments(&u);
    let seg = |i: usize| segs.get(i).map(String::as_str).unwrap_or("");
    let query = |k: &str| u.query_pairs().find(|(q, _)| q == k).map(|(_, v)| v.into_owned());
    match host {
        "drive.google.com" | "docs.google.com" if seg(0) == "file" && seg(1) == "d" && is_id(seg(2)) => Some(Link::DriveFile(seg(2).into())),
        // An address that already says "confirm" (Drive's own "download anyway") is the file.
        "drive.google.com" | "drive.usercontent.google.com" | "docs.google.com"
            if matches!(seg(0), "uc" | "open" | "download") && query("confirm").is_none() =>
        {
            query("id").filter(|i| is_id(i)).map(Link::DriveFile)
        }
        "drive.google.com" => {
            // /drive/folders/ID, /drive/u/0/folders/ID, /embeddedfolderview?id=ID
            if let Some(i) = segs.iter().position(|s| s == "folders") {
                return segs.get(i + 1).filter(|s| is_id(s)).map(|s| Link::DriveFolder(s.clone()));
            }
            if seg(0) == "embeddedfolderview" {
                return query("id").filter(|i| is_id(i)).map(Link::DriveFolder);
            }
            None
        }
        "docs.google.com" => {
            let kind = match seg(0) {
                "document" => "document",
                "spreadsheets" => "spreadsheets",
                "presentation" => "presentation",
                _ => return None,
            };
            (seg(1) == "d" && is_id(seg(2))).then(|| Link::GoogleDoc(kind, seg(2).into()))
        }
        "mediafire.com" => match seg(0) {
            "file" | "file_premium" | "view" if !seg(1).is_empty() => Some(Link::MediafireFile(link.trim().to_string())),
            "folder" if !seg(1).is_empty() => Some(Link::MediafireFolder(seg(1).into())),
            _ => {
                // https://www.mediafire.com/?quickkey
                let q = u.query().unwrap_or("");
                (segs.is_empty() && q.len() >= 10 && !q.contains('=')).then(|| Link::MediafireFile(link.trim().to_string()))
            }
        },
        "pixeldrain.com" | "pixeldrain.net" => match seg(0) {
            "u" if !seg(1).is_empty() => Some(Link::PixeldrainFile(seg(1).into())),
            "l" if !seg(1).is_empty() => Some(Link::PixeldrainList(seg(1).into())),
            "api" if seg(1) == "file" && !seg(2).is_empty() => Some(Link::PixeldrainFile(seg(2).into())),
            _ => None,
        },
        "dropbox.com" if matches!(seg(0), "s" | "scl" | "sh") => Some(Link::Dropbox(link.trim().to_string())),
        "mega.nz" | "mega.co.nz" | "mega.io" => {
            let frag = u.fragment().unwrap_or("");
            match seg(0) {
                "file" if !seg(1).is_empty() && !frag.is_empty() => Some(Link::MegaFile { handle: seg(1).into(), key: frag.into() }),
                "folder" if !seg(1).is_empty() && !frag.is_empty() => {
                    // /folder/H#KEY/file/SUB
                    let mut parts = frag.split('/');
                    let key = parts.next().unwrap_or("").to_string();
                    let file = match (parts.next(), parts.next()) {
                        (Some("file"), Some(f)) if !f.is_empty() => Some(f.to_string()),
                        _ => None,
                    };
                    Some(Link::MegaFolder { handle: seg(1).into(), key, file })
                }
                _ => {
                    // legacy #!HANDLE!KEY and #F!HANDLE!KEY
                    let mut p = frag.split('!');
                    match (p.next(), p.next(), p.next()) {
                        (Some(""), Some(h), Some(k)) => Some(Link::MegaFile { handle: h.into(), key: k.into() }),
                        (Some("F"), Some(h), Some(k)) => Some(Link::MegaFolder { handle: h.into(), key: k.into(), file: None }),
                        _ => None,
                    }
                }
            }
        }
        _ => None,
    }
}

/// The site's name, for messages.
pub fn site_name(link: &Link) -> &'static str {
    match link {
        Link::DriveFile(_) | Link::DriveFolder(_) => "Google Drive",
        Link::GoogleDoc(..) => "Google Docs",
        Link::MediafireFile(_) | Link::MediafireFolder(_) => "MediaFire",
        Link::PixeldrainFile(_) | Link::PixeldrainList(_) => "Pixeldrain",
        Link::Dropbox(_) => "Dropbox",
        Link::MegaFile { .. } | Link::MegaFolder { .. } => "Mega",
    }
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0 Safari/537.36")
        .timeout(Duration::from_secs(30))
        .cookie_store(true)
        .build()?)
}

/// Finds the file (or the folder's files) behind a link.
pub async fn resolve(link: &Link) -> Result<Resolved> {
    let c = client()?;
    match link {
        Link::DriveFile(id) => Ok(one(drive_file(&c, id).await?)),
        Link::DriveFolder(id) => drive_folder(&c, id).await,
        Link::GoogleDoc(kind, id) => {
            let url = match *kind {
                "document" => format!("https://docs.google.com/document/d/{id}/export?format=docx"),
                "spreadsheets" => format!("https://docs.google.com/spreadsheets/d/{id}/export?format=xlsx"),
                _ => format!("https://docs.google.com/presentation/d/{id}/export/pptx"),
            };
            Ok(one(Found { url, ..Default::default() }))
        }
        Link::MediafireFile(page) => Ok(one(mediafire_file(&c, page).await?)),
        Link::MediafireFolder(key) => mediafire_folder(&c, key).await,
        Link::PixeldrainFile(id) => Ok(one(Found {
            url: format!("https://pixeldrain.com/api/file/{id}?download"),
            ..Default::default()
        })),
        Link::PixeldrainList(id) => pixeldrain_list(&c, id).await,
        Link::Dropbox(page) => Ok(one(Found { url: dropbox_direct(page), ..Default::default() })),
        Link::MegaFile { handle, key } => Ok(one(mega_file(&c, handle, key).await?)),
        Link::MegaFolder { handle, key, file } => mega_folder(&c, handle, key, file.as_deref()).await,
    }
}

fn one(f: Found) -> Resolved {
    Resolved { title: None, files: vec![f] }
}

// ----- Google Drive ---------------------------------------------------------------------

async fn drive_file(c: &reqwest::Client, id: &str) -> Result<Found> {
    let first = format!("https://drive.usercontent.google.com/download?id={id}&export=download");
    let resp = c.get(&first).send().await?;
    let status = resp.status();
    if resp.url().host_str().is_some_and(|h| h.contains("accounts.google")) {
        bail!("o arquivo do Google Drive é privado (só abre com a sua conta). Abri a página do arquivo no navegador: clique em Baixar lá e o Destino pega o download");
    }
    if status.as_u16() == 404 {
        bail!("o arquivo não existe mais no Google Drive");
    }
    let is_html = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/html"));
    if !is_html {
        // A small file comes straight away.
        return Ok(Found { url: first, ..Default::default() });
    }
    let html = resp.text().await?;
    drive_confirm_url(&html, id)
        .map(|url| Found { url, ..Default::default() })
        .ok_or_else(|| {
            if html.contains("Too many users") || html.contains("excedeu") || html.contains("quota") {
                anyhow!("o Google Drive bloqueou downloads deste arquivo por hoje (cota excedida); tente mais tarde")
            } else {
                anyhow!("o Google Drive não liberou o arquivo")
            }
        })
}

/// The "download anyway" link of Drive's "can't scan this file for viruses" page.
pub(crate) fn drive_confirm_url(html: &str, id: &str) -> Option<String> {
    let doc = scraper::Html::parse_document(html);
    let form_sel = scraper::Selector::parse("form#download-form, form[action*='download']").ok()?;
    if let Some(form) = doc.select(&form_sel).next() {
        let action = form.value().attr("action").unwrap_or("https://drive.usercontent.google.com/download");
        let input = scraper::Selector::parse("input[type=hidden][name]").ok()?;
        let pairs: Vec<(String, String)> = form
            .select(&input)
            .map(|i| (i.value().attr("name").unwrap_or("").to_string(), i.value().attr("value").unwrap_or("").to_string()))
            .collect();
        if !pairs.is_empty() {
            let mut u = url::Url::parse(action).ok()?;
            u.query_pairs_mut().clear().extend_pairs(pairs);
            return Some(u.to_string());
        }
    }
    // Older page: a link with confirm=XXXX.
    let re = regex::Regex::new(r#"href="(/uc\?export=download[^"]*confirm=[^"]+)""#).ok()?;
    if let Some(m) = re.captures(html) {
        return Some(format!("https://drive.google.com{}", m[1].replace("&amp;", "&")));
    }
    // The page loaded but has no form: asking with confirm=t usually works.
    (!html.contains("accounts.google.com")).then(|| format!("https://drive.usercontent.google.com/download?id={id}&export=download&confirm=t"))
}

async fn drive_folder(c: &reqwest::Client, id: &str) -> Result<Resolved> {
    let mut out = Resolved::default();
    // Folders inside folders, a few levels down.
    let mut pending: Vec<(String, String, u8)> = vec![(id.to_string(), String::new(), 0)];
    while let Some((folder, prefix, depth)) = pending.pop() {
        let html = c
            .get(format!("https://drive.google.com/embeddedfolderview?id={folder}"))
            .send()
            .await?
            .error_for_status()
            .context("a pasta do Google Drive não está pública")?
            .text()
            .await?;
        let (title, entries) = parse_drive_folder(&html);
        if out.title.is_none() {
            out.title = title.clone();
        }
        for (kind, eid, name) in entries {
            if kind == "folder" {
                if depth < 4 {
                    pending.push((eid, format!("{prefix}{name}/"), depth + 1));
                }
            } else {
                let f = match drive_file(c, &eid).await {
                    Ok(f) => f,
                    Err(e) => {
                        tracing::warn!("Drive: {name}: {e:#}");
                        continue;
                    }
                };
                out.files.push(Found { name: Some(format!("{prefix}{name}")), ..f });
            }
            if out.files.len() >= 500 {
                return Ok(out);
            }
        }
    }
    if out.files.is_empty() {
        bail!("a pasta do Google Drive está vazia ou não é pública");
    }
    Ok(out)
}

/// The folder's name and its entries (`file`|`folder`, id, name) from Drive's embedded view.
pub(crate) fn parse_drive_folder(html: &str) -> (Option<String>, Vec<(&'static str, String, String)>) {
    let doc = scraper::Html::parse_document(html);
    let title = scraper::Selector::parse("title")
        .ok()
        .and_then(|s| doc.select(&s).next())
        .map(|t| t.text().collect::<String>().trim().to_string())
        .filter(|t| !t.is_empty());
    let entry = scraper::Selector::parse(".flip-entry").unwrap();
    let a = scraper::Selector::parse("a[href]").unwrap();
    let name_sel = scraper::Selector::parse(".flip-entry-title").unwrap();
    let mut out = Vec::new();
    for e in doc.select(&entry) {
        let Some(href) = e.select(&a).next().and_then(|a| a.value().attr("href")) else { continue };
        let name = e.select(&name_sel).next().map(|n| n.text().collect::<String>().trim().to_string()).unwrap_or_default();
        match detect(href) {
            Some(Link::DriveFolder(id)) => out.push(("folder", id, name)),
            Some(Link::DriveFile(id)) => out.push(("file", id, name)),
            Some(Link::GoogleDoc(..)) | _ => {}
        }
    }
    (title, out)
}

// ----- MediaFire ------------------------------------------------------------------------

async fn mediafire_file(c: &reqwest::Client, page: &str) -> Result<Found> {
    let html = c.get(page).send().await?.error_for_status()?.text().await?;
    let url = mediafire_direct(&html).ok_or_else(|| {
        if html.contains("error.php") || html.contains("Invalid or Deleted File") {
            anyhow!("o arquivo foi apagado do MediaFire")
        } else {
            anyhow!("o MediaFire não mostrou o botão de download")
        }
    })?;
    Ok(Found { url, ..Default::default() })
}

/// The address of MediaFire's download button (plain or base64 in `data-scrambled-url`).
pub(crate) fn mediafire_direct(html: &str) -> Option<String> {
    let doc = scraper::Html::parse_document(html);
    let sel = scraper::Selector::parse("#downloadButton, a.input.popsok, a[aria-label='Download file']").ok()?;
    for b in doc.select(&sel) {
        if let Some(s) = b.value().attr("data-scrambled-url")
            && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(s.trim())
            && let Ok(u) = String::from_utf8(bytes)
            && u.starts_with("http")
        {
            return Some(u);
        }
        if let Some(h) = b.value().attr("href")
            && h.starts_with("http")
            && h.contains("mediafire.com")
        {
            return Some(h.to_string());
        }
    }
    let re = regex::Regex::new(r#"https?://download\d*\.mediafire\.com/[^"'\s<>]+"#).ok()?;
    re.find(html).map(|m| m.as_str().replace("&amp;", "&"))
}

async fn mediafire_folder(c: &reqwest::Client, key: &str) -> Result<Resolved> {
    let info: Value = c
        .get(format!("https://www.mediafire.com/api/1.5/folder/get_info.php?folder_key={key}&response_format=json"))
        .send()
        .await?
        .json()
        .await?;
    let title = info.pointer("/response/folder_info/name").and_then(Value::as_str).map(str::to_string);
    let mut out = Resolved { title, files: Vec::new() };
    let mut pending = vec![(key.to_string(), String::new(), 0u8)];
    while let Some((folder, prefix, depth)) = pending.pop() {
        for kind in ["files", "folders"] {
            let mut chunk = 1;
            loop {
                let v: Value = c
                    .get(format!(
                        "https://www.mediafire.com/api/1.5/folder/get_content.php?folder_key={folder}&content_type={kind}&chunk={chunk}&response_format=json"
                    ))
                    .send()
                    .await?
                    .json()
                    .await?;
                let content = v.pointer("/response/folder_content").cloned().unwrap_or_default();
                for f in content.get("files").and_then(Value::as_array).into_iter().flatten() {
                    let page = f.pointer("/links/normal_download").and_then(Value::as_str).unwrap_or_default();
                    let name = f.get("filename").and_then(Value::as_str).unwrap_or_default();
                    let size = f.get("size").and_then(|s| s.as_str().and_then(|s| s.parse().ok()).or(s.as_u64()));
                    if page.is_empty() {
                        continue;
                    }
                    match mediafire_file(c, page).await {
                        Ok(found) => out.files.push(Found { name: Some(format!("{prefix}{name}")), size, ..found }),
                        Err(e) => tracing::warn!("MediaFire: {name}: {e:#}"),
                    }
                }
                for sub in content.get("folders").and_then(Value::as_array).into_iter().flatten() {
                    let (Some(k), Some(n)) = (sub.get("folderkey").and_then(Value::as_str), sub.get("name").and_then(Value::as_str)) else { continue };
                    if depth < 4 {
                        pending.push((k.to_string(), format!("{prefix}{n}/"), depth + 1));
                    }
                }
                if content.get("more_chunks").and_then(Value::as_str) != Some("yes") || chunk > 50 {
                    break;
                }
                chunk += 1;
            }
        }
    }
    if out.files.is_empty() {
        bail!("a pasta do MediaFire está vazia ou não é pública");
    }
    Ok(out)
}

// ----- Pixeldrain, Dropbox ---------------------------------------------------------------

async fn pixeldrain_list(c: &reqwest::Client, id: &str) -> Result<Resolved> {
    let v: Value = c.get(format!("https://pixeldrain.com/api/list/{id}")).send().await?.error_for_status()?.json().await?;
    let files = v
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let fid = f.get("id")?.as_str()?;
            Some(Found {
                url: format!("https://pixeldrain.com/api/file/{fid}?download"),
                name: f.get("name").and_then(Value::as_str).map(str::to_string),
                size: f.get("size").and_then(Value::as_u64),
                mega_key: None,
            })
        })
        .collect::<Vec<_>>();
    if files.is_empty() {
        bail!("a lista do Pixeldrain está vazia");
    }
    Ok(Resolved { title: v.get("title").and_then(Value::as_str).map(str::to_string), files })
}

/// `?dl=0` (the preview page) → `?dl=1` (the file; a folder comes as one .zip).
pub(crate) fn dropbox_direct(page: &str) -> String {
    let Ok(mut u) = url::Url::parse(page) else { return page.to_string() };
    let pairs: Vec<(String, String)> = u.query_pairs().filter(|(k, _)| k != "dl" && k != "raw").map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    u.query_pairs_mut().clear().extend_pairs(pairs).append_pair("dl", "1");
    u.to_string()
}

// ----- Mega -------------------------------------------------------------------------------

const MEGA_API: &str = "https://g.api.mega.co.nz/cs";

fn b64url(s: &str) -> Result<Vec<u8>> {
    let s = s.trim().trim_end_matches('=').replace('-', "+").replace('_', "/").replace(',', "");
    base64::engine::general_purpose::STANDARD_NO_PAD.decode(s.as_bytes()).context("chave do Mega inválida")
}

fn mega_error(code: i64) -> anyhow::Error {
    match code {
        -2 => anyhow!("o link do Mega está errado"),
        -9 => anyhow!("o arquivo não existe mais no Mega"),
        -11 | -16 => anyhow!("o Mega bloqueou este arquivo"),
        -17 | -4 => anyhow!("a cota grátis de transferência do Mega acabou; tente de novo mais tarde"),
        -3 => anyhow!("o Mega está ocupado; tente de novo em instantes"),
        n => anyhow!("o Mega recusou o pedido (erro {n})"),
    }
}

async fn mega_call(c: &reqwest::Client, body: Value, folder: Option<&str>) -> Result<Value> {
    let seq: u32 = rand_u32();
    let mut url = format!("{MEGA_API}?id={seq}");
    if let Some(f) = folder {
        url.push_str(&format!("&n={f}"));
    }
    let v: Value = c.post(url).json(&Value::Array(vec![body])).send().await?.json().await?;
    match &v {
        Value::Number(n) => Err(mega_error(n.as_i64().unwrap_or(0))),
        Value::Array(a) => match a.first() {
            Some(Value::Number(n)) => Err(mega_error(n.as_i64().unwrap_or(0))),
            Some(x) => Ok(x.clone()),
            None => bail!("o Mega não respondeu"),
        },
        _ => bail!("resposta estranha do Mega"),
    }
}

fn rand_u32() -> u32 {
    let mut b = [0u8; 4];
    let _ = getrandom::fill(&mut b);
    u32::from_le_bytes(b)
}

/// A file key (32 bytes) → (AES key, nonce).
pub(crate) fn mega_file_key(raw: &[u8]) -> Result<([u8; 16], [u8; 8])> {
    if raw.len() != 32 {
        bail!("chave do Mega inválida");
    }
    let mut key = [0u8; 16];
    for i in 0..16 {
        key[i] = raw[i] ^ raw[i + 16];
    }
    let mut nonce = [0u8; 8];
    nonce.copy_from_slice(&raw[16..24]);
    Ok((key, nonce))
}

fn aes_ecb_decrypt(key: &[u8; 16], data: &mut [u8]) {
    use aes::cipher::{BlockDecrypt, KeyInit, generic_array::GenericArray};
    let c = aes::Aes128::new(GenericArray::from_slice(key));
    for block in data.chunks_exact_mut(16) {
        c.decrypt_block(GenericArray::from_mut_slice(block));
    }
}

fn aes_cbc_decrypt_zero_iv(key: &[u8; 16], data: &mut [u8]) {
    use aes::cipher::{BlockDecrypt, KeyInit, generic_array::GenericArray};
    let c = aes::Aes128::new(GenericArray::from_slice(key));
    let mut prev = [0u8; 16];
    for block in data.chunks_exact_mut(16) {
        let mut cur = [0u8; 16];
        cur.copy_from_slice(block);
        c.decrypt_block(GenericArray::from_mut_slice(block));
        for i in 0..16 {
            block[i] ^= prev[i];
        }
        prev = cur;
    }
}

/// The name in Mega's encrypted attributes (`MEGA{"n":"…"}`).
pub(crate) fn mega_name(attrs_b64: &str, key: &[u8; 16]) -> Option<String> {
    let mut a = b64url(attrs_b64).ok()?;
    a.truncate(a.len() / 16 * 16);
    aes_cbc_decrypt_zero_iv(key, &mut a);
    let s = String::from_utf8_lossy(&a);
    let json = s.strip_prefix("MEGA")?.trim_end_matches('\0');
    let v: Value = serde_json::from_str(json).ok()?;
    v.get("n").and_then(Value::as_str).map(str::to_string)
}

async fn mega_file(c: &reqwest::Client, handle: &str, key: &str) -> Result<Found> {
    let raw = b64url(key)?;
    let (aes_key, _) = mega_file_key(&raw)?;
    let v = mega_call(c, serde_json::json!({"a": "g", "g": 1, "ssl": 2, "p": handle}), None).await?;
    let url = v.get("g").and_then(Value::as_str).context("o Mega não deu o endereço do arquivo")?;
    Ok(Found {
        url: url.to_string(),
        name: v.get("at").and_then(Value::as_str).and_then(|a| mega_name(a, &aes_key)),
        size: v.get("s").and_then(Value::as_u64),
        mega_key: Some(hex::encode(&raw)),
    })
}

async fn mega_folder(c: &reqwest::Client, handle: &str, key: &str, only: Option<&str>) -> Result<Resolved> {
    let folder_key: [u8; 16] = b64url(key)?.try_into().map_err(|_| anyhow!("chave da pasta do Mega inválida"))?;
    let v = mega_call(c, serde_json::json!({"a": "f", "c": 1, "r": 1, "ca": 1}), Some(handle)).await?;
    let nodes = v.get("f").and_then(Value::as_array).cloned().unwrap_or_default();
    // Every node's key, decrypted with the folder's key; folders' names for the paths.
    struct Node {
        h: String,
        p: String,
        folder: bool,
        name: String,
        key: Vec<u8>,
        size: Option<u64>,
    }
    let mut list = Vec::new();
    for n in &nodes {
        let (Some(h), Some(t)) = (n.get("h").and_then(Value::as_str), n.get("t").and_then(Value::as_i64)) else { continue };
        let Some(k) = n.get("k").and_then(Value::as_str).and_then(|k| k.split(':').nth(1)) else { continue };
        let Ok(mut kb) = b64url(k) else { continue };
        if kb.len() % 16 != 0 {
            continue;
        }
        aes_ecb_decrypt(&folder_key, &mut kb);
        let name_key: [u8; 16] = if t == 0 {
            match mega_file_key(&kb) {
                Ok((k, _)) => k,
                Err(_) => continue,
            }
        } else {
            match kb.get(..16).and_then(|s| s.try_into().ok()) {
                Some(k) => k,
                None => continue,
            }
        };
        let name = n.get("a").and_then(Value::as_str).and_then(|a| mega_name(a, &name_key)).unwrap_or_else(|| h.to_string());
        list.push(Node {
            h: h.into(),
            p: n.get("p").and_then(Value::as_str).unwrap_or("").into(),
            folder: t == 1,
            name,
            key: kb,
            size: n.get("s").and_then(Value::as_u64),
        });
    }
    let root = list.iter().find(|n| n.folder && !list.iter().any(|o| o.h == n.p)).map(|n| n.h.clone());
    let path_of = |n: &Node| {
        let mut parts = Vec::new();
        let mut p = n.p.clone();
        for _ in 0..16 {
            if Some(&p) == root.as_ref() {
                break;
            }
            match list.iter().find(|x| x.h == p) {
                Some(x) => {
                    parts.push(x.name.clone());
                    p = x.p.clone();
                }
                None => break,
            }
        }
        parts.reverse();
        parts.into_iter().map(|s| format!("{s}/")).collect::<String>()
    };
    let title = root.as_ref().and_then(|r| list.iter().find(|n| &n.h == r)).map(|n| n.name.clone());
    let mut files = Vec::new();
    for n in list.iter().filter(|n| !n.folder) {
        if only.is_some_and(|o| o != n.h) {
            continue;
        }
        let g = mega_call(c, serde_json::json!({"a": "g", "g": 1, "ssl": 2, "n": n.h}), Some(handle)).await;
        match g {
            Ok(v) => {
                let Some(url) = v.get("g").and_then(Value::as_str) else { continue };
                files.push(Found {
                    url: url.to_string(),
                    name: Some(format!("{}{}", path_of(n), n.name)),
                    size: n.size.or(v.get("s").and_then(Value::as_u64)),
                    mega_key: Some(hex::encode(&n.key)),
                });
            }
            Err(e) => tracing::warn!("Mega: {}: {e:#}", n.name),
        }
        if files.len() >= 500 {
            break;
        }
    }
    if files.is_empty() {
        bail!("a pasta do Mega está vazia");
    }
    Ok(Resolved { title, files })
}

/// Decrypts a downloaded Mega file in place (AES-128-CTR with the key from the link).
pub fn mega_decrypt_file(path: &std::path::Path, key_hex: &str) -> Result<()> {
    use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
    use std::io::{Read, Seek, SeekFrom, Write};
    let raw = hex::decode(key_hex).context("chave do Mega")?;
    let (key, nonce) = mega_file_key(&raw)?;
    let cipher = aes::Aes128::new(GenericArray::from_slice(&key));
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut offset: u64 = 0;
    loop {
        f.seek(SeekFrom::Start(offset))?;
        let mut n = 0;
        while n < buf.len() {
            let r = f.read(&mut buf[n..])?;
            if r == 0 {
                break;
            }
            n += r;
        }
        if n == 0 {
            break;
        }
        // The buffer starts on a block boundary (1 MiB steps).
        let mut block_no = offset / 16;
        for chunk in buf[..n].chunks_mut(16) {
            let mut ctr = [0u8; 16];
            ctr[..8].copy_from_slice(&nonce);
            ctr[8..].copy_from_slice(&block_no.to_be_bytes());
            let mut ks = GenericArray::clone_from_slice(&ctr);
            cipher.encrypt_block(&mut ks);
            for (b, k) in chunk.iter_mut().zip(ks.iter()) {
                *b ^= k;
            }
            block_no += 1;
        }
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(&buf[..n])?;
        offset += n as u64;
        if n < buf.len() {
            break;
        }
    }
    f.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_site_is_recognized() {
        assert_eq!(detect("https://drive.google.com/file/d/1KSic4sXyF3hTgQbGijMpa3D3TGJUU097/view?usp=drive_link"), Some(Link::DriveFile("1KSic4sXyF3hTgQbGijMpa3D3TGJUU097".into())));
        assert_eq!(detect("https://drive.google.com/uc?export=download&id=1uMr-5b6pafMFCAYcn27q7RgPYbzSmHYx"), Some(Link::DriveFile("1uMr-5b6pafMFCAYcn27q7RgPYbzSmHYx".into())));
        assert_eq!(detect("https://drive.google.com/open?id=1uMr-5b6pafMFCAYcn27q7RgPYbzSmHYx"), Some(Link::DriveFile("1uMr-5b6pafMFCAYcn27q7RgPYbzSmHYx".into())));
        assert_eq!(detect("https://drive.google.com/drive/folders/1SZ7vVby_gfb8Isu4b-fJlSJBfqDCsCVh?usp=sharing"), Some(Link::DriveFolder("1SZ7vVby_gfb8Isu4b-fJlSJBfqDCsCVh".into())));
        assert_eq!(detect("https://drive.google.com/drive/u/0/folders/1r2VwKtNVkiQQS_atmzpG2QsG47CMsXAX"), Some(Link::DriveFolder("1r2VwKtNVkiQQS_atmzpG2QsG47CMsXAX".into())));
        assert_eq!(detect("https://docs.google.com/document/d/1AbCdEfGhIjKlMnOp/edit"), Some(Link::GoogleDoc("document", "1AbCdEfGhIjKlMnOp".into())));
        assert_eq!(detect("https://docs.google.com/spreadsheets/d/1AbCdEfGhIjKlMnOp/edit#gid=0"), Some(Link::GoogleDoc("spreadsheets", "1AbCdEfGhIjKlMnOp".into())));
        assert_eq!(detect("https://www.mediafire.com/file/78hr88aajwcde2q/apostila.pdf/file"), Some(Link::MediafireFile("https://www.mediafire.com/file/78hr88aajwcde2q/apostila.pdf/file".into())));
        assert_eq!(detect("https://www.mediafire.com/folder/abc123xyz/Curso"), Some(Link::MediafireFolder("abc123xyz".into())));
        assert_eq!(detect("https://pixeldrain.com/u/aBcD1234"), Some(Link::PixeldrainFile("aBcD1234".into())));
        assert_eq!(detect("https://pixeldrain.com/l/xYz98765"), Some(Link::PixeldrainList("xYz98765".into())));
        assert!(matches!(detect("https://www.dropbox.com/scl/fi/abc/aula.mp4?rlkey=xyz&dl=0"), Some(Link::Dropbox(_))));
        assert_eq!(detect("https://mega.nz/file/AbCdEfGh#KEYkeyKEY"), Some(Link::MegaFile { handle: "AbCdEfGh".into(), key: "KEYkeyKEY".into() }));
        assert_eq!(detect("https://mega.nz/#!AbCdEfGh!KEYkeyKEY"), Some(Link::MegaFile { handle: "AbCdEfGh".into(), key: "KEYkeyKEY".into() }));
        assert_eq!(detect("https://mega.nz/folder/FoLdEr12#FKEY/file/SuBfIlE1"), Some(Link::MegaFolder { handle: "FoLdEr12".into(), key: "FKEY".into(), file: Some("SuBfIlE1".into()) }));
        assert_eq!(detect("https://mega.nz/#F!FoLdEr12!FKEY"), Some(Link::MegaFolder { handle: "FoLdEr12".into(), key: "FKEY".into(), file: None }));
        for other in ["https://www.youtube.com/watch?v=x", "https://example.com/a.zip", "https://drive.google.com/", "https://mega.nz/file/AbCdEfGh", "https://www.mediafire.com/"] {
            assert_eq!(detect(other), None, "{other}");
        }
    }

    #[test]
    fn drives_virus_warning_page_gives_the_file() {
        let html = r#"<html><body><form id="download-form" action="https://drive.usercontent.google.com/download" method="get"><input type="submit" id="uc-download-link" value="Fazer o download mesmo assim"/><input type="hidden" name="id" value="FILEID123"><input type="hidden" name="export" value="download"><input type="hidden" name="confirm" value="t"><input type="hidden" name="uuid" value="u-u-i-d"></form></body></html>"#;
        assert_eq!(drive_confirm_url(html, "FILEID123").unwrap(), "https://drive.usercontent.google.com/download?id=FILEID123&export=download&confirm=t&uuid=u-u-i-d");
        let old = r#"<a id="uc-download-link" href="/uc?export=download&amp;confirm=AbCd&amp;id=FILEID123">Download anyway</a>"#;
        assert_eq!(drive_confirm_url(old, "FILEID123").unwrap(), "https://drive.google.com/uc?export=download&confirm=AbCd&id=FILEID123");
    }

    #[test]
    fn a_drive_folder_lists_files_and_subfolders() {
        let html = r#"<html><head><title>Curso de Excel</title></head><body><div class="flip-entries">
          <div class="flip-entry" id="entry-1AAAAAAAAAAAAAAA"><div class="flip-entry-info"><a href="https://drive.google.com/file/d/1AAAAAAAAAAAAAAA/view?usp=drive_web"><div class="flip-entry-title">Aula 1.mp4</div></a></div></div>
          <div class="flip-entry" id="entry-2BBBBBBBBBBBBBBB"><div class="flip-entry-info"><a href="https://drive.google.com/drive/folders/2BBBBBBBBBBBBBBB"><div class="flip-entry-title">Material</div></a></div></div>
        </div></body></html>"#;
        let (title, entries) = parse_drive_folder(html);
        assert_eq!(title.as_deref(), Some("Curso de Excel"));
        assert_eq!(entries, vec![("file", "1AAAAAAAAAAAAAAA".to_string(), "Aula 1.mp4".to_string()), ("folder", "2BBBBBBBBBBBBBBB".to_string(), "Material".to_string())]);
    }

    #[test]
    fn mediafires_button_gives_the_file() {
        let plain = r#"<a class="input popsok" aria-label="Download file" href="https://download1234.mediafire.com/abc/78hr88aajwcde2q/apostila.pdf" id="downloadButton">Download (2.1MB)</a>"#;
        assert_eq!(mediafire_direct(plain).unwrap(), "https://download1234.mediafire.com/abc/78hr88aajwcde2q/apostila.pdf");
        let scrambled_url = "https://download2.mediafire.com/xyz/k/curso.rar";
        let scrambled = format!(r#"<a class="input popsok" href="javascript:void(0)" data-scrambled-url="{}" id="downloadButton">Download</a>"#, base64::engine::general_purpose::STANDARD.encode(scrambled_url));
        assert_eq!(mediafire_direct(&scrambled).unwrap(), scrambled_url);
        assert_eq!(mediafire_direct("<html>nothing</html>"), None);
    }

    #[test]
    fn dropbox_previews_become_the_file() {
        assert_eq!(dropbox_direct("https://www.dropbox.com/scl/fi/abc/aula.mp4?rlkey=xyz&dl=0"), "https://www.dropbox.com/scl/fi/abc/aula.mp4?rlkey=xyz&dl=1");
        assert_eq!(dropbox_direct("https://www.dropbox.com/s/abc/aula.mp4"), "https://www.dropbox.com/s/abc/aula.mp4?dl=1");
    }

    /// Mega's scheme end to end: the attributes and the file, encrypted the way Mega does it,
    /// come back as the name and the original bytes.
    #[test]
    fn a_mega_file_is_decrypted() {
        use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
        let raw: Vec<u8> = (0u8..32).map(|i| i.wrapping_mul(37).wrapping_add(11)).collect();
        let (key, nonce) = mega_file_key(&raw).unwrap();
        let cipher = aes::Aes128::new(GenericArray::from_slice(&key));
        // Attributes: AES-CBC, zero IV, padded with zeros.
        let mut attrs = r#"MEGA{"n":"Aula 01 - Introdução.mp4"}"#.as_bytes().to_vec();
        while attrs.len() % 16 != 0 {
            attrs.push(0);
        }
        let mut prev = [0u8; 16];
        for block in attrs.chunks_exact_mut(16) {
            for i in 0..16 {
                block[i] ^= prev[i];
            }
            cipher.encrypt_block(GenericArray::from_mut_slice(block));
            prev.copy_from_slice(block);
        }
        let at = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&attrs);
        assert_eq!(mega_name(&at, &key).as_deref(), Some("Aula 01 - Introdução.mp4"));
        // Contents: AES-CTR (a size that isn't a whole number of blocks, over 1 MiB).
        let plain: Vec<u8> = (0..(1 << 20) + 12345).map(|i| (i * 7 % 251) as u8).collect();
        let mut enc = plain.clone();
        for (i, chunk) in enc.chunks_mut(16).enumerate() {
            let mut ctr = [0u8; 16];
            ctr[..8].copy_from_slice(&nonce);
            ctr[8..].copy_from_slice(&(i as u64).to_be_bytes());
            let mut ks = GenericArray::clone_from_slice(&ctr);
            cipher.encrypt_block(&mut ks);
            for (b, k) in chunk.iter_mut().zip(ks.iter()) {
                *b ^= k;
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("aula.mp4");
        std::fs::write(&path, &enc).unwrap();
        mega_decrypt_file(&path, &hex::encode(&raw)).unwrap();
        assert!(std::fs::read(&path).unwrap() == plain);
        // The key as the link carries it (base64url).
        let link_key = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&raw);
        assert_eq!(b64url(&link_key).unwrap(), raw);
    }

    #[test]
    fn drive_download_address_with_confirm_is_the_file_itself() {
        // Drive's "download anyway" address (what the browser downloads) isn't resolved again.
        assert!(detect("https://drive.usercontent.google.com/download?id=11o1gVMeI0tU2eOloMa09Rjtqyr78__YS&export=download&confirm=t&uuid=0418").is_none());
        assert!(detect("https://drive.usercontent.google.com/download?id=11o1gVMeI0tU2eOloMa09Rjtqyr78__YS&export=download").is_some());
        assert!(matches!(
            detect("https://drive.google.com/file/d/11o1gVMeI0tU2eOloMa09Rjtqyr78__YS/view?usp=sharing"),
            Some(Link::DriveFile(id)) if id == "11o1gVMeI0tU2eOloMa09Rjtqyr78__YS"
        ));
    }

}
