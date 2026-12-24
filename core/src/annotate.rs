use crate::pdf;
use crate::util;
use anyhow::{Result, bail};
use lopdf::{Dictionary, Object, Stream};
use std::path::Path;

fn color_rgb(hex: &str) -> (f32, f32, f32) {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        }
    }
    (0.4, 0.4, 0.4)
}

fn page_numbers(doc: &lopdf::Document, spec: &str) -> Result<Vec<u32>> {
    let total = doc.get_pages().len() as u32;
    if spec.eq_ignore_ascii_case("all") || spec.trim().is_empty() {
        Ok((1..=total).collect())
    } else {
        util::parse_page_set(spec, total)
    }
}

fn opacity_state(doc: &mut lopdf::Document, opacity: f32) -> lopdf::ObjectId {
    let o = opacity.clamp(0.0, 1.0) as f64;
    let mut gs = Dictionary::new();
    gs.set("Type", Object::Name(b"ExtGState".to_vec()));
    gs.set("ca", Object::Real(o));
    gs.set("CA", Object::Real(o));
    doc.add_object(Object::Dictionary(gs))
}

/// Draw diagonal text over the selected pages.
pub fn watermark(
    input: &str,
    output: &str,
    text: &str,
    opacity: f32,
    angle: f32,
    size: f32,
    color: &str,
    pages_spec: &str,
) -> Result<u32> {
    if text.trim().is_empty() {
        bail!("el texto de la marca de agua está vacío");
    }
    let mut doc = pdf::load(input)?;
    let nums = page_numbers(&doc, pages_spec)?;
    let page_ids: Vec<lopdf::ObjectId> = doc
        .get_pages()
        .iter()
        .filter(|(n, _)| nums.contains(n))
        .map(|(_, id)| *id)
        .collect();

    let font_id = pdf::add_helvetica(&mut doc);
    let gs_id = opacity_state(&mut doc, opacity);
    let (r, g, b) = color_rgb(color);
    let text_bytes = pdf::encode_pdf_string(text);

    for pid in &page_ids {
        let (llx, lly, urx, ury) = pdf::page_box(&mut doc, *pid)?;
        let rot = pdf::page_rotation(&mut doc, *pid)?;
        let pw = urx - llx;
        let ph = ury - lly;

        // Angle in page space so it looks like `angle` on screen after /Rotate.
        let theta = (angle as f64 + rot as f64).to_radians();
        let (cos, sin) = (theta.cos() as f32, theta.sin() as f32);
        let nsin = -sin;

        // Rough text width for Helvetica (0.52 em average).
        let width = size * 0.52 * text.chars().count() as f32;
        let cx = llx + pw / 2.0;
        let cy = lly + ph / 2.0;
        let tx = cx - (width / 2.0) * cos + (size * 0.35) * sin;
        let ty = cy - (width / 2.0) * sin - (size * 0.35) * cos;

        let mut content: Vec<u8> = Vec::new();
        content.extend_from_slice(
            format!(
                "q\n/GS1 gs\nBT\n/F1 {size:.2} Tf\n{r:.4} {g:.4} {b:.4} rg\n{cos:.6} {sin:.6} {nsin:.6} {cos:.6} {tx:.2} {ty:.2} Tm\n("
            )
            .as_bytes(),
        );
        content.extend_from_slice(&text_bytes);
        content.extend_from_slice(b") Tj\nET\nQ\n");

        pdf::ensure_resource(&mut doc, *pid, b"Font", b"F1", Object::Reference(font_id))?;
        pdf::ensure_resource(
            &mut doc,
            *pid,
            b"ExtGState",
            b"GS1",
            Object::Reference(gs_id),
        )?;
        let stream_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content)));
        pdf::append_content(&mut doc, *pid, stream_id)?;
    }

    pdf::save_to(&mut doc, output)?;
    Ok(page_ids.len() as u32)
}

/// Place an image (a scanned signature, a logo…) on the selected pages.
#[allow(clippy::too_many_arguments)]
pub fn stamp_image(
    input: &str,
    output: &str,
    image_path: &str,
    pages_spec: &str,
    x_frac: f32,
    y_frac: f32,
    width_frac: f32,
    opacity: f32,
) -> Result<u32> {
    if !Path::new(image_path).exists() {
        bail!("no existe la imagen {image_path}");
    }
    let img = image::open(image_path)?;
    let (img_w, img_h) = (img.width().max(1), img.height().max(1));

    let mut doc = pdf::load(input)?;
    let nums = page_numbers(&doc, pages_spec)?;
    let page_ids: Vec<lopdf::ObjectId> = doc
        .get_pages()
        .iter()
        .filter(|(n, _)| nums.contains(n))
        .map(|(_, id)| *id)
        .collect();

    let is_jpeg = matches!(util::ext_lower(image_path).as_str(), "jpg" | "jpeg");
    let image_id = if is_jpeg {
        let mut dict = Dictionary::new();
        dict.set("Type", Object::Name(b"XObject".to_vec()));
        dict.set("Subtype", Object::Name(b"Image".to_vec()));
        dict.set("Width", img_w as i64);
        dict.set("Height", img_h as i64);
        dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
        dict.set("BitsPerComponent", 8i64);
        dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
        let bytes = std::fs::read(image_path)?;
        doc.add_object(Object::Stream(Stream::new(dict, bytes)))
    } else {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        let mut alpha = Vec::with_capacity((w * h) as usize);
        let mut has_alpha = false;
        for pixel in rgba.pixels() {
            rgb.extend_from_slice(&pixel.0[..3]);
            alpha.push(pixel.0[3]);
            if pixel.0[3] != 255 {
                has_alpha = true;
            }
        }

        let mut smask_id = None;
        if has_alpha {
            let mut mask_dict = Dictionary::new();
            mask_dict.set("Type", Object::Name(b"XObject".to_vec()));
            mask_dict.set("Subtype", Object::Name(b"Image".to_vec()));
            mask_dict.set("Width", w as i64);
            mask_dict.set("Height", h as i64);
            mask_dict.set("ColorSpace", Object::Name(b"DeviceGray".to_vec()));
            mask_dict.set("BitsPerComponent", 8i64);
            let mut mask = Stream::new(mask_dict, alpha);
            mask.compress().ok();
            smask_id = Some(doc.add_object(Object::Stream(mask)));
        }

        let mut dict = Dictionary::new();
        dict.set("Type", Object::Name(b"XObject".to_vec()));
        dict.set("Subtype", Object::Name(b"Image".to_vec()));
        dict.set("Width", w as i64);
        dict.set("Height", h as i64);
        dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
        dict.set("BitsPerComponent", 8i64);
        if let Some(mask_id) = smask_id {
            dict.set("SMask", Object::Reference(mask_id));
        }
        let mut stream = Stream::new(dict, rgb);
        stream.compress().ok();
        doc.add_object(Object::Stream(stream))
    };

    let gs_id = opacity_state(&mut doc, opacity);

    for pid in &page_ids {
        let (llx, lly, urx, ury) = pdf::page_box(&mut doc, *pid)?;
        let pw = urx - llx;
        let ph = ury - lly;
        let w_pt = (width_frac.clamp(0.01, 1.0)) * pw;
        let h_pt = w_pt * (img_h as f32 / img_w as f32);
        let x_pt = llx + x_frac.clamp(0.0, 1.0) * pw;
        let y_pt = lly + y_frac.clamp(0.0, 1.0) * ph;

        let content = format!("q\n/GS1 gs\n{w_pt:.2} 0 0 {h_pt:.2} {x_pt:.2} {y_pt:.2} cm\n/Im1 Do\nQ\n");
        pdf::ensure_resource(
            &mut doc,
            *pid,
            b"XObject",
            b"Im1",
            Object::Reference(image_id),
        )?;
        pdf::ensure_resource(
            &mut doc,
            *pid,
            b"ExtGState",
            b"GS1",
            Object::Reference(gs_id),
        )?;
        let stream_id =
            doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content.into_bytes())));
        pdf::append_content(&mut doc, *pid, stream_id)?;
    }

    pdf::save_to(&mut doc, output)?;
    Ok(page_ids.len() as u32)
}
