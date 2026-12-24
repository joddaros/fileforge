use crate::util;
use anyhow::{Context, Result, anyhow, bail};
use lopdf::{Document, Object, ObjectId};
use pdfium_render::prelude::{PdfRenderConfig, Pdfium};
use std::collections::BTreeMap;
use std::path::Path;

pub struct PdfInfo {
    pub pages: u32,
    pub version: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub size: u64,
}

pub fn load(path: &str) -> Result<Document> {
    Document::load(path).with_context(|| format!("no se pudo abrir el PDF {path}"))
}

pub fn save_to(doc: &mut Document, output: &str) -> Result<()> {
    if let Some(dir) = Path::new(output).parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).ok();
        }
    }
    doc.save(output)
        .with_context(|| format!("no se pudo guardar {output}"))?;
    Ok(())
}

pub fn info(path: &str) -> Result<PdfInfo> {
    let doc = load(path)?;
    let pages = doc.get_pages().len() as u32;
    let version = doc.version.clone();
    let mut title = None;
    let mut author = None;
    if let Ok(info_ref) = doc.trailer.get(b"Info").and_then(Object::as_reference) {
        if let Ok(dict) = doc.get_dictionary(info_ref) {
            title = dict
                .get(b"Title")
                .ok()
                .and_then(|o| o.as_str().ok())
                .map(|s| String::from_utf8_lossy(s).to_string());
            author = dict
                .get(b"Author")
                .ok()
                .and_then(|o| o.as_str().ok())
                .map(|s| String::from_utf8_lossy(s).to_string());
        }
    }
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Ok(PdfInfo { pages, version, title, author, size })
}

pub fn delete_pages(input: &str, output: &str, pages_spec: &str) -> Result<u32> {
    let mut doc = load(input)?;
    let total = doc.get_pages().len() as u32;
    let nums = util::parse_page_set(pages_spec, total)?;
    if nums.len() as u32 >= total {
        bail!("no se pueden eliminar todas las páginas del PDF");
    }
    doc.delete_pages(&nums);
    doc.renumber_objects();
    save_to(&mut doc, output)?;
    Ok(total - nums.len() as u32)
}

pub fn reorder_pages(input: &str, output: &str, order_spec: &str) -> Result<u32> {
    let mut doc = load(input)?;
    let pages: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    let total = pages.len() as u32;
    let order = util::parse_order(order_spec, total)?;

    let unique: std::collections::BTreeSet<u32> = order.iter().copied().collect();
    if unique.len() != order.len() {
        bail!("el nuevo orden no puede repetir páginas");
    }

    // old page id at position i -> id of the page that must occupy position i
    let mut map: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
    for (i, old_id) in pages.iter().enumerate() {
        map.insert(*old_id, pages[order[i] as usize - 1]);
    }

    let mut updates: Vec<(ObjectId, Vec<Object>)> = Vec::new();
    for (id, obj) in doc.objects.iter() {
        if let Object::Dictionary(dict) = obj {
            let is_pages = dict
                .get(b"Type")
                .ok()
                .and_then(|o| o.as_str().ok())
                .map(|t| t == b"Pages")
                .unwrap_or(false);
            if is_pages {
                if let Ok(Object::Array(kids)) = dict.get(b"Kids") {
                    let new_kids = kids
                        .iter()
                        .map(|k| match k {
                            Object::Reference(r) if map.contains_key(r) => {
                                Object::Reference(map[r])
                            }
                            other => other.clone(),
                        })
                        .collect();
                    updates.push((*id, new_kids));
                }
            }
        }
    }
    for (id, kids) in updates {
        doc.get_dictionary_mut(id)?.set("Kids", Object::Array(kids));
    }

    save_to(&mut doc, output)?;
    Ok(total)
}

pub fn rotate_pages(input: &str, output: &str, pages_spec: &str, angle: i64) -> Result<u32> {
    let mut doc = load(input)?;
    let total = doc.get_pages().len() as u32;
    let nums: Vec<u32> = if pages_spec.eq_ignore_ascii_case("all") || pages_spec.is_empty() {
        (1..=total).collect()
    } else {
        util::parse_page_set(pages_spec, total)?
    };
    if angle % 90 != 0 {
        bail!("el ángulo debe ser múltiplo de 90 (90, 180, 270)");
    }
    let angle = ((angle % 360) + 360) % 360;

    let ids: Vec<ObjectId> = doc
        .get_pages()
        .iter()
        .filter(|(n, _)| nums.contains(n))
        .map(|(_, id)| *id)
        .collect();
    for id in ids {
        let dict = doc.get_dictionary_mut(id)?;
        let current = dict
            .get(b"Rotate")
            .ok()
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0);
        let new = ((current + angle) % 360 + 360) % 360;
        if new == 0 {
            dict.remove(b"Rotate");
        } else {
            dict.set("Rotate", new);
        }
    }
    save_to(&mut doc, output)?;
    Ok(nums.len() as u32)
}

pub fn merge(inputs: &[String], output: &str) -> Result<u32> {
    if inputs.is_empty() {
        bail!("no hay PDFs de entrada");
    }
    let mut dest = load(&inputs[0])?;
    let mut total = dest.get_pages().len() as u32;
    for extra in &inputs[1..] {
        let src = load(extra)?;
        let added = import_pages(&mut dest, &src)?;
        total += added as u32;
    }
    dest.prune_objects();
    dest.renumber_objects();
    save_to(&mut dest, output)?;
    Ok(total)
}

pub(crate) fn materialize_inherited(doc: &mut Document, pid: ObjectId) -> Result<()> {
    let mut inherited: Vec<(Vec<u8>, Object)> = Vec::new();
    let mut current = doc
        .get_dictionary(pid)?
        .get(b"Parent")
        .and_then(Object::as_reference)
        .ok();
    let mut guard = 0;
    while let Some(parent_id) = current {
        guard += 1;
        if guard > 64 {
            break;
        }
        let parent = doc.get_dictionary(parent_id)?;
        for key in [
            b"MediaBox".as_slice(),
            b"CropBox".as_slice(),
            b"Resources".as_slice(),
            b"Rotate".as_slice(),
        ] {
            if doc.get_dictionary(pid)?.get(key).is_err() && parent.get(key).is_ok() {
                if !inherited.iter().any(|(k, _)| k == key) {
                    inherited.push((key.to_vec(), parent.get(key).unwrap().clone()));
                }
            }
        }
        current = parent.get(b"Parent").and_then(Object::as_reference).ok();
    }
    let page = doc.get_dictionary_mut(pid)?;
    for (key, value) in inherited {
        if page.get(&key).is_err() {
            page.set(key, value);
        }
    }
    Ok(())
}

pub(crate) fn page_tree_root(doc: &Document) -> Result<ObjectId> {
    let catalog_id = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .context("PDF sin catálogo")?;
    doc.get_dictionary(catalog_id)?
        .get(b"Pages")
        .and_then(Object::as_reference)
        .context("PDF sin árbol de páginas")
}

fn import_pages(dest: &mut Document, src: &Document) -> Result<usize> {
    let max_id = dest.objects.keys().map(|(n, _)| *n).max().unwrap_or(0);
    let mut map: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
    for id in src.objects.keys() {
        map.insert(*id, (id.0 + max_id, id.1));
    }

    let page_ids: Vec<ObjectId> = src.get_pages().values().map(|id| map[id]).collect();

    for (old_id, obj) in src.objects.iter() {
        let mut obj = obj.clone();
        remap_object(&mut obj, &map);
        dest.objects.insert(map[old_id], obj);
    }

    // Locate the destination page tree root.
    let root_id = {
        let catalog_id = dest
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
            .context("PDF sin catálogo")?;
        dest.get_dictionary(catalog_id)?
            .get(b"Pages")
            .and_then(Object::as_reference)
            .context("PDF sin árbol de páginas")?
    };

    for pid in &page_ids {
        materialize_inherited(dest, *pid)?;
        dest.get_dictionary_mut(*pid)?
            .set("Parent", Object::Reference(root_id));
    }

    let root = dest.get_dictionary_mut(root_id)?;
    let count = root
        .get(b"Count")
        .ok()
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0);
    match root.get_mut(b"Kids") {
        Ok(Object::Array(kids)) => {
            kids.extend(page_ids.iter().map(|id| Object::Reference(*id)));
        }
        _ => bail!("el árbol de páginas del PDF de destino es inválido"),
    }
    root.set("Count", count + page_ids.len() as i64);
    Ok(page_ids.len())
}

/// Apply an explicit page layout: "srcPage:rotationDelta,..." in final order.
/// Pages not listed are removed.
pub fn arrange(input: &str, output: &str, spec: &str) -> Result<u32> {
    let mut doc = load(input)?;
    let pages = doc.get_pages();
    let total = pages.len() as u32;

    let mut entries: Vec<(u32, i64)> = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (p, r) = part.split_once(':').unwrap_or((part, "0"));
        let p: u32 = p.trim().parse()?;
        let r: i64 = r.trim().parse()?;
        if p == 0 || p > total {
            bail!("la página {p} no existe (el PDF tiene {total})");
        }
        entries.push((p, r));
    }
    if entries.is_empty() {
        bail!("no se indicó ninguna página");
    }
    let mut seen = std::collections::BTreeSet::new();
    for (p, _) in &entries {
        if !seen.insert(*p) {
            bail!("la página {p} aparece repetida");
        }
    }

    let ids: Vec<ObjectId> = entries
        .iter()
        .map(|(p, _)| pages.get(p).copied().context("página inexistente"))
        .collect::<Result<_>>()?;
    let root_id = page_tree_root(&doc)?;

    for pid in &ids {
        materialize_inherited(&mut doc, *pid)?;
        doc.get_dictionary_mut(*pid)?
            .set("Parent", Object::Reference(root_id));
    }
    let root = doc.get_dictionary_mut(root_id)?;
    root.set(
        "Kids",
        Object::Array(ids.iter().map(|id| Object::Reference(*id)).collect()),
    );
    root.set("Count", ids.len() as i64);

    for ((_, delta), id) in entries.iter().zip(ids.iter()) {
        if *delta == 0 {
            continue;
        }
        let dict = doc.get_dictionary_mut(*id)?;
        let current = dict
            .get(b"Rotate")
            .ok()
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0);
        let new = ((current + delta) % 360 + 360) % 360;
        if new == 0 {
            dict.remove(b"Rotate");
        } else {
            dict.set("Rotate", new);
        }
    }

    doc.prune_objects();
    doc.renumber_objects();
    save_to(&mut doc, output)?;
    Ok(ids.len() as u32)
}

fn remap_object(obj: &mut Object, map: &BTreeMap<ObjectId, ObjectId>) {
    match obj {
        Object::Reference(id) => {
            if let Some(new_id) = map.get(id) {
                *id = *new_id;
            }
        }
        Object::Array(items) => {
            for item in items {
                remap_object(item, map);
            }
        }
        Object::Dictionary(dict) => {
            for (_, value) in dict.iter_mut() {
                remap_object(value, map);
            }
        }
        Object::Stream(stream) => {
            for (_, value) in stream.dict.iter_mut() {
                remap_object(value, map);
            }
        }
        _ => {}
    }
}

pub fn split(input: &str, output_dir: &str, ranges: &str) -> Result<Vec<String>> {
    let doc = load(input)?;
    let total = doc.get_pages().len() as u32;
    let stem = Path::new(input)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("documento")
        .to_string();

    let parts: Vec<String> = if ranges.eq_ignore_ascii_case("each") || ranges.trim().is_empty() {
        (1..=total).map(|p| p.to_string()).collect()
    } else {
        ranges.split(';').map(|s| s.trim().to_string()).collect()
    };

    std::fs::create_dir_all(output_dir).ok();
    let mut outputs = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        let keep = util::parse_page_set(part, total)?;
        let mut d = doc.clone();
        let to_delete: Vec<u32> = (1..=total).filter(|p| !keep.contains(p)).collect();
        if !to_delete.is_empty() {
            d.delete_pages(&to_delete);
        }
        d.renumber_objects();
        let name = if parts.len() == 1 {
            format!("{stem}_recortado.pdf")
        } else {
            format!("{stem}_parte{}.pdf", i + 1)
        };
        let out = Path::new(output_dir).join(name);
        let out_str = out.to_string_lossy().to_string();
        save_to(&mut d, &out_str)?;
        outputs.push(out_str);
    }
    Ok(outputs)
}

pub fn extract_text(input: &str, output: &str) -> Result<usize> {
    let doc = load(input)?;
    let total = doc.get_pages().len() as u32;
    let pages: Vec<u32> = (1..=total).collect();
    let text = doc.extract_text(&pages)?;
    if let Some(dir) = Path::new(output).parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).ok();
        }
    }
    std::fs::write(output, &text)?;
    Ok(text.chars().count())
}

thread_local! {
    static PDFIUM: std::cell::OnceCell<Pdfium> = const { std::cell::OnceCell::new() };
}

/// Runs `f` with a process-wide Pdfium instance, binding the library only once.
/// pdfium-render keeps global bindings, so a second `bind_to_library` call fails
/// with `PdfiumLibraryBindingsAlreadyInitialized`; reusing one instance avoids it.
pub(crate) fn with_pdfium<T>(f: impl FnOnce(&Pdfium) -> Result<T>) -> Result<T> {
    PDFIUM.with(|cell| {
        if cell.get().is_none() {
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_default();
            let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&exe_dir))
                .or_else(|_| Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./")))
                .map_err(|e| anyhow!("no se pudo cargar pdfium.dll junto al ejecutable: {e}"))?;
            let _ = cell.set(Pdfium::new(bindings));
        }
        f(cell.get().expect("pdfium inicializado"))
    })
}

/// Render PDF pages to PNG/JPEG files. Returns the written files.
pub fn render_pages(
    input: &str,
    outdir: &str,
    pages_spec: &str,
    format: &str,
    width: Option<u32>,
) -> Result<Vec<String>> {
    with_pdfium(|pdfium| render_pages_with(pdfium, input, outdir, pages_spec, format, width))
}

fn render_pages_with(
    pdfium: &Pdfium,
    input: &str,
    outdir: &str,
    pages_spec: &str,
    format: &str,
    width: Option<u32>,
) -> Result<Vec<String>> {
    let doc = pdfium
        .load_pdf_from_file(input, None)
        .map_err(|e| anyhow!("no se pudo abrir {input} con pdfium: {e}"))?;
    let total = doc.pages().len() as u32;
    let nums: Vec<u32> = if pages_spec.eq_ignore_ascii_case("all") || pages_spec.is_empty() {
        (1..=total).collect()
    } else {
        util::parse_page_set(pages_spec, total)?
    };

    let config = PdfRenderConfig::new().set_target_width(width.unwrap_or(1600) as i32);
    let stem = Path::new(input)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("documento")
        .to_string();
    std::fs::create_dir_all(outdir).ok();

    let jpeg = format.eq_ignore_ascii_case("jpg") || format.eq_ignore_ascii_case("jpeg");
    let fmt = if jpeg {
        image::ImageFormat::Jpeg
    } else {
        image::ImageFormat::Png
    };
    let ext = if jpeg { "jpg" } else { "png" };

    let mut outputs = Vec::new();
    for n in nums {
        let page = doc
            .pages()
            .get(n as i32 - 1)
            .map_err(|e| anyhow!("página {n}: {e}"))?;
        let img = page
            .render_with_config(&config)
            .map_err(|e| anyhow!("página {n}: {e}"))?
            .as_image()
            .map_err(|e| anyhow!("página {n}: {e}"))?;
        let out = Path::new(outdir).join(format!("{stem}_pagina{n}.{ext}"));
        if jpeg {
            img.into_rgb8().save_with_format(&out, fmt)?;
        } else {
            img.save_with_format(&out, fmt)?;
        }
        outputs.push(out.to_string_lossy().to_string());
    }
    Ok(outputs)
}

/* ---------- helpers compartidos por OCR, marcas de agua, firma y cifrado ---------- */

/// Resolve a direct or indirect object without cloning it.
pub(crate) fn resolve<'a>(doc: &'a Document, obj: &'a Object) -> &'a Object {
    match obj {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(obj),
        other => other,
    }
}

fn number(obj: &Object) -> Option<f32> {
    match obj {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(r) => Some(*r as f32),
        _ => None,
    }
}

/// Page box (CropBox or MediaBox) as (left, bottom, right, top) in points.
pub(crate) fn page_box(doc: &mut Document, pid: ObjectId) -> Result<(f32, f32, f32, f32)> {
    materialize_inherited(doc, pid)?;
    let page = doc.get_dictionary(pid)?;
    for key in [b"CropBox".as_slice(), b"MediaBox".as_slice()] {
        if let Ok(obj) = page.get(key) {
            if let Object::Array(arr) = resolve(doc, obj) {
                if arr.len() == 4 {
                    if let (Some(a), Some(b), Some(c), Some(d)) = (
                        number(&arr[0]),
                        number(&arr[1]),
                        number(&arr[2]),
                        number(&arr[3]),
                    ) {
                        if c > a && d > b {
                            return Ok((a, b, c, d));
                        }
                    }
                }
            }
        }
    }
    Ok((0.0, 0.0, 595.0, 842.0))
}

/// Normalized page rotation (0, 90, 180 or 270).
pub(crate) fn page_rotation(doc: &mut Document, pid: ObjectId) -> Result<i64> {
    materialize_inherited(doc, pid)?;
    let page = doc.get_dictionary(pid)?;
    let rot = page
        .get(b"Rotate")
        .ok()
        .and_then(|o| resolve(doc, o).as_i64().ok())
        .unwrap_or(0);
    Ok(((rot % 360) + 360) % 360)
}

/// Make sure `<page>/Resources/<category>/<name>` exists, creating the
/// intermediate dictionaries (as indirect objects) when needed.
pub(crate) fn ensure_resource(
    doc: &mut Document,
    pid: ObjectId,
    category: &[u8],
    name: &[u8],
    value: Object,
) -> Result<()> {
    materialize_inherited(doc, pid)?;

    let resources_id = match doc.get_dictionary(pid)?.get(b"Resources").ok().cloned() {
        Some(Object::Reference(id)) => id,
        Some(Object::Dictionary(dict)) => {
            let id = doc.add_object(Object::Dictionary(dict));
            doc.get_dictionary_mut(pid)?.set("Resources", Object::Reference(id));
            id
        }
        _ => {
            let id = doc.add_object(Object::Dictionary(lopdf::Dictionary::new()));
            doc.get_dictionary_mut(pid)?.set("Resources", Object::Reference(id));
            id
        }
    };

    let category_id = match doc.get_dictionary(resources_id)?.get(category).ok().cloned() {
        Some(Object::Reference(id)) => id,
        Some(Object::Dictionary(dict)) => {
            let id = doc.add_object(Object::Dictionary(dict));
            doc.get_dictionary_mut(resources_id)?
                .set(category.to_vec(), Object::Reference(id));
            id
        }
        _ => {
            let id = doc.add_object(Object::Dictionary(lopdf::Dictionary::new()));
            doc.get_dictionary_mut(resources_id)?
                .set(category.to_vec(), Object::Reference(id));
            id
        }
    };

    doc.get_dictionary_mut(category_id)?
        .set(name.to_vec(), value);
    Ok(())
}

/// Append an extra content stream to a page (keeping the existing contents).
pub(crate) fn append_content(doc: &mut Document, pid: ObjectId, stream_id: ObjectId) -> Result<()> {
    let page = doc.get_dictionary_mut(pid)?;
    match page.get(b"Contents").ok().cloned() {
        Some(Object::Reference(id)) => {
            page.set(
                "Contents",
                Object::Array(vec![Object::Reference(id), Object::Reference(stream_id)]),
            );
        }
        Some(Object::Array(mut items)) => {
            items.push(Object::Reference(stream_id));
            page.set("Contents", Object::Array(items));
        }
        _ => page.set("Contents", Object::Reference(stream_id)),
    }
    Ok(())
}

pub(crate) fn add_helvetica(doc: &mut Document) -> ObjectId {
    let mut font = lopdf::Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    font.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
    doc.add_object(Object::Dictionary(font))
}

/// Encode text for a PDF literal string using WinAnsi-ish bytes and escaping.
pub(crate) fn encode_pdf_string(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for ch in text.chars() {
        let code: u8 = match ch {
            '\u{2018}' | '\u{2019}' => 0x92,
            '\u{201C}' | '\u{201D}' => 0x93,
            '\u{2013}' => 0x96,
            '\u{2014}' => 0x97,
            '\u{2022}' => 0x95,
            '\u{20AC}' => 0x80,
            c if (c as u32) <= 0xFF => c as u32 as u8,
            _ => b'?',
        };
        match code {
            b'(' | b')' | b'\\' => {
                out.push(b'\\');
                out.push(code);
            }
            _ => out.push(code),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_test_pdf(path: &str, pages: u32, title: Option<&str>) {
        let mut doc = Document::new();

        // Create Pages node first so pages can reference it as Parent
        let mut pages_dict = lopdf::Dictionary::new();
        pages_dict.set("Type", Object::Name(b"Pages".to_vec()));
        pages_dict.set("Count", Object::Integer(0));
        pages_dict.set("Kids", Object::Array(Vec::new()));
        let pages_id = doc.add_object(Object::Dictionary(pages_dict));

        let mut page_ids = Vec::new();
        for _ in 0..pages {
            let page_id = doc.new_object_id();
            let font_id = doc.new_object_id();
            let mut font_dict = lopdf::Dictionary::new();
            font_dict.set("Type", Object::Name(b"Font".to_vec()));
            font_dict.set("Subtype", Object::Name(b"Type1".to_vec()));
            font_dict.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
            doc.objects.insert(font_id, Object::Dictionary(font_dict));

            let mut resources = lopdf::Dictionary::new();
            resources.set("Font", Object::Dictionary(lopdf::Dictionary::from_iter([
                ("F1".to_string(), Object::Reference(font_id)),
            ])));
            let resources_id = doc.add_object(Object::Dictionary(resources));

            let contents_id = doc.new_object_id();
            doc.objects.insert(
                contents_id,
                Object::Stream(lopdf::Stream::new(
                    lopdf::Dictionary::new(),
                    b"BT /F1 12 Tf 100 700 Td (Hello) Tj ET".to_vec(),
                )),
            );

            let mut page_dict = lopdf::Dictionary::new();
            page_dict.set("Type", Object::Name(b"Page".to_vec()));
            page_dict.set("Parent", Object::Reference(pages_id));
            page_dict.set("Resources", Object::Reference(resources_id));
            page_dict.set("MediaBox", Object::Array(vec![
                Object::Integer(0), Object::Integer(0),
                Object::Integer(595), Object::Integer(842),
            ]));
            page_dict.set("Contents", Object::Reference(contents_id));
            doc.objects.insert(page_id, Object::Dictionary(page_dict));
            page_ids.push(page_id);
        }

        // Update Pages with actual Kids and Count
        let kids: Vec<Object> = page_ids.into_iter().map(Object::Reference).collect();
        let count = kids.len() as i64;
        doc.get_dictionary_mut(pages_id).unwrap().set("Kids", Object::Array(kids));
        doc.get_dictionary_mut(pages_id).unwrap().set("Count", Object::Integer(count));

        let mut catalog = lopdf::Dictionary::new();
        catalog.set("Type", Object::Name(b"Catalog".to_vec()));
        catalog.set("Pages", Object::Reference(pages_id));
        let catalog_id = doc.add_object(Object::Dictionary(catalog));
        doc.trailer.set("Root", Object::Reference(catalog_id));
        doc.trailer.set("Size", Object::Integer(
            doc.objects.keys().map(|id| id.0).max().unwrap_or(0) as i64 + 1
        ));

        let id_bytes = b"ff-test-pdf-id-1234567890";
        doc.trailer.set(
            "ID",
            Object::Array(vec![
                Object::string_literal(id_bytes.to_vec()),
                Object::string_literal(id_bytes.to_vec()),
            ]),
        );

        if let Some(t) = title {
            let mut info = lopdf::Dictionary::new();
            info.set("Title", Object::string_literal(t.as_bytes().to_vec()));
            let info_id = doc.add_object(Object::Dictionary(info));
            doc.trailer.set("Info", Object::Reference(info_id));
        }

        doc.save(path).unwrap();
    }

    fn test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("ff-test-{:?}-{}", std::thread::current().id(), name));
        std::fs::create_dir_all(&dir).ok();
        dir
    }

    #[test]
    fn info_returns_pages_and_metadata() {
        let dir = test_dir("info");
        let pdf = dir.join("test.pdf").to_string_lossy().to_string();
        make_test_pdf(&pdf, 3, Some("Test Doc"));

        let info = info(&pdf).unwrap();
        assert_eq!(info.pages, 3);
        assert_eq!(info.title.as_deref(), Some("Test Doc"));
        assert_eq!(info.author, None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_pages_reduces_count() {
        let dir = test_dir("delete");
        let pdf = dir.join("test.pdf").to_string_lossy().to_string();
        let out = dir.join("out.pdf").to_string_lossy().to_string();
        make_test_pdf(&pdf, 3, None);

        let _ = delete_pages(&pdf, &out, "2").unwrap();

        let info_out = info(&out).unwrap();
        assert_eq!(info_out.pages, 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_all_pages_fails() {
        let dir = test_dir("delete_all");
        let pdf = dir.join("test.pdf").to_string_lossy().to_string();
        let out = dir.join("out.pdf").to_string_lossy().to_string();
        make_test_pdf(&pdf, 1, None);

        let result = delete_pages(&pdf, &out, "1");
        assert!(result.is_err(), "deleting all pages should fail");

        let _ = fs::remove_dir_all(&dir);
    }
}

