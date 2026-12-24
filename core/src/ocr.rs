use crate::pdf;
use crate::util;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const OCR_PS: &str = r##"
param([Parameter(Mandatory=$true)][string]$Dir, [string]$Lang = '')
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($WinRtTask, $ResultType) {
  $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
  $netTask = $asTask.Invoke($null, @($WinRtTask))
  $netTask.Wait(-1) | Out-Null
  $netTask.Result
}
[Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime] | Out-Null
[Windows.Media.Ocr.OcrEngine,Windows.Media,ContentType=WindowsRuntime] | Out-Null
[Windows.Globalization.Language,Windows.Globalization,ContentType=WindowsRuntime] | Out-Null

$engine = $null
if ($Lang) {
  $language = [Windows.Globalization.Language]::new($Lang)
  $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($language)
}
if (-not $engine) { $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages() }
if (-not $engine) {
  $language = [Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages | Select-Object -First 1
  if ($language) { $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($language) }
}
if (-not $engine) { throw 'No hay motor OCR de Windows disponible' }

$results = @()
foreach ($file in (Get-ChildItem -LiteralPath $Dir -Filter '*.png' | Sort-Object Name)) {
  $storage = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($file.FullName)) ([Windows.Storage.StorageFile])
  $stream = Await ($storage.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
  $decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
  $bitmap = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
  $ocr = Await ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
  $lines = @()
  foreach ($line in $ocr.Lines) {
    $words = @()
    foreach ($w in $line.Words) {
      $r = $w.BoundingRect
      $words += [pscustomobject]@{ text = $w.Text; x = [double]$r.X; y = [double]$r.Y; w = [double]$r.Width; h = [double]$r.Height }
    }
    $lines += [pscustomobject]@{ text = $line.Text; words = $words }
  }
  $results += [pscustomobject]@{ file = $file.Name; width = $bitmap.PixelWidth; height = $bitmap.PixelHeight; language = $engine.RecognizerLanguage.LanguageTag; lines = $lines }
  $stream.Dispose()
}
ConvertTo-Json -InputObject @($results) -Depth 10 -Compress
"##;

#[derive(Deserialize)]
struct OcrFile {
    file: String,
    width: u32,
    height: u32,
    #[serde(default)]
    language: String,
    lines: Vec<OcrLine>,
}

#[derive(Deserialize)]
struct OcrLine {
    text: String,
    words: Vec<OcrWord>,
}

#[derive(Deserialize)]
struct OcrWord {
    text: String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

pub struct OcrResult {
    pub pages: u32,
    pub chars: usize,
    pub language: String,
}

fn page_number_from_name(name: &str) -> Option<u32> {
    let idx = name.rfind("_pagina")?;
    let rest = &name[idx + 7..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "fileforge-ocr-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    dir
}

fn run_engine(dir: &Path, lang: &str) -> Result<Vec<OcrFile>> {
    let script_path = dir.join("ocr.ps1");
    std::fs::write(&script_path, OCR_PS)?;
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .arg("-Dir")
        .arg(dir)
        .arg("-Lang")
        .arg(lang)
        .output()
        .context("no se pudo ejecutar PowerShell para el OCR")?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let out = String::from_utf8_lossy(&output.stdout);
        bail!("el OCR falló: {}{}", out.trim(), err.trim());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value =
        serde_json::from_str(stdout.trim()).context("respuesta OCR inválida")?;
    let list = match value {
        serde_json::Value::Array(items) => items,
        other => vec![other],
    };
    let mut files = Vec::new();
    for item in list {
        files.push(serde_json::from_value::<OcrFile>(item)?);
    }
    Ok(files)
}

/// OCR the selected pages. Writes a searchable PDF (invisible text layer) when
/// `output` ends in .pdf, or plain text when it ends in .txt.
pub fn ocr_pdf(
    input: &str,
    output: &str,
    pages_spec: &str,
    width: u32,
    lang: &str,
) -> Result<OcrResult> {
    let work = temp_dir();
    std::fs::create_dir_all(&work)?;
    let result = ocr_inner(input, output, pages_spec, width, lang, &work);
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// OCR the selected pages and return the recognized text lines per page.
pub fn ocr_lines(
    input: &str,
    pages_spec: &str,
    width: u32,
    lang: &str,
) -> Result<Vec<(u32, Vec<String>)>> {
    let work = temp_dir();
    std::fs::create_dir_all(&work)?;
    let result = (|| {
        pdf::render_pages(input, &work.to_string_lossy(), pages_spec, "png", Some(width.max(600)))?;
        let mut by_page: BTreeMap<u32, OcrFile> = BTreeMap::new();
        for file in run_engine(&work, lang)? {
            if let Some(n) = page_number_from_name(&file.file) {
                by_page.insert(n, file);
            }
        }
        if by_page.is_empty() {
            bail!("el OCR no devolvió resultados");
        }
        Ok(by_page
            .into_iter()
            .map(|(n, f)| {
                let lines = f
                    .lines
                    .iter()
                    .map(|l| l.text.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .collect();
                (n, lines)
            })
            .collect())
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn ocr_inner(
    input: &str,
    output: &str,
    pages_spec: &str,
    width: u32,
    lang: &str,
    work: &Path,
) -> Result<OcrResult> {
    pdf::render_pages(input, &work.to_string_lossy(), pages_spec, "png", Some(width.max(600)))?;

    let mut doc = pdf::load(input)?;
    let total = doc.get_pages().len() as u32;
    let nums: Vec<u32> = if pages_spec.eq_ignore_ascii_case("all") || pages_spec.trim().is_empty() {
        (1..=total).collect()
    } else {
        util::parse_page_set(pages_spec, total)?
    };

    let files = run_engine(work, lang)?;
    let mut by_page: BTreeMap<u32, OcrFile> = BTreeMap::new();
    for file in files {
        if let Some(n) = page_number_from_name(&file.file) {
            if nums.contains(&n) {
                by_page.insert(n, file);
            }
        }
    }
    if by_page.is_empty() {
        bail!("el OCR no devolvió resultados");
    }

    let language = by_page
        .values()
        .find(|f| !f.language.is_empty())
        .map(|f| f.language.clone())
        .unwrap_or_default();
    let chars: usize = by_page
        .values()
        .flat_map(|f| f.lines.iter())
        .map(|l| l.text.chars().count())
        .sum();

    let out_ext = util::ext_lower(output);
    if out_ext == "txt" || out_ext == "text" {
        let mut text = String::new();
        for (n, file) in &by_page {
            if by_page.len() > 1 {
                text.push_str(&format!("--- Página {n} ---\n"));
            }
            for line in &file.lines {
                text.push_str(&line.text);
                text.push('\n');
            }
        }
        if let Some(dir) = Path::new(output).parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).ok();
            }
        }
        std::fs::write(output, text)?;
        return Ok(OcrResult { pages: by_page.len() as u32, chars, language });
    }

    let font_id = pdf::add_helvetica(&mut doc);
    let pages = doc.get_pages();
    for (n, file) in &by_page {
        let Some(pid) = pages.get(n).copied() else { continue };
        add_text_layer(&mut doc, pid, file, font_id)?;
    }
    pdf::save_to(&mut doc, output)?;

    Ok(OcrResult { pages: by_page.len() as u32, chars, language })
}

/// Append invisible text (render mode 3) matching the OCR word boxes.
fn add_text_layer(
    doc: &mut lopdf::Document,
    pid: lopdf::ObjectId,
    ocr: &OcrFile,
    font_id: lopdf::ObjectId,
) -> Result<()> {
    if ocr.width == 0 || ocr.height == 0 {
        return Ok(());
    }
    let (llx, lly, urx, ury) = pdf::page_box(doc, pid)?;
    let rot = pdf::page_rotation(doc, pid)?;
    let pw = urx - llx;
    let ph = ury - lly;
    let (dw, dh) = if rot == 90 || rot == 270 { (ph, pw) } else { (pw, ph) };
    let (a, b, c, d) = match rot {
        90 => (0.0, 1.0, -1.0, 0.0),
        180 => (-1.0, 0.0, 0.0, -1.0),
        270 => (0.0, -1.0, 1.0, 0.0),
        _ => (1.0, 0.0, 0.0, 1.0),
    };

    let mut content: Vec<u8> = b"q\nBT\n3 Tr\n".to_vec();
    for line in &ocr.lines {
        for word in &line.words {
            if word.text.trim().is_empty() || word.w <= 0.0 || word.h <= 0.0 {
                continue;
            }
            let size = (word.h / ocr.height as f32) * dh;
            if size <= 0.5 {
                continue;
            }
            let xd = (word.x / ocr.width as f32) * dw;
            let yd = (1.0 - (word.y + word.h) / ocr.height as f32) * dh;
            let (px, py) = match rot {
                90 => (llx + pw - yd, lly + xd),
                180 => (llx + pw - xd, lly + ph - yd),
                270 => (llx + yd, lly + ph - xd),
                _ => (llx + xd, lly + yd),
            };
            let target_w = (word.w / ocr.width as f32) * dw;
            let estimate = 0.52 * size * word.text.chars().count().max(1) as f32;
            let tz = (100.0 * target_w / estimate).clamp(30.0, 300.0);

            content.extend_from_slice(
                format!(
                    "{a} {b} {c} {d} {px:.2} {py:.2} Tm\n/F1 {size:.2} Tf\n{tz:.1} Tz\n("
                )
                .as_bytes(),
            );
            content.extend_from_slice(&pdf::encode_pdf_string(&format!("{} ", word.text)));
            content.extend_from_slice(b") Tj\n");
        }
    }
    content.extend_from_slice(b"ET\nQ\n");

    pdf::ensure_resource(
        doc,
        pid,
        b"Font",
        b"F1",
        lopdf::Object::Reference(font_id),
    )?;
    let stream_id = doc.add_object(lopdf::Object::Stream(lopdf::Stream::new(
        lopdf::Dictionary::new(),
        content,
    )));
    pdf::append_content(doc, pid, stream_id)?;
    Ok(())
}
