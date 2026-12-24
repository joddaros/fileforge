use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

const PS_SCRIPT: &str = r#"
param([string]$In, [string]$Out)
$ErrorActionPreference = 'Stop'
$ext = [System.IO.Path]::GetExtension($In).ToLowerInvariant()
$outDir = [System.IO.Path]::GetDirectoryName($Out)
if ($outDir -and -not (Test-Path -LiteralPath $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }
$app = $null
try {
  switch -Regex ($ext) {
    '^\.(doc|docx|rtf|odt|txt)$' {
      $app = New-Object -ComObject Word.Application
      $app.Visible = $false
      $app.DisplayAlerts = 0
      $doc = $app.Documents.Open($In, $false, $true)
      $doc.ExportAsFixedFormat($Out, 17)
      $doc.Close(0)
      break
    }
    '^\.(xls|xlsx|csv|ods)$' {
      $app = New-Object -ComObject Excel.Application
      $app.Visible = $false
      $app.DisplayAlerts = $false
      $wb = $app.Workbooks.Open($In)
      $wb.ExportAsFixedFormat(0, $Out)
      $wb.Close($false)
      break
    }
    '^\.(ppt|pptx|odp)$' {
      $app = New-Object -ComObject PowerPoint.Application
      $pres = $app.Presentations.Open($In, $true, $false, $false)
      $pres.SaveAs($Out, 32)
      $pres.Close()
      break
    }
    default { throw "Extension no soportada: $ext" }
  }
} finally {
  if ($app) {
    try { $app.Quit() } catch {}
    try { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($app) } catch {}
  }
  [GC]::Collect()
}
"#;

fn absolute(path: &str) -> Result<PathBuf> {
    let p = Path::new(path);
    if p.is_absolute() {
        Ok(p.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(p))
    }
}

/// Convert an Office document to PDF using Microsoft Office (Windows COM),
/// falling back to LibreOffice when it is installed.
pub fn office_to_pdf(input: &str, output: &str) -> Result<String> {
    let input_abs = absolute(input)?;
    if !input_abs.exists() {
        bail!("no existe el archivo {input}");
    }
    let output_abs = absolute(output)?;
    if let Some(dir) = output_abs.parent() {
        std::fs::create_dir_all(dir).ok();
    }

    let script_path =
        std::env::temp_dir().join(format!("fileforge-office-{}.ps1", std::process::id()));
    std::fs::write(&script_path, PS_SCRIPT)?;

    let result = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .arg("-In")
        .arg(&input_abs)
        .arg("-Out")
        .arg(&output_abs)
        .output();
    let _ = std::fs::remove_file(&script_path);

    match result {
        Ok(out) if out.status.success() && output_abs.exists() => {
            Ok(output_abs.to_string_lossy().to_string())
        }
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            if let Some(soffice) = find_soffice() {
                if libretry(&soffice, &input_abs, &output_abs).is_ok() {
                    return Ok(output_abs.to_string_lossy().to_string());
                }
            }
            bail!(
                "no se pudo convertir el documento: {}{}",
                stdout.trim(),
                stderr.trim()
            )
        }
        Err(e) => {
            if let Some(soffice) = find_soffice() {
                if libretry(&soffice, &input_abs, &output_abs).is_ok() {
                    return Ok(output_abs.to_string_lossy().to_string());
                }
            }
            bail!("no se pudo ejecutar Microsoft Office: {e}")
        }
    }
}

fn find_soffice() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files\LibreOffice\program\soffice.exe",
        r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
    ];
    for c in candidates {
        let p = Path::new(c);
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    None
}

fn libretry(soffice: &Path, input: &Path, output: &Path) -> Result<()> {
    let outdir = output.parent().unwrap_or(Path::new("."));
    let status = Command::new(soffice)
        .args(["--headless", "--convert-to", "pdf", "--outdir"])
        .arg(outdir)
        .arg(input)
        .status()?;
    if !status.success() {
        bail!("LibreOffice falló");
    }
    let produced = outdir.join(
        input
            .file_stem()
            .map(|s| format!("{}.pdf", s.to_string_lossy()))
            .unwrap_or_default(),
    );
    if produced.exists() && produced != output {
        std::fs::rename(&produced, output).ok();
    }
    if output.exists() {
        Ok(())
    } else {
        bail!("LibreOffice no generó el PDF")
    }
}

pub fn copy_file(input: &str, output: &str) -> Result<String> {
    if let Some(dir) = Path::new(output).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    std::fs::copy(input, output)?;
    Ok(output.to_string())
}

const CSV_TO_XLSX_PS: &str = r#"
param([string]$In, [string]$Out)
$ErrorActionPreference = 'Stop'
$excel = $null
try {
  $excel = New-Object -ComObject Excel.Application
  $excel.Visible = $false
  $excel.DisplayAlerts = $false
  $wb = $excel.Workbooks.Open($In)
  $wb.SaveAs($Out, 51)
  $wb.Close($false)
} finally {
  if ($excel) {
    try { $excel.Quit() } catch {}
    try { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($excel) } catch {}
  }
  [GC]::Collect()
}
"#;

fn run_ps(script: &str, input: &Path, output: &Path) -> Result<()> {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let script_path = std::env::temp_dir().join(format!(
        "fileforge-office-{}-{unique}.ps1",
        std::process::id()
    ));
    std::fs::write(&script_path, script)?;
    let result = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .arg("-In")
        .arg(input)
        .arg("-Out")
        .arg(output)
        .output();
    let _ = std::fs::remove_file(&script_path);

    match result {
        Ok(out) if out.status.success() && output.exists() => Ok(()),
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            bail!(
                "Microsoft Office no pudo completar la conversión: {}{}",
                stdout.trim(),
                stderr.trim()
            )
        }
        Err(e) => bail!("no se pudo ejecutar Microsoft Office: {e}"),
    }
}

/// Convert a CSV file into a real Excel workbook using Microsoft Excel.
pub fn csv_to_xlsx(csv: &str, output: &str) -> Result<String> {
    let csv_abs = absolute(csv)?;
    if !csv_abs.exists() {
        bail!("no existe el archivo {csv}");
    }
    let output_abs = absolute(output)?;
    if let Some(dir) = output_abs.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    run_ps(CSV_TO_XLSX_PS, &csv_abs, &output_abs)?;
    Ok(output_abs.to_string_lossy().to_string())
}
