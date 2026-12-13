//! Destino: converting a finished download into the format picked in the download window.
//!
//! * Documents, spreadsheets and presentations go through the Microsoft Office already on the
//!   computer (Word, Excel, PowerPoint, driven by PowerShell): PDF → Word, Word → PDF,
//!   Excel ↔ CSV/ODS/XLS/PDF, PowerPoint → PDF.
//! * Books (EPUB for the iPad's Books app, Kindle, Kobo…) are made by pandoc, downloaded once
//!   into the tools folder. A PDF or an old .doc first becomes a .docx in Word.
//!
//! Only the converted file is kept: the caller removes the downloaded one once this succeeds.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};

/// What a step runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Word,
    Excel,
    PowerPoint,
    Pandoc,
}

/// One step: turn the current file into `to` (an extension) with `engine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub engine: Engine,
    pub to: &'static str,
}

const WORD_IN: &[&str] = &["pdf", "doc", "docx", "docm", "dot", "dotx", "odt", "rtf", "txt", "htm", "html", "xml", "wpd", "wps"];
const EXCEL_IN: &[&str] = &["xlsx", "xlsm", "xlsb", "xls", "ods", "csv"];
const POWERPOINT_IN: &[&str] = &["pptx", "ppt", "pptm", "pps", "ppsx", "odp"];
/// Read by pandoc straight away.
const PANDOC_IN: &[&str] = &["docx", "odt", "md", "markdown", "txt", "htm", "html", "rst", "fb2", "epub"];

/// The formats a file with extension `ext` can be turned into, best first.
pub fn targets_for(ext: &str) -> &'static [&'static str] {
    match ext.to_ascii_lowercase().as_str() {
        "pdf" => &["docx", "epub", "txt"],
        "doc" | "docx" | "docm" | "dot" | "dotx" | "odt" | "rtf" | "wpd" | "wps" => &["pdf", "docx", "epub", "odt", "txt"],
        "txt" | "md" | "markdown" | "htm" | "html" | "fb2" => &["epub", "docx", "pdf"],
        "xlsx" | "xlsm" | "xlsb" => &["csv", "pdf", "ods", "xls"],
        "xls" => &["xlsx", "csv", "pdf", "ods"],
        "ods" => &["xlsx", "csv", "pdf", "xls"],
        "csv" => &["xlsx", "pdf", "ods", "xls"],
        "pptx" | "ppt" | "pptm" | "pps" | "ppsx" | "odp" => &["pdf", "pptx"],
        _ => &[],
    }
}

/// The extension of a file name (`Livro.PDF` → `pdf`).
pub fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// The steps from `from` to `to` (both extensions).
pub fn plan(from: &str, to: &str) -> Result<Vec<Step>> {
    let from = from.to_ascii_lowercase();
    let to = to.to_ascii_lowercase();
    if !targets_for(&from).contains(&to.as_str()) {
        bail!("não sei converter .{from} em .{to}");
    }
    let to: &'static str = targets_for(&from).iter().copied().find(|t| *t == to).unwrap_or("pdf");
    let f = from.as_str();
    let steps = if to == "epub" {
        if PANDOC_IN.contains(&f) {
            vec![Step { engine: Engine::Pandoc, to }]
        } else {
            // PDF, .doc, .rtf…: Word rebuilds it as a .docx, then pandoc makes the book.
            vec![Step { engine: Engine::Word, to: "docx" }, Step { engine: Engine::Pandoc, to }]
        }
    } else if EXCEL_IN.contains(&f) {
        vec![Step { engine: Engine::Excel, to }]
    } else if POWERPOINT_IN.contains(&f) {
        vec![Step { engine: Engine::PowerPoint, to }]
    } else if WORD_IN.contains(&f) {
        vec![Step { engine: Engine::Word, to }]
    } else if PANDOC_IN.contains(&f) {
        // Markdown or FB2 to Word: pandoc writes the .docx; to PDF, Word prints that.
        match to {
            "docx" => vec![Step { engine: Engine::Pandoc, to }],
            _ => vec![Step { engine: Engine::Pandoc, to: "docx" }, Step { engine: Engine::Word, to }],
        }
    } else {
        bail!("não sei converter .{from}");
    };
    Ok(steps)
}

/// A name that isn't taken in `dir`: `Livro.epub`, then `Livro (1).epub`…
pub fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// How a target shows in messages ("Word", "livro EPUB"…).
pub fn label(ext: &str) -> &'static str {
    match ext {
        "docx" => "Word",
        "pdf" => "PDF",
        "epub" => "livro EPUB",
        "txt" => "texto",
        "odt" => "OpenDocument",
        "xlsx" => "Excel",
        "xls" => "Excel 97-2003",
        "csv" => "CSV",
        "ods" => "planilha ODS",
        "pptx" => "PowerPoint",
        _ => "outro formato",
    }
}

/// Where the tools live and how long a step may take.
pub struct Converter {
    pub tools_dir: PathBuf,
    pub timeout: Duration,
}

impl Converter {
    pub fn new(tools_dir: PathBuf) -> Self {
        Self { tools_dir, timeout: Duration::from_secs(15 * 60) }
    }

    /// Converts `input` into `to`, next to it. Returns the new file; `input` is left alone.
    pub async fn convert(&self, input: &Path, to: &str) -> Result<PathBuf> {
        let from = extension(&input.to_string_lossy());
        let steps = plan(&from, to)?;
        let dir = input.parent().context("pasta do arquivo")?;
        let stem = input
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "arquivo".into());
        let final_path = free_path(dir, &stem, to);
        let mut current = input.to_path_buf();
        let mut temps: Vec<PathBuf> = Vec::new();
        let result = async {
            for (i, step) in steps.iter().enumerate() {
                let last = i + 1 == steps.len();
                let out = if last {
                    // Written under a working name first: a half-written file never carries the
                    // final name.
                    dir.join(format!(".{stem}.convertendo.{}", step.to))
                } else {
                    dir.join(format!(".{stem}.etapa{i}.{}", step.to))
                };
                let _ = std::fs::remove_file(&out);
                temps.push(out.clone());
                self.run(step, &current, &out, &stem).await?;
                if !out.is_file() || std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0) == 0 {
                    bail!("a conversão não gerou o arquivo");
                }
                current = out;
            }
            std::fs::rename(&current, &final_path).context("renomear o arquivo convertido")?;
            anyhow::Ok(())
        }
        .await;
        for t in &temps {
            let _ = std::fs::remove_file(t);
        }
        result.map(|()| final_path)
    }

    async fn run(&self, step: &Step, input: &Path, output: &Path, title: &str) -> Result<()> {
        match step.engine {
            Engine::Pandoc => self.pandoc(input, output, title).await,
            Engine::Word | Engine::Excel | Engine::PowerPoint => office(step, input, output, self.timeout).await,
        }
    }

    // ----- pandoc ---------------------------------------------------------------------------

    async fn pandoc(&self, input: &Path, output: &Path, title: &str) -> Result<()> {
        let exe = self.pandoc_exe().await?;
        let from = match extension(&input.to_string_lossy()).as_str() {
            "docx" => "docx",
            "odt" => "odt",
            "md" | "markdown" => "markdown",
            "htm" | "html" => "html",
            "rst" => "rst",
            "fb2" => "fb2",
            "epub" => "epub",
            _ => "markdown",
        };
        let to = match extension(&output.to_string_lossy()).as_str() {
            "epub" => "epub3",
            "docx" => "docx",
            other => bail!("pandoc não escreve .{other}"),
        };
        // A book needs a title: the document's own, else the file's name (a metadata file
        // only fills what the document lacks).
        let meta = output.with_extension("meta.yaml");
        let yaml = format!("---\ntitle: {}\nlang: pt-BR\n...\n", serde_json::to_string(title)?);
        std::fs::write(&meta, yaml)?;
        let mut cmd = tokio::process::Command::new(&exe);
        if from == "markdown" && extension(&input.to_string_lossy()) == "txt" {
            // Plain text: keep the lines as the author broke them.
            cmd.arg("--from=markdown-smart+hard_line_breaks");
        } else {
            cmd.arg(format!("--from={from}"));
        }
        cmd.arg(format!("--to={to}"))
            .arg("--metadata-file")
            .arg(&meta)
            .arg("--output")
            .arg(output)
            .arg(input);
        if let Some(dir) = input.parent() {
            cmd.current_dir(dir);
        }
        hide_window(&mut cmd);
        let out = tokio::time::timeout(self.timeout, cmd.output()).await;
        let _ = std::fs::remove_file(&meta);
        let out = out.map_err(|_| anyhow!("a conversão demorou demais"))??;
        if !out.status.success() {
            bail!("pandoc: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(())
    }

    /// pandoc on `PATH`, or the copy in the tools folder (downloaded the first time).
    async fn pandoc_exe(&self) -> Result<PathBuf> {
        let name = format!("pandoc{}", std::env::consts::EXE_SUFFIX);
        let managed = self.tools_dir.join("pandoc").join(&name);
        if managed.is_file() {
            return Ok(managed);
        }
        if let Some(p) = prism_video::tools::which(&name) {
            return Ok(p);
        }
        install_pandoc(&self.tools_dir.join("pandoc"), &name).await?;
        Ok(managed)
    }
}

/// Downloads pandoc's latest Windows build from its GitHub releases into `dir`.
async fn install_pandoc(dir: &Path, exe: &str) -> Result<()> {
    if !cfg!(windows) {
        bail!("instale o pandoc para converter livros");
    }
    let client = reqwest::Client::builder()
        .user_agent(concat!("DestinoDownloader/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()?;
    // releases/latest answers with the tag page: …/releases/tag/3.8.3
    let resp = client.get("https://github.com/jgm/pandoc/releases/latest").send().await?;
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|l| l.to_str().ok())
        .context("versão do pandoc")?
        .to_string();
    let tag = location.rsplit('/').next().unwrap_or_default().to_string();
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_digit() || c == '.') {
        bail!("versão do pandoc inesperada: {tag}");
    }
    let url = format!("https://github.com/jgm/pandoc/releases/download/{tag}/pandoc-{tag}-windows-x86_64.zip");
    tracing::info!(%url, "baixando o pandoc (conversão de livros)");
    let client = reqwest::Client::builder()
        .user_agent(concat!("DestinoDownloader/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(600))
        .build()?;
    let resp = client.get(&url).send().await?.error_for_status()?;
    let host = resp.url().host_str().unwrap_or_default().to_string();
    if !(host.ends_with("github.com") || host.ends_with("githubusercontent.com")) {
        bail!("o pandoc veio de um endereço inesperado ({host})");
    }
    let bytes = resp.bytes().await?;
    std::fs::create_dir_all(dir)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).context("arquivo do pandoc")?;
    let wanted = (0..zip.len())
        .find(|&i| zip.by_index(i).is_ok_and(|f| f.name().is_ok_and(|n| n.ends_with(&format!("/{exe}")))))
        .context("pandoc.exe não está no pacote")?;
    let mut f = zip.by_index(wanted)?;
    let tmp = dir.join(format!("{exe}.part"));
    {
        let mut out = std::fs::File::create(&tmp)?;
        std::io::copy(&mut f, &mut out)?;
    }
    std::fs::rename(&tmp, dir.join(exe))?;
    Ok(())
}

// ----- Microsoft Office -------------------------------------------------------------------

/// Drives Word, Excel or PowerPoint through COM. Opens the file read-only in a hidden
/// instance, saves the copy, closes it, and quits the program only when nothing else of the
/// user's is open in it.
const OFFICE_SCRIPT: &str = r#"param([string]$App, [string]$In, [string]$Out, [int]$Fmt)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
function Drop($o) { if ($o) { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($o) } }
try {
  switch ($App) {
    'word' {
      try { $w = New-Object -ComObject Word.Application } catch { throw 'NO_OFFICE Word' }
      $w.Visible = $false
      $w.DisplayAlerts = 0
      try {
        $d = $w.Documents.Open($In, $false, $true, $false)
        if ($Fmt -eq -2) {
          $text = $d.Content.Text -replace "`r", "`r`n"
          [IO.File]::WriteAllText($Out, $text, (New-Object Text.UTF8Encoding $true))
        } else {
          $d.SaveAs2($Out, $Fmt)
        }
        $d.Close(0)
      } finally {
        if ($w.Documents.Count -eq 0) { $w.Quit(0) }
        Drop $w
      }
    }
    'excel' {
      try { $x = New-Object -ComObject Excel.Application } catch { throw 'NO_OFFICE Excel' }
      $x.Visible = $false
      $x.DisplayAlerts = $false
      try {
        $b = $x.Workbooks.Open($In, 0, $true)
        if ($Fmt -eq -1) { $b.ExportAsFixedFormat(0, $Out) }
        elseif ($Fmt -eq 62) {
          try { $b.SaveAs($Out, 62) } catch { $b.SaveAs($Out, 6) }
        } else { $b.SaveAs($Out, $Fmt) }
        $b.Close($false)
      } finally {
        if ($x.Workbooks.Count -eq 0) { $x.Quit() }
        Drop $x
      }
    }
    'powerpoint' {
      try { $p = New-Object -ComObject PowerPoint.Application } catch { throw 'NO_OFFICE PowerPoint' }
      try {
        $s = $p.Presentations.Open($In, -1, 0, 0)
        $s.SaveAs($Out, $Fmt)
        $s.Close()
      } finally {
        if ($p.Presentations.Count -eq 0) { $p.Quit() }
        Drop $p
      }
    }
  }
  exit 0
} catch {
  [Console]::Error.WriteLine($_.Exception.Message)
  exit 1
}
"#;

/// The application and the format number it saves `to` with (negative: special handling in
/// the script — `-1` Excel's PDF export, `-2` Word's plain text).
pub fn office_format(engine: Engine, to: &str) -> Option<(&'static str, i32)> {
    let f = match (engine, to) {
        (Engine::Word, "docx") => ("word", 16),
        (Engine::Word, "pdf") => ("word", 17),
        (Engine::Word, "odt") => ("word", 23),
        (Engine::Word, "rtf") => ("word", 6),
        (Engine::Word, "txt") => ("word", -2),
        (Engine::Excel, "xlsx") => ("excel", 51),
        (Engine::Excel, "xls") => ("excel", 56),
        (Engine::Excel, "ods") => ("excel", 60),
        (Engine::Excel, "csv") => ("excel", 62),
        (Engine::Excel, "pdf") => ("excel", -1),
        (Engine::PowerPoint, "pdf") => ("powerpoint", 32),
        (Engine::PowerPoint, "pptx") => ("powerpoint", 24),
        _ => return None,
    };
    Some(f)
}

async fn office(step: &Step, input: &Path, output: &Path, timeout: Duration) -> Result<()> {
    let (app, fmt) = office_format(step.engine, step.to).context("formato não suportado")?;
    if !cfg!(windows) {
        bail!("a conversão com o Office só funciona no Windows");
    }
    let script = std::env::temp_dir().join("destino-office-convert.ps1");
    std::fs::write(&script, OFFICE_SCRIPT)?;
    // Office wants full paths.
    let input = std::path::absolute(input)?;
    let output = std::path::absolute(output)?;
    let mut cmd = tokio::process::Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-App")
        .arg(app)
        .arg("-In")
        .arg(&input)
        .arg("-Out")
        .arg(&output)
        .arg("-Fmt")
        .arg(fmt.to_string())
        .kill_on_drop(true);
    hide_window(&mut cmd);
    let out = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| anyhow!("o {} demorou demais para converter", office_name(app)))??;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if err.contains("NO_OFFICE") {
        bail!("o Microsoft {} não está instalado neste computador", office_name(app));
    }
    let first = err.lines().next().unwrap_or("erro desconhecido");
    bail!("{}: {first}", office_name(app))
}

fn office_name(app: &str) -> &'static str {
    match app {
        "word" => "Word",
        "excel" => "Excel",
        _ => "PowerPoint",
    }
}

fn hide_window(cmd: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_file_offers_its_formats() {
        assert_eq!(targets_for("PDF"), &["docx", "epub", "txt"]);
        assert!(targets_for("docx").contains(&"pdf"));
        assert!(targets_for("xlsx").contains(&"csv"));
        assert!(targets_for("csv").contains(&"xlsx"));
        assert!(targets_for("pptx").contains(&"pdf"));
        assert!(targets_for("zip").is_empty());
        assert!(targets_for("mp4").is_empty());
    }

    #[test]
    fn the_steps_go_through_word_excel_powerpoint_or_pandoc() {
        let engines = |from, to| plan(from, to).unwrap().iter().map(|s| (s.engine, s.to)).collect::<Vec<_>>();
        assert_eq!(engines("pdf", "docx"), vec![(Engine::Word, "docx")]);
        assert_eq!(engines("pdf", "epub"), vec![(Engine::Word, "docx"), (Engine::Pandoc, "epub")]);
        assert_eq!(engines("docx", "epub"), vec![(Engine::Pandoc, "epub")]);
        assert_eq!(engines("doc", "epub"), vec![(Engine::Word, "docx"), (Engine::Pandoc, "epub")]);
        assert_eq!(engines("docx", "pdf"), vec![(Engine::Word, "pdf")]);
        assert_eq!(engines("csv", "xlsx"), vec![(Engine::Excel, "xlsx")]);
        assert_eq!(engines("xlsx", "pdf"), vec![(Engine::Excel, "pdf")]);
        assert_eq!(engines("pptx", "pdf"), vec![(Engine::PowerPoint, "pdf")]);
        assert_eq!(engines("txt", "epub"), vec![(Engine::Pandoc, "epub")]);
        assert_eq!(engines("md", "pdf"), vec![(Engine::Pandoc, "docx"), (Engine::Word, "pdf")]);
        assert!(plan("zip", "pdf").is_err());
        assert!(plan("pdf", "xlsx").is_err());
        // Every Office step has a format number.
        for from in ["pdf", "docx", "doc", "odt", "rtf", "txt", "md", "xlsx", "xls", "ods", "csv", "pptx", "ppt"] {
            for to in targets_for(from) {
                for s in plan(from, to).unwrap() {
                    assert!(s.engine == Engine::Pandoc || office_format(s.engine, s.to).is_some(), "{from}→{to}: {s:?}");
                }
            }
        }
    }

    #[test]
    fn the_converted_file_takes_a_free_name() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(free_path(tmp.path(), "Livro", "epub"), tmp.path().join("Livro.epub"));
        std::fs::write(tmp.path().join("Livro.epub"), b"x").unwrap();
        assert_eq!(free_path(tmp.path(), "Livro", "epub"), tmp.path().join("Livro (1).epub"));
    }

    /// A Word document and a text file become books (pandoc on this machine).
    #[tokio::test]
    async fn a_document_becomes_a_book() {
        if prism_video::tools::which("pandoc").is_none() {
            eprintln!("pandoc ausente: teste pulado");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let c = Converter::new(tmp.path().join("tools"));
        let txt = tmp.path().join("Meu livro.txt");
        std::fs::write(&txt, "Capítulo 1\n\nEra uma vez em Palmas.\nOutra linha.\n").unwrap();
        let epub = c.convert(&txt, "epub").await.unwrap();
        assert_eq!(epub, tmp.path().join("Meu livro.epub"));
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&epub).unwrap()).unwrap();
        let mime = {
            let mut f = zip.by_name("mimetype").unwrap();
            let mut s = String::new();
            std::io::Read::read_to_string(&mut f, &mut s).unwrap();
            s
        };
        assert_eq!(mime, "application/epub+zip");
        let opf = (0..zip.len()).map(|i| zip.by_index(i).unwrap().name().unwrap().to_string()).find(|n| n.ends_with(".opf")).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(&mut zip.by_name(&opf).unwrap(), &mut s).unwrap();
        assert!(s.contains("Meu livro"), "title from the file name: {s}");
        assert!(s.contains("pt-BR"));
        // Markdown → Word → book.
        let md = tmp.path().join("notas.md");
        std::fs::write(&md, "# Notas\n\nTexto *importante*.\n").unwrap();
        let docx = c.convert(&md, "docx").await.unwrap();
        let book = c.convert(&docx, "epub").await.unwrap();
        assert!(book.is_file() && book.extension().unwrap() == "epub");
        // No working files left behind.
        let left: Vec<_> = std::fs::read_dir(tmp.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with('.')).collect();
        assert!(left.is_empty(), "{left:?}");
    }
}
