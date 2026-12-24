mod annotate;
mod docx;
mod images;
mod math;
mod ocr;
mod office;
mod optimize;
mod pdf;
mod secure;
mod tables;
mod util;

use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::collections::BTreeMap;

struct Args {
    flags: BTreeMap<String, Vec<String>>,
}

impl Args {
    fn parse(raw: &[String]) -> Result<Args> {
        let mut flags: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut i = 0;
        while i < raw.len() {
            let token = &raw[i];
            let Some(key) = token.strip_prefix("--") else {
                bail!("argumento inesperado: {token}");
            };
            let value = if i + 1 < raw.len() && !raw[i + 1].starts_with("--") {
                i += 1;
                raw[i].clone()
            } else {
                "true".to_string()
            };
            flags.entry(key.to_string()).or_default().push(value);
            i += 1;
        }
        Ok(Args { flags })
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.flags.get(key).and_then(|v| v.first()).map(String::as_str)
    }

    fn all(&self, key: &str) -> Vec<String> {
        self.flags.get(key).cloned().unwrap_or_default()
    }

    fn req(&self, key: &str) -> Result<&str> {
        self.get(key)
            .ok_or_else(|| anyhow::anyhow!("falta el argumento --{key}"))
    }
}

/// When OCR is requested, produce a temporary searchable PDF and remember it
/// so the caller can delete it afterwards.
fn prepare_source(input: &str, ocr: bool, temps: &mut Vec<std::path::PathBuf>) -> Result<String> {
    if !ocr {
        return Ok(input.to_string());
    }
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("fileforge-ocr-office-{unique}.pdf"));
    ocr::ocr_pdf(input, &tmp.to_string_lossy(), "all", 2200, "")?;
    temps.push(tmp.clone());
    Ok(tmp.to_string_lossy().to_string())
}

/// Aplica el modo matemático a una línea o celda: `unicode` (por defecto)
/// convierte LaTeX a símbolos, `latex` hace lo inverso y `plain` no toca nada.
fn math_text(text: &str, mode: &str) -> String {
    match mode {
        "latex" => math::to_latex(text),
        "plain" | "off" | "none" => text.to_string(),
        _ => math::to_unicode(text),
    }
}

fn apply_math(lines: Vec<(u32, Vec<String>)>, mode: &str) -> Vec<(u32, Vec<String>)> {
    lines
        .into_iter()
        .map(|(page, ls)| (page, ls.into_iter().map(|l| math_text(&l, mode)).collect()))
        .collect()
}

/// Valida que una ruta no contenga traversal (`..`) ni caracteres de control.
/// Devuelve la ruta misma si es segura (sin clonar).
pub(crate) fn validate_path(p: &str) -> Result<&str> {
    if p.is_empty() {
        bail!("ruta vacía");
    }
    for c in p.chars() {
        if c.is_control() {
            bail!("ruta contiene caracteres de control no permitidos");
        }
    }
    // Rechazar traversal de directorios
    for part in p.split(['/', '\\']) {
        if part == ".." {
            bail!("ruta no permitida: traversal de directorios detectado");
        }
    }
    Ok(p)
}

fn run(raw: &[String]) -> Result<Value> {
    if raw.is_empty() {
        bail!("uso: fileforge-core <pdf|img|office|convert|ping> ...");
    }
    let cmd = raw[0].as_str();

    if cmd == "ping" {
        return Ok(json!({
            "name": "fileforge-core",
            "version": env!("CARGO_PKG_VERSION"),
            "platform": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
        }));
    }

    if cmd == "pdf" {
        let sub = raw.get(1).map(String::as_str).unwrap_or("");
        let args = Args::parse(&raw[2..])?;
        return match sub {
            "info" => {
                let i = pdf::info(validate_path(args.req("input")?)?)?;
                Ok(json!({
                    "pages": i.pages,
                    "version": i.version,
                    "title": i.title,
                    "author": i.author,
                    "size": i.size,
                }))
            }
            "delete" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let pages = pdf::delete_pages(validate_path(args.req("input")?)?, &output, args.req("pages")?)?;
                Ok(json!({ "output": output, "pages": pages }))
            }
            "reorder" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let pages = pdf::reorder_pages(validate_path(args.req("input")?)?, &output, args.req("order")?)?;
                Ok(json!({ "output": output, "pages": pages }))
            }
            "arrange" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let pages = pdf::arrange(validate_path(args.req("input")?)?, &output, args.req("spec")?)?;
                Ok(json!({ "output": output, "pages": pages }))
            }
            "rotate" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let angle: i64 = args.get("angle").unwrap_or("90").parse()?;
                let rotated = pdf::rotate_pages(
                    validate_path(args.req("input")?)?,
                    &output,
                    args.get("pages").unwrap_or("all"),
                    angle,
                )?;
                Ok(json!({ "output": output, "rotated": rotated }))
            }
            "merge" => {
                let inputs = args.all("input");
                let output = validate_path(args.req("output")?)?.to_string();
                let pages = pdf::merge(&inputs, &output)?;
                Ok(json!({ "output": output, "pages": pages }))
            }
            "split" => {
                let outputs =
                    pdf::split(validate_path(args.req("input")?)?, args.req("outdir")?, args.get("ranges").unwrap_or("each"))?;
                Ok(json!({ "outputs": outputs }))
            }
            "text" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let chars = pdf::extract_text(validate_path(args.req("input")?)?, &output)?;
                Ok(json!({ "output": output, "chars": chars }))
            }
            "images" => {
                let outdir = args.req("outdir")?.to_string();
                let width = match args.get("width") {
                    Some(w) => Some(w.parse::<u32>()?),
                    None => None,
                };
                let outputs = pdf::render_pages(
                    validate_path(args.req("input")?)?,
                    &outdir,
                    args.get("pages").unwrap_or("all"),
                    args.get("format").unwrap_or("png"),
                    width,
                )?;
                Ok(json!({ "outputs": outputs }))
            }
            "ocr" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let width: u32 = args.get("width").unwrap_or("2200").parse()?;
                let r = ocr::ocr_pdf(
                    validate_path(args.req("input")?)?,
                    &output,
                    args.get("pages").unwrap_or("all"),
                    width,
                    args.get("lang").unwrap_or(""),
                )?;
                Ok(json!({ "output": output, "pages": r.pages, "chars": r.chars, "language": r.language }))
            }
            "compress" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let dpi: u32 = args.get("dpi").unwrap_or("150").parse()?;
                let quality: u8 = args.get("quality").unwrap_or("75").parse()?;
                let stats = optimize::compress(
                    validate_path(args.req("input")?)?,
                    &output,
                    args.get("level").unwrap_or("light"),
                    dpi,
                    quality,
                )?;
                Ok(json!({ "output": output, "before": stats.before, "after": stats.after }))
            }
            "watermark" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let opacity: f32 = args.get("opacity").unwrap_or("0.25").parse()?;
                let angle: f32 = args.get("angle").unwrap_or("45").parse()?;
                let size: f32 = args.get("size").unwrap_or("48").parse()?;
                let pages = annotate::watermark(
                    validate_path(args.req("input")?)?,
                    &output,
                    args.req("text")?,
                    opacity,
                    angle,
                    size,
                    args.get("color").unwrap_or("#666666"),
                    args.get("pages").unwrap_or("all"),
                )?;
                Ok(json!({ "output": output, "pages": pages }))
            }
            "stamp" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let x: f32 = args.get("x").unwrap_or("0.6").parse()?;
                let y: f32 = args.get("y").unwrap_or("0.08").parse()?;
                let width: f32 = args.get("width").unwrap_or("0.25").parse()?;
                let opacity: f32 = args.get("opacity").unwrap_or("1").parse()?;
                let pages = annotate::stamp_image(
                    validate_path(args.req("input")?)?,
                    &output,
                    args.req("image")?,
                    args.get("pages").unwrap_or("all"),
                    x,
                    y,
                    width,
                    opacity,
                )?;
                Ok(json!({ "output": output, "pages": pages }))
            }
            "protect" => {
                let output = validate_path(args.req("output")?)?.to_string();
                let options = secure::ProtectOptions {
                    allow_print: args.get("no-print").is_none(),
                    allow_copy: args.get("no-copy").is_none(),
                    allow_modify: args.get("no-modify").is_none(),
                };
                secure::protect(
                    validate_path(args.req("input")?)?,
                    &output,
                    args.get("user-pass").unwrap_or(""),
                    args.get("owner-pass").unwrap_or(""),
                    &options,
                )?;
                Ok(json!({ "output": output, "protected": true }))
            }
            "unprotect" => {
                let output = validate_path(args.req("output")?)?.to_string();
                secure::unprotect(
                    validate_path(args.req("input")?)?,
                    &output,
                    args.get("password").unwrap_or(""),
                )?;
                Ok(json!({ "output": output, "protected": false }))
            }
            "to-word" => {
                let input = validate_path(args.req("input")?)?;
                let output = validate_path(args.req("output")?)?.to_string();
                let pages = args.get("pages").unwrap_or("all");
                let lines = if args.get("ocr").is_some() {
                    let width: u32 = args.get("width").unwrap_or("2200").parse()?;
                    ocr::ocr_lines(input, pages, width, args.get("lang").unwrap_or(""))?
                } else {
                    tables::extract_lines(input, pages)?
                };
                let lines = apply_math(lines, args.get("math").unwrap_or("unicode"));
                let paragraphs = docx::lines_to_docx(&lines, &output)?;
                Ok(json!({ "output": output, "paragraphs": paragraphs }))
            }
            "to-excel" => {                let input = validate_path(args.req("input")?)?;
                let output = validate_path(args.req("output")?)?.to_string();
                let mut temps = Vec::new();
                let source = prepare_source(input, args.get("ocr").is_some(), &mut temps)?;
                let table = tables::extract(&source, args.get("pages").unwrap_or("all"))?;
                let mode = args.get("math").unwrap_or("unicode");
                let rows: Vec<Vec<String>> = table
                    .rows
                    .iter()
                    .map(|r| r.iter().map(|c| math_text(c, mode)).collect())
                    .collect();
                let out_ext = util::ext_lower(&output);
                let result = if out_ext == "csv" || out_ext == "txt" {
                    tables::write_csv(&rows, &output)?;
                    output.clone()
                } else {
                    let csv = std::env::temp_dir()
                        .join(format!("fileforge-tabla-{}.csv", std::process::id()));
                    tables::write_csv(&rows, &csv.to_string_lossy())?;
                    let out = office::csv_to_xlsx(&csv.to_string_lossy(), &output);
                    let _ = std::fs::remove_file(&csv);
                    out?
                };
                for t in temps {
                    let _ = std::fs::remove_file(t);
                }
                Ok(json!({ "output": result, "rows": rows.len(), "columns": table.columns }))
            }
            _ => bail!("subcomando pdf desconocido: {sub}"),
        };
    }

    if cmd == "img" {
        let sub = raw.get(1).map(String::as_str).unwrap_or("");
        let args = Args::parse(&raw[2..])?;
        return match sub {
            "convert" => {
                let output = validate_path(args.req("output")?)?.to_string();
                images::convert(validate_path(args.req("input")?)?, &output, args.get("format"))?;
                Ok(json!({ "output": output }))
            }
            "to-pdf" => {
                let inputs = args.all("input");
                let output = validate_path(args.req("output")?)?.to_string();
                let pages = images::images_to_pdf(&inputs, &output)?;
                Ok(json!({ "output": output, "pages": pages }))
            }
            _ => bail!("subcomando img desconocido: {sub}"),
        };
    }

    if cmd == "office" {
        let sub = raw.get(1).map(String::as_str).unwrap_or("");
        let args = Args::parse(&raw[2..])?;
        return match sub {
            "to-pdf" => {
                let output =
                    office::office_to_pdf(validate_path(args.req("input")?)?, validate_path(args.req("output")?)?)?;
                Ok(json!({ "output": output }))
            }
            _ => bail!("subcomando office desconocido: {sub}"),
        };
    }

    if cmd == "convert" {
        let args = Args::parse(&raw[1..])?;
        let input = validate_path(args.req("input")?)?;
        let output = validate_path(args.req("output")?)?;
        let in_ext = util::ext_lower(input);
        let out_ext = util::ext_lower(output);
        if util::is_office(input) {
            let out = office::office_to_pdf(input, output)?;
            return Ok(json!({ "output": out }));
        }
        if util::is_image(input) {
            if out_ext == "pdf" {
                let pages = images::images_to_pdf(&[input.to_string()], output)?;
                return Ok(json!({ "output": output, "pages": pages }));
            }
            images::convert(input, output, args.get("format"))?;
            return Ok(json!({ "output": output }));
        }
        if in_ext == "pdf" {
            if out_ext == "txt" || out_ext == "text" {
                let chars = pdf::extract_text(input, output)?;
                return Ok(json!({ "output": output, "chars": chars }));
            }
            let out = office::copy_file(input, output)?;
            return Ok(json!({ "output": out }));
        }
        bail!("no sé convertir .{in_ext} a .{out_ext} (soportado: imágenes, PDF y documentos de Office)");
    }

    bail!("comando desconocido: {cmd}");
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match run(&raw) {
        Ok(result) => println!("{}", json!({ "ok": true, "result": result })),
        Err(e) => {
            println!("{}", json!({ "ok": false, "error": format!("{e:#}") }));
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::validate_path;

    #[test]
    fn validate_path_simple_ok() {
        assert_eq!(validate_path("C:/Users/test/file.pdf").unwrap(), "C:/Users/test/file.pdf");
    }

    #[test]
    fn validate_path_traversal_fails() {
        assert!(validate_path("../windows/win.ini").is_err());
        assert!(validate_path("..\\..\\windows\\win.ini").is_err());
        assert!(validate_path("a/../../b").is_err());
    }

    #[test]
    fn validate_path_control_char_fails() {
        assert!(validate_path("file\x07.pdf").is_err());
        assert!(validate_path("file\x1b.pdf").is_err());
    }

    #[test]
    fn validate_path_empty_fails() {
        assert!(validate_path("").is_err());
    }
}
