use crate::math;
use crate::pdf;
use crate::util;
use anyhow::{Context, Result};
use pdfium_render::prelude::Pdfium;
use std::path::Path;

pub struct ExtractedTable {
    pub rows: Vec<Vec<String>>,
    pub columns: usize,
}

struct Glyph {
    ch: char,
    x: f32,
    y: f32,
    size: f32,
}

/// Extract text grouped into rows and columns using pdfium glyph positions.
/// It is a heuristic: good for simple tables and text documents.
pub fn extract(input: &str, pages_spec: &str) -> Result<ExtractedTable> {
    pdf::with_pdfium(|pdfium| extract_with(pdfium, input, pages_spec))
}

fn extract_with(pdfium: &Pdfium, input: &str, pages_spec: &str) -> Result<ExtractedTable> {
    let doc = pdfium
        .load_pdf_from_file(input, None)
        .map_err(|e| anyhow::anyhow!("no se pudo abrir {input}: {e}"))?;
    let total = doc.pages().len() as u32;
    let nums: Vec<u32> = if pages_spec.eq_ignore_ascii_case("all") || pages_spec.trim().is_empty() {
        (1..=total).collect()
    } else {
        util::parse_page_set(pages_spec, total)?
    };

    let mut all_lines: Vec<Vec<String>> = Vec::new();

    for n in nums {
        let page = doc
            .pages()
            .get(n as i32 - 1)
            .map_err(|e| anyhow::anyhow!("página {n}: {e}"))?;
        let text = page
            .text()
            .map_err(|e| anyhow::anyhow!("página {n}: {e}"))?;

        let mut glyphs: Vec<Glyph> = Vec::new();
        for ch in text.chars().iter() {
            let Some(c) = ch.unicode_char() else { continue };
            let Ok((x, y)) = ch.origin() else { continue };
            glyphs.push(Glyph {
                ch: c,
                x: x.value,
                y: y.value,
                size: ch.scaled_font_size().value.max(4.0),
            });
        }
        if glyphs.is_empty() {
            continue;
        }
        // Top to bottom, left to right.
        glyphs.sort_by(|a, b| {
            b.y.partial_cmp(&a.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
        });

        // Group glyphs into lines by baseline proximity.
        let mut lines: Vec<Vec<Glyph>> = Vec::new();
        for g in glyphs {
            let tol = g.size.max(6.0) * 0.6;
            match lines.last_mut() {
                Some(line) if (line[0].y - g.y).abs() <= tol => line.push(g),
                _ => lines.push(vec![g]),
            }
        }

        // Split each line into words.
        let mut page_words: Vec<(usize, f32, String, f32)> = Vec::new(); // (line, x, word, size)
        for (li, mut line) in lines.into_iter().enumerate() {
            line.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
            let mut current = String::new();
            let mut start_x = 0.0f32;
            let mut prev_end = 0.0f32;
            let mut size = 0.0f32;
            let mut first = true;
            for g in &line {
                let gap = g.x - prev_end;
                let is_space = g.ch.is_whitespace();
                if first {
                    start_x = g.x;
                    size = g.size;
                    first = false;
                }
                if (!current.is_empty() && gap > g.size * 0.55) || (is_space && !current.is_empty()) {
                    page_words.push((li, start_x, current.clone(), size));
                    current.clear();
                    start_x = g.x;
                }
                if !is_space {
                    if current.is_empty() {
                        start_x = g.x;
                        size = g.size;
                    }
                    current.push(g.ch);
                }
                prev_end = g.x + g.size * 0.5;
            }
            if !current.is_empty() {
                page_words.push((li, start_x, current, size));
            }
        }

        // Cluster word start positions into columns.
        let mut xs: Vec<f32> = page_words.iter().map(|w| w.1).collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let avg_size: f32 = if page_words.is_empty() {
            10.0
        } else {
            page_words.iter().map(|w| w.3).sum::<f32>() / page_words.len() as f32
        };
        let tol = (avg_size * 1.6).max(14.0);
        let mut centers: Vec<f32> = Vec::new();
        for x in xs {
            match centers.last_mut() {
                Some(last) if x - *last <= tol => *last = (*last + x) / 2.0,
                _ => centers.push(x),
            }
        }
        if centers.is_empty() {
            continue;
        }

        // Build a grid for this page.
        let line_count = page_words.iter().map(|w| w.0).max().unwrap_or(0) + 1;
        let mut grid: Vec<Vec<String>> = vec![vec![String::new(); centers.len()]; line_count];
        for (li, x, word, _) in page_words {
            let col = centers
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    ((*a - x).abs())
                        .partial_cmp(&((*b - x).abs()))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0);
            let cell = &mut grid[li][col];
            if !cell.is_empty() {
                cell.push(' ');
            }
            cell.push_str(&word);
        }
        all_lines.extend(grid);
    }

    // Drop empty rows and trailing empty columns.
    let columns = all_lines.iter().map(|r| r.len()).max().unwrap_or(0);
    let rows: Vec<Vec<String>> = all_lines
        .into_iter()
        .filter(|r| r.iter().any(|c| !c.trim().is_empty()))
        .map(|mut r| {
            while r.last().map(|c| c.trim().is_empty()).unwrap_or(false) {
                r.pop();
            }
            r
        })
        .collect();

    Ok(ExtractedTable { rows, columns })
}

fn csv_escape(cell: &str) -> String {
    if cell.contains(',') || cell.contains('"') || cell.contains('\n') || cell.contains('\r') {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_string()
    }
}

pub fn write_csv(rows: &[Vec<String>], output: &str) -> Result<()> {    let mut out = String::new();
    for row in rows {
        let line: Vec<String> = row.iter().map(|c| csv_escape(c)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    if let Some(dir) = Path::new(output).parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).ok();
        }
    }
    std::fs::write(output, out).with_context(|| format!("no se pudo escribir {output}"))?;
    Ok(())
}

/// Extrae el texto de cada página como líneas simples (para DOCX/TXT).
pub fn extract_lines(input: &str, pages_spec: &str) -> Result<Vec<(u32, Vec<String>)>> {
    pdf::with_pdfium(|pdfium| extract_lines_with(pdfium, input, pages_spec))
}

fn extract_lines_with(pdfium: &Pdfium, input: &str, pages_spec: &str) -> Result<Vec<(u32, Vec<String>)>> {
    let doc = pdfium
        .load_pdf_from_file(input, None)
        .map_err(|e| anyhow::anyhow!("no se pudo abrir {input}: {e}"))?;
    let total = doc.pages().len() as u32;
    let nums: Vec<u32> = if pages_spec.eq_ignore_ascii_case("all") || pages_spec.trim().is_empty() {
        (1..=total).collect()
    } else {
        util::parse_page_set(pages_spec, total)?
    };

    let mut out = Vec::new();
    for n in nums {
        let page = doc
            .pages()
            .get(n as i32 - 1)
            .map_err(|e| anyhow::anyhow!("página {n}: {e}"))?;
        let text = page.text().map_err(|e| anyhow::anyhow!("página {n}: {e}"))?;

        let mut glyphs: Vec<Glyph> = Vec::new();
        for ch in text.chars().iter() {
            let Some(c) = ch.unicode_char() else { continue };
            let Ok((x, y)) = ch.origin() else { continue };
            glyphs.push(Glyph {
                ch: c,
                x: x.value,
                y: y.value,
                size: ch.scaled_font_size().value.max(4.0),
            });
        }
        if glyphs.is_empty() {
            continue;
        }
        glyphs.sort_by(|a, b| {
            b.y.partial_cmp(&a.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
        });

        let mut lines: Vec<Vec<Glyph>> = Vec::new();
        for g in glyphs {
            let tol = g.size.max(6.0) * 0.6;
            match lines.last_mut() {
                Some(line) if (line[0].y - g.y).abs() <= tol => line.push(g),
                _ => lines.push(vec![g]),
            }
        }

        let mut page_lines = Vec::new();
        for mut line in lines {
            line.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
            let mut sizes: Vec<f32> = line.iter().map(|g| g.size).collect();
            sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let median = sizes[sizes.len() / 2].max(4.0);
            let big: Vec<f32> = line.iter().filter(|g| g.size >= median * 0.8).map(|g| g.y).collect();
            let base_y = if big.is_empty() {
                line[0].y
            } else {
                big.iter().sum::<f32>() / big.len() as f32
            };
            let kinds: Vec<u8> = line
                .iter()
                .map(|g| {
                    if g.size < median * 0.8 {
                        let dy = g.y - base_y;
                        if dy > median * 0.25 {
                            return 1;
                        }
                        if dy < -median * 0.25 {
                            return 2;
                        }
                    }
                    0
                })
                .collect();

            let mut s = String::new();
            let mut prev_end = 0.0f32;
            let mut first = true;
            let mut idx = 0;
            while idx < line.len() {
                let kind = kinds[idx];
                let mut end = idx + 1;
                while end < line.len() && kinds[end] == kind {
                    end += 1;
                }
                let run = &line[idx..end];
                if !first && run[0].x - prev_end > run[0].size * 0.55 {
                    s.push(' ');
                }
                if kind == 0 {
                    for g in run {
                        if g.ch.is_whitespace() {
                            if !s.ends_with(' ') {
                                s.push(' ');
                            }
                        } else {
                            s.push(g.ch);
                        }
                        prev_end = g.x + g.size * 0.5;
                    }
                } else {
                    let mapped: Option<String> = run
                        .iter()
                        .map(|g| if kind == 1 { math::sup_of(g.ch) } else { math::sub_of(g.ch) })
                        .collect();
                    match mapped {
                        Some(m) => s.push_str(&m),
                        None => {
                            for g in run {
                                s.push(g.ch);
                            }
                        }
                    }
                    let last = run.last().unwrap();
                    prev_end = last.x + last.size * 0.5;
                }
                first = false;
                idx = end;
            }
            let text = math::normalize(s.trim());
            if !text.is_empty() {
                page_lines.push(text);
            }
        }
        out.push((n, page_lines));
    }
    Ok(out)
}
