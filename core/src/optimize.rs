use crate::pdf;
use anyhow::{Result, bail};
use image::codecs::jpeg::JpegEncoder;
use lopdf::{Dictionary, Document, Object, Stream};
use pdfium_render::prelude::{PdfRenderConfig, Pdfium};
use std::io::Cursor;

pub struct CompressStats {
    pub before: u64,
    pub after: u64,
}

pub fn compress(
    input: &str,
    output: &str,
    level: &str,
    dpi: u32,
    quality: u8,
) -> Result<CompressStats> {
    let before = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0);
    match level {
        "" | "light" => light(input, output)?,
        "medium" => raster(input, output, dpi.max(72), quality.clamp(30, 95))?,
        "strong" => raster(input, output, dpi.max(72), quality.clamp(30, 95))?,
        other => bail!("nivel desconocido: {other} (usa light, medium o strong)"),
    }
    let after = std::fs::metadata(output).map(|m| m.len()).unwrap_or(0);
    Ok(CompressStats { before, after })
}

/// Lossless-ish pass: drop unused objects and deflate every uncompressed stream.
fn light(input: &str, output: &str) -> Result<()> {
    let mut doc = pdf::load(input)?;
    doc.prune_objects();
    doc.renumber_objects();
    for object in doc.objects.values_mut() {
        if let Object::Stream(stream) = object {
            stream.compress().ok();
        }
    }
    pdf::save_to(&mut doc, output)
}

/// Rasterize every page to JPEG at the given DPI and rebuild the PDF.
/// Text stops being selectable, but the size drops a lot on scans.
fn raster(input: &str, output: &str, dpi: u32, quality: u8) -> Result<()> {
    pdf::with_pdfium(|pdfium| raster_with(pdfium, input, output, dpi, quality))
}

fn raster_with(pdfium: &Pdfium, input: &str, output: &str, dpi: u32, quality: u8) -> Result<()> {
    let src = pdfium
        .load_pdf_from_file(input, None)
        .map_err(|e| anyhow::anyhow!("no se pudo abrir {input}: {e}"))?;
    if src.pages().len() == 0 {
        bail!("el PDF no tiene páginas");
    }

    let mut doc = Document::with_version("1.6");
    let pages_id = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();

    for page in src.pages().iter() {
        let w_pt = page.width().value;
        let h_pt = page.height().value;
        let target_w = ((w_pt / 72.0) * dpi as f32).round().max(32.0) as i32;
        let config = PdfRenderConfig::new().set_target_width(target_w);
        let image = page
            .render_with_config(&config)
            .map_err(|e| anyhow::anyhow!("no se pudo renderizar una página: {e}"))?
            .as_image()
            .map_err(|e| anyhow::anyhow!("no se pudo leer la imagen de una página: {e}"))?;

        // pdfium may report the unrotated size; trust the rendered aspect.
        let (mut pw, mut ph) = (w_pt, h_pt);
        let landscape_page = pw > ph;
        let landscape_img = image.width() > image.height();
        if landscape_page != landscape_img {
            std::mem::swap(&mut pw, &mut ph);
        }

        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut Cursor::new(&mut jpeg), quality)
            .encode_image(&image)?;

        let mut image_dict = Dictionary::new();
        image_dict.set("Type", Object::Name(b"XObject".to_vec()));
        image_dict.set("Subtype", Object::Name(b"Image".to_vec()));
        image_dict.set("Width", image.width() as i64);
        image_dict.set("Height", image.height() as i64);
        image_dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
        image_dict.set("BitsPerComponent", 8i64);
        image_dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
        let image_id = doc.add_object(Object::Stream(Stream::new(image_dict, jpeg)));

        let content = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im0 Do Q");
        let content_id =
            doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content.into_bytes())));

        let mut resources = Dictionary::new();
        let mut xobjects = Dictionary::new();
        xobjects.set("Im0", Object::Reference(image_id));
        resources.set("XObject", Object::Dictionary(xobjects));

        let mut page_dict = Dictionary::new();
        page_dict.set("Type", Object::Name(b"Page".to_vec()));
        page_dict.set("Parent", Object::Reference(pages_id));
        page_dict.set(
            "MediaBox",
            Object::Array(vec![
                0i64.into(),
                0i64.into(),
                Object::Real(pw as f64),
                Object::Real(ph as f64),
            ]),
        );
        page_dict.set("Resources", Object::Dictionary(resources));
        page_dict.set("Contents", Object::Reference(content_id));
        let page_id = doc.add_object(Object::Dictionary(page_dict));
        kids.push(Object::Reference(page_id));
    }

    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Count", kids.len() as i64);
    pages.set("Kids", Object::Array(kids));
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    let catalog_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(catalog_id));

    pdf::save_to(&mut doc, output)
}
