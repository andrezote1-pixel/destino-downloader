//! Destino Downloader: unpacking finished archives — .zip, .7z and .rar, volumes included
//! (`curso.part1.rar`, `curso.part2.rar`…, `filme.7z.001`, `filme.7z.002`…, `x.rar` + `x.r00`…),
//! with or without a password.
//!
//! Safety, as for the single-ZIP extract (#56): entries that would land outside the folder
//! (`../`, absolute paths, drive letters) and symbolic links are skipped, nothing that exists is
//! overwritten, and an archive that wouldn't fit on the disk is refused before anything is
//! written.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    SevenZ,
    Rar,
}

/// What a file name says about an archive: its kind, the name shared by every volume and
/// whether this file is the one extraction starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveName {
    pub kind: ArchiveKind,
    /// `curso` for `curso.part2.rar`, `filme` for `filme.7z.003`.
    pub family: String,
    /// The volume extraction starts from (`.part1.rar`, `.rar`, `.7z.001`, `.zip`).
    pub first: bool,
}

/// Reads an archive's name. `None` for anything else.
pub fn archive_name(file_name: &str) -> Option<ArchiveName> {
    // ASCII only: the same length as the name, so positions in one are good in the other.
    let lower = file_name.to_ascii_lowercase();
    // The last four characters, when they are plain ones (a name can end in "ção").
    let tail = lower.len().checked_sub(4).filter(|n| *n > 0).and_then(|n| lower.get(n..)).unwrap_or("");
    let cut = |suffix_len: usize| file_name[..file_name.len() - suffix_len].to_string();
    // name.partN.rar
    if let Some(rest) = lower.strip_suffix(".rar")
        && let Some(dot) = rest.rfind(".part")
    {
        let digits = &rest[dot + 5..];
        if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
            let n: u64 = digits.parse().unwrap_or(0);
            return Some(ArchiveName {
                kind: ArchiveKind::Rar,
                family: file_name[..dot].to_string(),
                first: n == 1,
            });
        }
    }
    if lower.ends_with(".rar") {
        return Some(ArchiveName { kind: ArchiveKind::Rar, family: cut(4), first: true });
    }
    // Old-style RAR volumes: name.r00, name.r01…
    if tail.strip_prefix(".r").is_some_and(|d| d.chars().all(|c| c.is_ascii_digit())) {
        return Some(ArchiveName { kind: ArchiveKind::Rar, family: cut(4), first: false });
    }
    // name.7z.001, name.zip.001
    if let Some(digits) = tail.strip_prefix('.').filter(|d| d.chars().all(|c| c.is_ascii_digit())) {
        let n: u64 = digits.parse().unwrap_or(0);
        let inner = &lower[..lower.len() - 4];
        let kind = if inner.ends_with(".7z") {
            ArchiveKind::SevenZ
        } else if inner.ends_with(".zip") {
            ArchiveKind::Zip
        } else {
            return None;
        };
        let family_len = file_name.len() - 4 - if kind == ArchiveKind::SevenZ { 3 } else { 4 };
        return Some(ArchiveName { kind, family: file_name[..family_len].to_string(), first: n == 1 });
    }
    if lower.ends_with(".7z") {
        return Some(ArchiveName { kind: ArchiveKind::SevenZ, family: cut(3), first: true });
    }
    if lower.ends_with(".zip") {
        return Some(ArchiveName { kind: ArchiveKind::Zip, family: cut(4), first: true });
    }
    None
}

/// Every file of the archive `first` starts, in order, found next to it.
pub fn volumes(first: &Path) -> Vec<PathBuf> {
    let Some(dir) = first.parent() else {
        return vec![first.to_path_buf()];
    };
    let Some(name) = first.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return vec![first.to_path_buf()];
    };
    let Some(info) = archive_name(&name) else {
        return vec![first.to_path_buf()];
    };
    let mut found: Vec<(u64, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let other = archive_name(&n)?;
            if other.kind != info.kind || other.family != info.family {
                return None;
            }
            Some((volume_number(&n), e.path()))
        })
        .collect();
    found.sort_by_key(|(n, _)| *n);
    let mut v: Vec<PathBuf> = found.into_iter().map(|(_, p)| p).collect();
    if v.is_empty() {
        v.push(first.to_path_buf());
    }
    v
}

/// Order of a volume in its set: `.rar` and `.part1.rar` first, `.r00` next…
fn volume_number(name: &str) -> u64 {
    let lower = name.to_ascii_lowercase();
    if let Some(rest) = lower.strip_suffix(".rar") {
        if let Some(dot) = rest.rfind(".part") {
            return rest[dot + 5..].parse().unwrap_or(0);
        }
        return 0;
    }
    let tail: String = lower.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    let n: u64 = tail.parse().unwrap_or(0);
    if lower.len().checked_sub(4).filter(|n| *n > 0).and_then(|n| lower.get(n..)).is_some_and(|t| t.starts_with(".r")) { n + 1 } else { n }
}

/// The folder files go to: the download's own folder when it is named after the archive
/// (Destino puts `curso.zip` in `Downloads\curso\`), else a new folder beside the archive.
pub fn destination(first: &Path) -> PathBuf {
    let parent = first.parent().unwrap_or(Path::new("."));
    let family = first
        .file_name()
        .and_then(|n| archive_name(&n.to_string_lossy()))
        .map(|a| a.family)
        .unwrap_or_else(|| "Extraído".into());
    let family = family.trim().trim_end_matches('.').to_string();
    let own = parent.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(&family)).unwrap_or(false);
    if own {
        return parent.to_path_buf();
    }
    let first_try = parent.join(&family);
    if !first_try.exists() {
        return first_try;
    }
    (2..).map(|n| parent.join(format!("{family} ({n})"))).find(|p| !p.exists()).unwrap_or(first_try)
}

/// How an extraction ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Extracted {
    /// Files written to `dir`.
    Done { dir: PathBuf, files: usize },
    /// The archive is encrypted and none of the passwords opened it.
    NeedsPassword,
}

/// Extracts the archive that starts at `first` into `dest`, trying no password and then each
/// of `passwords`. `progress` gets the share done (0–1).
pub fn extract(first: &Path, dest: &Path, passwords: &[String], progress: &dyn Fn(f32)) -> Result<Extracted> {
    let name = first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let info = archive_name(&name).ok_or_else(|| anyhow!("não é um arquivo compactado"))?;
    let mut tries: Vec<Option<&str>> = vec![None];
    tries.extend(passwords.iter().filter(|p| !p.is_empty()).map(|p| Some(p.as_str())));
    for pw in tries {
        let attempt = match info.kind {
            ArchiveKind::Zip => extract_zip(first, dest, pw, progress),
            ArchiveKind::SevenZ => extract_7z(first, dest, pw, progress),
            ArchiveKind::Rar => extract_rar(first, dest, pw, progress),
        };
        match attempt {
            Ok(files) => {
                progress(1.0);
                return Ok(Extracted::Done { dir: dest.to_path_buf(), files });
            }
            Err(Failure::Password) => continue,
            Err(Failure::Other(e)) => return Err(e),
        }
    }
    Ok(Extracted::NeedsPassword)
}

enum Failure {
    Password,
    Other(anyhow::Error),
}

impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Self {
        Failure::Other(e)
    }
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Failure::Other(e.into())
    }
}

/// A relative path inside the destination, or `None` for one that would leave it.
fn enclosed(name: &str) -> Option<PathBuf> {
    let normalized = name.replace('\\', "/");
    let mut out = PathBuf::new();
    for c in Path::new(&normalized).components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn check_room(dest: &Path, total: u64) -> Result<()> {
    let probe = dest.ancestors().find(|p| p.exists()).unwrap_or(dest);
    if let Some(free) = crate::platform::available_space(probe)
        && total > free
    {
        bail!("falta espaço no disco: os arquivos precisam de {total} bytes e há {free} livres");
    }
    Ok(())
}

/// Writes one entry; an existing file is left as it is (returns `false`).
fn write_new(dest: &Path, rel: &Path, data: &mut dyn Read) -> Result<bool> {
    let out = dest.join(rel);
    if let Some(p) = out.parent() {
        fs::create_dir_all(p)?;
    }
    let Ok(mut f) = File::options().write(true).create_new(true).open(&out) else {
        return Ok(false);
    };
    io::copy(data, &mut f).with_context(|| format!("extract {}", rel.display()))?;
    Ok(true)
}

// ---- ZIP ----------------------------------------------------------------------------------

fn extract_zip(first: &Path, dest: &Path, pw: Option<&str>, progress: &dyn Fn(f32)) -> std::result::Result<usize, Failure> {
    let reader = MultiFile::open(&volumes(first))?;
    let mut zip = zip::ZipArchive::new(reader).map_err(|e| anyhow!("ZIP que o Destino não consegue ler: {e}"))?;
    let total: u64 = (0..zip.len()).filter_map(|i| zip.by_index_raw(i).ok().map(|f| f.size())).fold(0, u64::saturating_add);
    check_room(dest, total)?;
    let encrypted = (0..zip.len()).any(|i| zip.by_index_raw(i).map(|f| f.encrypted()).unwrap_or(false));
    if encrypted && pw.is_none() {
        return Err(Failure::Password);
    }
    fs::create_dir_all(dest)?;
    let mut done = 0u64;
    let mut files = 0;
    for i in 0..zip.len() {
        let mut entry = match pw {
            Some(p) => match zip.by_index_decrypt(i, p.as_bytes()) {
                Ok(e) => e,
                Err(zip::result::ZipError::InvalidPassword) => return Err(Failure::Password),
                Err(e) => return Err(Failure::Other(anyhow!("erro ao ler o ZIP: {e}"))),
            },
            None => zip.by_index(i).map_err(|e| anyhow!("erro ao ler o ZIP: {e}"))?,
        };
        let size = entry.size();
        if entry.is_symlink() {
            continue;
        }
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_dir() {
            fs::create_dir_all(dest.join(rel))?;
            continue;
        }
        match write_new(dest, &rel, &mut entry) {
            Ok(true) => files += 1,
            Ok(false) => {}
            // A wrong ZipCrypto password passes the quick check one time in 256 and fails here.
            Err(_) if pw.is_some() => {
                let _ = fs::remove_file(dest.join(&rel));
                return Err(Failure::Password);
            }
            Err(e) => return Err(Failure::Other(e)),
        }
        done += size;
        if total > 0 {
            progress(done as f32 / total as f32);
        }
    }
    Ok(files)
}

// ---- 7z -----------------------------------------------------------------------------------

fn extract_7z(first: &Path, dest: &Path, pw: Option<&str>, progress: &dyn Fn(f32)) -> std::result::Result<usize, Failure> {
    use sevenz_rust2::{ArchiveReader, Error as SzError, Password};
    let reader = MultiFile::open(&volumes(first))?;
    let password = pw.map(Password::from).unwrap_or_else(Password::empty);
    let mut archive = match ArchiveReader::new(reader, password) {
        Ok(a) => a,
        Err(SzError::PasswordRequired) | Err(SzError::MaybeBadPassword(_)) => return Err(Failure::Password),
        Err(e) => return Err(Failure::Other(anyhow!("7z que o Destino não consegue ler: {e}"))),
    };
    let total: u64 = archive.archive().files.iter().map(|f| f.size()).fold(0, u64::saturating_add);
    check_room(dest, total)?;
    fs::create_dir_all(dest)?;
    let mut done = 0u64;
    let mut files = 0;
    let mut io_error: Option<anyhow::Error> = None;
    let result = archive.for_each_entries(|entry, data| {
        let Some(rel) = enclosed(entry.name()) else {
            return Ok(true);
        };
        if entry.is_directory() {
            let _ = fs::create_dir_all(dest.join(&rel));
            return Ok(true);
        }
        if entry.is_anti_item() {
            return Ok(true);
        }
        match write_new(dest, &rel, data) {
            Ok(true) => files += 1,
            Ok(false) => {
                io::copy(data, &mut io::sink())?;
            }
            Err(e) => {
                io_error = Some(e);
                return Ok(false);
            }
        }
        done += entry.size();
        if total > 0 {
            progress(done as f32 / total as f32);
        }
        Ok(true)
    });
    if let Some(e) = io_error {
        return Err(Failure::Other(e));
    }
    match result {
        Ok(()) => Ok(files),
        Err(SzError::PasswordRequired) | Err(SzError::MaybeBadPassword(_)) => Err(Failure::Password),
        Err(e) => Err(Failure::Other(anyhow!("erro ao extrair o 7z: {e}"))),
    }
}

// ---- RAR ----------------------------------------------------------------------------------

fn extract_rar(first: &Path, dest: &Path, pw: Option<&str>, progress: &dyn Fn(f32)) -> std::result::Result<usize, Failure> {
    use unrar::error::Code;
    let rar_err = |e: unrar::error::UnrarError| -> Failure {
        match e.code {
            Code::MissingPassword | Code::BadPassword => Failure::Password,
            // A wrong password on an archive with encrypted data shows up as a CRC error.
            Code::BadData if pw.is_some() => Failure::Password,
            Code::EOpen => Failure::Other(anyhow!("falta uma parte do arquivo")),
            _ => Failure::Other(anyhow!("erro ao extrair o RAR: {e}")),
        }
    };
    // Sizes first (headers only), for the free space check and the progress.
    let mut total = 0u64;
    {
        let list = match pw {
            Some(p) => unrar::Archive::with_password(first, p.as_bytes()),
            None => unrar::Archive::new(first),
        };
        let mut open = list.open_for_listing().map_err(rar_err)?;
        loop {
            match open.read_header() {
                Ok(Some(h)) => {
                    let e = h.entry();
                    if e.is_file() && !e.is_split_before() {
                        total = total.saturating_add(e.unpacked_size);
                    }
                    open = h.skip().map_err(rar_err)?;
                }
                Ok(None) => break,
                Err(e) => return Err(rar_err(e)),
            }
        }
    }
    check_room(dest, total)?;
    fs::create_dir_all(dest)?;
    let archive = match pw {
        Some(p) => unrar::Archive::with_password(first, p.as_bytes()),
        None => unrar::Archive::new(first),
    };
    let mut open = archive.open_for_processing().map_err(rar_err)?;
    let mut done = 0u64;
    let mut files = 0;
    loop {
        let Some(h) = open.read_header().map_err(rar_err)? else {
            break;
        };
        let (rel, is_file, is_dir, size) = {
            let e = h.entry();
            (enclosed(&e.filename.to_string_lossy()), e.is_file(), e.is_directory(), e.unpacked_size)
        };
        open = match rel {
            Some(rel) if is_file => {
                let out = dest.join(&rel);
                if out.exists() {
                    h.skip().map_err(rar_err)?
                } else {
                    if let Some(p) = out.parent() {
                        fs::create_dir_all(p)?;
                    }
                    let next = h.extract_to(&out).map_err(|err| {
                        let _ = fs::remove_file(&out);
                        rar_err(err)
                    })?;
                    files += 1;
                    done += size;
                    if total > 0 {
                        progress(done as f32 / total as f32);
                    }
                    next
                }
            }
            Some(rel) if is_dir => {
                let _ = fs::create_dir_all(dest.join(rel));
                h.skip().map_err(rar_err)?
            }
            _ => h.skip().map_err(rar_err)?,
        };
    }
    Ok(files)
}

// ---- volumes as one file -------------------------------------------------------------------

/// Several files read as one (ZIP and 7z split into `.001`, `.002`…).
struct MultiFile {
    files: Vec<(File, u64, u64)>, // file, start offset, length
    len: u64,
    pos: u64,
}

impl MultiFile {
    fn open(paths: &[PathBuf]) -> io::Result<Self> {
        let mut files = Vec::new();
        let mut start = 0;
        for p in paths {
            let f = File::open(p)?;
            let len = f.metadata()?.len();
            files.push((f, start, len));
            start += len;
        }
        Ok(Self { files, len: start, pos: 0 })
    }
}

impl Read for MultiFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let pos = self.pos;
        let Some((f, start, len)) = self.files.iter_mut().find(|(_, s, l)| pos >= *s && pos < *s + *l) else {
            return Ok(0);
        };
        f.seek(SeekFrom::Start(pos - *start))?;
        let room = (*start + *len - pos).min(buf.len() as u64) as usize;
        let n = f.read(&mut buf[..room])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for MultiFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let next = match to {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::End(d) => self.len as i128 + d as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
        };
        if next < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"));
        }
        self.pos = next as u64;
        Ok(self.pos)
    }
}

/// Removes every volume of the archive that starts at `first` (after a full extraction).
pub fn remove_volumes(first: &Path) {
    for v in volumes(first) {
        if let Err(e) = fs::remove_file(&v) {
            tracing::warn!("could not remove {}: {e}", v.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn archive_names_and_volumes() {
        // Names that aren't archives and end in accented letters (it used to stop the app's
        // whole "finished" step).
        for n in ["PS5 13.20 - Atualização", "ação", "ç", "é.7", "Início", "日本語", "x.ré", ""] {
            assert!(archive_name(n).is_none(), "{n}");
            volume_number(n);
        }
        assert_eq!(archive_name("Atualização.zip").unwrap().family, "Atualização");
        assert_eq!(archive_name("İstanbul.PART1.rar").unwrap().family, "İstanbul");
        let a = archive_name("curso.part1.rar").unwrap();
        assert_eq!((a.kind, a.family.as_str(), a.first), (ArchiveKind::Rar, "curso", true));
        let a = archive_name("curso.part02.rar").unwrap();
        assert_eq!((a.family.as_str(), a.first), ("curso", false));
        let a = archive_name("Filme.7z.003").unwrap();
        assert_eq!((a.kind, a.family.as_str(), a.first), (ArchiveKind::SevenZ, "Filme", false));
        assert!(archive_name("Filme.7z.001").unwrap().first);
        let a = archive_name("velho.r00").unwrap();
        assert_eq!((a.kind, a.family.as_str(), a.first), (ArchiveKind::Rar, "velho", false));
        assert!(archive_name("velho.rar").unwrap().first);
        assert_eq!(archive_name("fotos.ZIP").unwrap().family, "fotos");
        assert!(archive_name("video.mp4").is_none());
        assert!(archive_name("dados.001").is_none());
    }

    #[test]
    fn volumes_come_in_order() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["x.part10.rar", "x.part2.rar", "x.part1.rar", "y.part1.rar", "x.txt"] {
            fs::write(dir.path().join(n), b"").unwrap();
        }
        let v: Vec<String> = volumes(&dir.path().join("x.part1.rar")).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(v, ["x.part1.rar", "x.part2.rar", "x.part10.rar"]);
        for n in ["old.rar", "old.r01", "old.r00"] {
            fs::write(dir.path().join(n), b"").unwrap();
        }
        let v: Vec<String> = volumes(&dir.path().join("old.rar")).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(v, ["old.rar", "old.r00", "old.r01"]);
    }

    #[test]
    fn the_download_folder_named_after_the_archive_is_used() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("curso");
        fs::create_dir_all(&own).unwrap();
        assert_eq!(destination(&own.join("curso.part1.rar")), own);
        assert_eq!(destination(&dir.path().join("fotos.zip")), dir.path().join("fotos"));
    }

    fn zip_with(path: &Path, files: &[(&str, &[u8])], password: Option<&str>) {
        let mut w = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, data) in files {
            let opts = zip::write::SimpleFileOptions::default();
            match password {
                Some(p) => w.start_file(*name, opts.with_aes_encryption(zip::AesMode::Aes256, p)).unwrap(),
                None => w.start_file(*name, opts).unwrap(),
            }
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn a_zip_with_a_saved_password_is_extracted_safely() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("pack.zip");
        zip_with(&a, &[("a.txt", b"one"), ("../fora.txt", b"x"), ("sub/b.txt", b"two")], Some("segredo"));
        let dest = destination(&a);
        assert_eq!(extract(&a, &dest, &[], &|_| {}).unwrap(), Extracted::NeedsPassword);
        assert_eq!(extract(&a, &dest, &["errada".into()], &|_| {}).unwrap(), Extracted::NeedsPassword);
        let got = extract(&a, &dest, &["errada".into(), "segredo".into()], &|_| {}).unwrap();
        assert_eq!(got, Extracted::Done { dir: dest.clone(), files: 2 });
        assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"one");
        assert_eq!(fs::read(dest.join("sub").join("b.txt")).unwrap(), b"two");
        assert!(!dir.path().join("fora.txt").exists());
    }

    #[test]
    fn a_zip_split_in_volumes_is_read_as_one() {
        let dir = tempfile::tempdir().unwrap();
        let whole = dir.path().join("whole.zip");
        zip_with(&whole, &[("big.bin", &[7u8; 5000]), ("small.txt", b"ok")], None);
        let bytes = fs::read(&whole).unwrap();
        let half = bytes.len() / 2;
        fs::write(dir.path().join("dados.zip.001"), &bytes[..half]).unwrap();
        fs::write(dir.path().join("dados.zip.002"), &bytes[half..]).unwrap();
        let first = dir.path().join("dados.zip.001");
        let dest = dir.path().join("out");
        let got = extract(&first, &dest, &[], &|_| {}).unwrap();
        assert_eq!(got, Extracted::Done { dir: dest.clone(), files: 2 });
        assert_eq!(fs::read(dest.join("big.bin")).unwrap(), vec![7u8; 5000]);
    }

    #[test]
    fn a_7z_with_a_password_is_extracted() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(src.join("pasta")).unwrap();
        fs::write(src.join("pasta").join("c.txt"), b"tres").unwrap();
        let a = dir.path().join("pack.7z");
        sevenz_rust2::compress_to_path_encrypted(&src, &a, "abc".into()).unwrap();
        let dest = dir.path().join("out");
        assert_eq!(extract(&a, &dest, &[], &|_| {}).unwrap(), Extracted::NeedsPassword);
        let got = extract(&a, &dest, &["abc".into()], &|_| {}).unwrap();
        assert!(matches!(got, Extracted::Done { files: 1, .. }));
        assert_eq!(fs::read(dest.join("pasta").join("c.txt")).unwrap(), b"tres");
    }
}
