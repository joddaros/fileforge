use anyhow::{Context, Result, anyhow, bail};
use image::{DynamicImage, GenericImageView, ImageFormat};
use printpdf::{Mm, Op, PdfDocument, PdfPage, PdfSaveOptions, Pt, RawImage, XObjectTransform};
use std::io::Cursor;
use std::path::Path;

/// Convert an image to another image format.
pub fn convert(input: &str, output: &str, format: Option<&str>) -> Result<String> {
    let img = image::open(input)
        .with_context(|| format!("no se pudo abrir la imagen {input}"))?;
    let fmt = match format {
        Some(f) => ImageFormat::from_extension(f.to_ascii_lowercase())
            .ok_or_else(|| anyhow!("formato de imagen no soportado: {f}"))?,
        None => ImageFormat::from_path(output)
            .map_err(|_| anyhow!("no se reconoce el formato de salida: {output}"))?,
    };
    save_image(img, output, fmt)?;
    Ok(output.to_string())
}

fn save_image(img: DynamicImage, output: &str, fmt: ImageFormat) -> Result<()> {
    if let Some(dir) = Path::new(output).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    match fmt {
        ImageFormat::Jpeg => {
            flatten_on_white(img).save_with_format(output, fmt)?;
        }
        ImageFormat::Ico => {
            let mut rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let max = 256u32;
            if w > max || h > max {
                let scale = max as f32 / w.max(h) as f32;
                let nw = ((w as f32) * scale).round().max(1.0) as u32;
                let nh = ((h as f32) * scale).round().max(1.0) as u32;
                rgba = image::imageops::resize(&rgba, nw, nh, image::imageops::FilterType::Lanczos3);
            }
            DynamicImage::ImageRgba8(rgba).save_with_format(output, fmt)?;
        }
        _ => img.save_with_format(output, fmt)?,
    }
    Ok(())
}

fn flatten_on_white(img: DynamicImage) -> DynamicImage {
    let rgba = img.to_rgba8();
    let rgb = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y);
        let a = p[3] as u32;
        let blend = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
        image::Rgb([blend(p[0]), blend(p[1]), blend(p[2])])
    });
    DynamicImage::ImageRgb8(rgb)
}

/// Put every image on its own A4 page of a new PDF.
pub fn images_to_pdf(inputs: &[String], output: &str) -> Result<usize> {
    if inputs.is_empty() {
        bail!("no hay imágenes de entrada");
    }
    let mut doc = PdfDocument::new("FileForge");
    let mut pages = Vec::new();

    for input in inputs {
        let img = image::open(input)
            .with_context(|| format!("no se pudo abrir la imagen {input}"))?;
        let (w_px, h_px) = img.dimensions();
        if w_px == 0 || h_px == 0 {
            bail!("la imagen {input} está vacía");
        }

        let mut png = Vec::new();
        img.to_rgba8()
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)?;
        let raw = RawImage::decode_from_bytes(&png, &mut Vec::new())
            .map_err(|e| anyhow!("no se pudo procesar {input}: {e}"))?;
        let id = doc.add_image(&raw);

        // A4 page, 10 mm margins, image centered and scaled to fit.
        let page_w_mm = 210.0f32;
        let page_h_mm = 297.0f32;
        let page_w = page_w_mm * 72.0 / 25.4;
        let page_h = page_h_mm * 72.0 / 25.4;
        let margin = 10.0 * 72.0 / 25.4;
        let w_pt = w_px as f32 * 72.0 / 96.0;
        let h_pt = h_px as f32 * 72.0 / 96.0;
        let scale = ((page_w - 2.0 * margin) / w_pt).min((page_h - 2.0 * margin) / h_pt);
        let tx = (page_w - w_pt * scale) / 2.0;
        let ty = (page_h - h_pt * scale) / 2.0;

        let ops = vec![Op::UseXobject {
            id,
            transform: XObjectTransform {
                dpi: Some(96.0),
                scale_x: Some(scale),
                scale_y: Some(scale),
                translate_x: Some(Pt(tx)),
                translate_y: Some(Pt(ty)),
                ..Default::default()
            },
        }];
        pages.push(PdfPage::new(Mm(page_w_mm), Mm(page_h_mm), ops));
    }

    let count = pages.len();
    let bytes = doc
        .with_pages(pages)
        .save(&PdfSaveOptions::default(), &mut Vec::new());
    if let Some(dir) = Path::new(output).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    std::fs::write(output, bytes)?;
    Ok(count)
}
