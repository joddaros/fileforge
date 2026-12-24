use anyhow::{bail, Result};
use std::collections::BTreeSet;

/// Parse a page selection like "1,3-5,8" into sorted, unique 1-based page numbers.
pub fn parse_page_set(spec: &str, total: u32) -> Result<Vec<u32>> {
    let mut set = BTreeSet::new();
    for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some((a, b)) = part.split_once('-') {
            let a: u32 = a.trim().parse()?;
            let b: u32 = b.trim().parse()?;
            if a == 0 || b == 0 || a > b {
                bail!("rango de páginas inválido: {part}");
            }
            for p in a..=b {
                if p > total {
                    bail!("la página {p} no existe (el PDF tiene {total})");
                }
                set.insert(p);
            }
        } else {
            let p: u32 = part.parse()?;
            if p == 0 || p > total {
                bail!("la página {p} no existe (el PDF tiene {total})");
            }
            set.insert(p);
        }
    }
    if set.is_empty() {
        bail!("no se indicó ninguna página");
    }
    Ok(set.into_iter().collect())
}

/// Parse a page order like "3,1,2,5-8". Duplicates are kept, and any page that
/// is missing from the spec is appended at the end in its original order.
pub fn parse_order(spec: &str, total: u32) -> Result<Vec<u32>> {
    let mut out = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some((a, b)) = part.split_once('-') {
            let a: u32 = a.trim().parse()?;
            let b: u32 = b.trim().parse()?;
            if a == 0 || b == 0 || a > b {
                bail!("rango de páginas inválido: {part}");
            }
            for p in a..=b {
                if p > total {
                    bail!("la página {p} no existe (el PDF tiene {total})");
                }
                out.push(p);
            }
        } else {
            let p: u32 = part.parse()?;
            if p == 0 || p > total {
                bail!("la página {p} no existe (el PDF tiene {total})");
            }
            out.push(p);
        }
    }
    let seen: BTreeSet<u32> = out.iter().copied().collect();
    for p in 1..=total {
        if !seen.contains(&p) {
            out.push(p);
        }
    }
    if out.is_empty() {
        bail!("no se indicó ningún orden de páginas");
    }
    Ok(out)
}

pub fn ext_lower(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "ico", "bmp", "gif", "tif", "tiff", "webp", "tga", "dds", "qoi",
];

pub const OFFICE_EXTS: &[&str] = &[
    "doc", "docx", "rtf", "odt", "xls", "xlsx", "csv", "ods", "ppt", "pptx", "odp",
];

pub fn is_image(path: &str) -> bool {
    IMAGE_EXTS.contains(&ext_lower(path).as_str())
}

pub fn is_office(path: &str) -> bool {
    OFFICE_EXTS.contains(&ext_lower(path).as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_page_set_simple() {
        let pages = parse_page_set("1,3-5", 10).unwrap();
        assert_eq!(pages, vec![1, 3, 4, 5]);
    }

    #[test]
    fn parse_page_set_all() {
        let pages = parse_page_set("1-3", 3).unwrap();
        assert_eq!(pages, vec![1, 2, 3]);
    }

    #[test]
    fn parse_page_set_duplicates_merged() {
        let pages = parse_page_set("1,1,2", 5).unwrap();
        assert_eq!(pages, vec![1, 2]);
    }

    #[test]
    fn parse_page_set_page_zero_fails() {
        assert!(parse_page_set("0", 5).is_err());
    }

    #[test]
    fn parse_page_set_out_of_range_fails() {
        assert!(parse_page_set("6", 5).is_err());
    }

    #[test]
    fn parse_page_set_empty_fails() {
        assert!(parse_page_set("", 5).is_err());
    }

    #[test]
    fn parse_page_set_invalid_range_fails() {
        assert!(parse_page_set("5-3", 10).is_err());
    }

    #[test]
    fn parse_order_keeps_duplicates_and_appends_missing() {
        let order = parse_order("3,1,2", 5).unwrap();
        assert_eq!(order, vec![3, 1, 2, 4, 5]);
    }

    #[test]
    fn parse_order_range() {
        let order = parse_order("1-3", 5).unwrap();
        assert_eq!(order, vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn parse_order_all_specified() {
        let order = parse_order("3,1,2,4,5", 5).unwrap();
        assert_eq!(order, vec![3, 1, 2, 4, 5]);
    }
}
