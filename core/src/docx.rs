use anyhow::{Context, Result};
use std::path::Path;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOCUMENT_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#;

const DOCUMENT_TAIL: &str = r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="709" w:footer="709" w:gutter="0"/></w:sectPr></w:body></w:document>"#;

/// Carácter válido para XML 1.0 (Word rechaza el documento si hay otros).
fn is_xml_char(c: char) -> bool {
    let n = c as u32;
    matches!(c, '\t' | '\n' | '\r')
        || (0x20..=0xD7FF).contains(&n)
        || (0xE000..=0xFFFD).contains(&n)
        || (0x10000..=0x10FFFF).contains(&n)
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        // Los PDF con fuentes sin mapa Unicode pueden devolver caracteres de
        // control (0x00-0x1F) que rompen el XML de Word: se neutralizan.
        let c = if is_xml_char(c) { c } else { ' ' };
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Escribe las líneas ya extraídas (p. ej. del OCR) como DOCX.
pub fn lines_to_docx(pages: &[(u32, Vec<String>)], output: &str) -> Result<usize> {
    let mut body = String::new();
    let mut paragraphs = 0usize;

    for (i, (_, lines)) in pages.iter().enumerate() {
        if i > 0 && !lines.is_empty() {
            body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
        }
        for line in lines {
            body.push_str(r#"<w:p><w:r><w:t xml:space="preserve">"#);
            body.push_str(&xml_escape(line));
            body.push_str("</w:t></w:r></w:p>");
            paragraphs += 1;
        }
    }

    if paragraphs == 0 {
        anyhow::bail!("no se encontró texto en el PDF (si es un escaneado, activa OCR)");
    }

    let document = format!("{DOCUMENT_HEAD}{body}{DOCUMENT_TAIL}");
    write_zip(
        output,
        &[
            ("[Content_Types].xml", CONTENT_TYPES),
            ("_rels/.rels", RELS),
            ("word/document.xml", &document),
        ],
    )?;
    Ok(paragraphs)
}

/* ---------- ZIP mínimo (entradas sin compresión) ---------- */

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn u16le(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn u32le(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_zip(output: &str, files: &[(&str, &str)]) -> Result<()> {
    let mut buf: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut offset: u32 = 0;

    for (name, content) in files {
        let name = name.as_bytes();
        let data = content.as_bytes();
        let crc = crc32(data);
        let size = data.len() as u32;

        // Cabecera local
        u32le(&mut buf, 0x0403_4b50);
        u16le(&mut buf, 20);
        u16le(&mut buf, 0x0800); // nombres en UTF-8
        u16le(&mut buf, 0); // sin compresión
        u16le(&mut buf, 0); // hora
        u16le(&mut buf, 0x21); // fecha 1980-01-01
        u32le(&mut buf, crc);
        u32le(&mut buf, size);
        u32le(&mut buf, size);
        u16le(&mut buf, name.len() as u16);
        u16le(&mut buf, 0);
        buf.extend_from_slice(name);
        buf.extend_from_slice(data);

        // Entrada del directorio central
        u32le(&mut central, 0x0201_4b50);
        u16le(&mut central, 20);
        u16le(&mut central, 20);
        u16le(&mut central, 0x0800);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u16le(&mut central, 0x21);
        u32le(&mut central, crc);
        u32le(&mut central, size);
        u32le(&mut central, size);
        u16le(&mut central, name.len() as u16);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u32le(&mut central, 0);
        u32le(&mut central, offset);
        central.extend_from_slice(name);

        offset += 30 + name.len() as u32 + size;
    }

    let cd_offset = buf.len() as u32;
    let cd_size = central.len() as u32;
    buf.extend_from_slice(&central);
    u32le(&mut buf, 0x0605_4b50);
    u16le(&mut buf, 0);
    u16le(&mut buf, 0);
    u16le(&mut buf, files.len() as u16);
    u16le(&mut buf, files.len() as u16);
    u32le(&mut buf, cd_size);
    u32le(&mut buf, cd_offset);
    u16le(&mut buf, 0);

    if let Some(dir) = Path::new(output).parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).ok();
        }
    }
    std::fs::write(output, &buf).with_context(|| format!("no se pudo escribir {output}"))?;
    Ok(())
}
