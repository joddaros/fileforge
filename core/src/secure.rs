use crate::pdf;
use anyhow::{Context, Result, bail};
use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
use lopdf::{Document, Object};

/// Deterministic-enough random bytes without extra dependencies.
fn random_id() -> Vec<u8> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678);
    let mut state = nanos ^ ((std::process::id() as u64) << 32) ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = Vec::with_capacity(16);
    for _ in 0..16 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.push((state & 0xFF) as u8);
    }
    out
}

fn ensure_id(doc: &mut Document) {
    let ok = doc
        .trailer
        .get(b"ID")
        .ok()
        .and_then(|o| o.as_array().ok())
        .map(|a| a.len() >= 2)
        .unwrap_or(false);
    if !ok {
        let id = random_id();
        doc.trailer.set(
            "ID",
            Object::Array(vec![
                Object::string_literal(id.clone()),
                Object::string_literal(id),
            ]),
        );
    }
}

pub struct ProtectOptions {
    pub allow_print: bool,
    pub allow_copy: bool,
    pub allow_modify: bool,
}

/// Encrypt a PDF with user/owner passwords (RC4 128-bit, standard PDF handler).
/// ⚠️  AVISO DE SEGURIDAD: RC4 128-bit es el cifrado estándar de lopdf/PDF 1.7
/// y es compatible con lectores de PDF (Adobe, etc.), pero está criptológicamente
/// debilitado. No use esta protección para documentos altamente sensibles.
pub fn protect(
    input: &str,
    output: &str,
    user_password: &str,
    owner_password: &str,
    options: &ProtectOptions,
) -> Result<()> {
    if user_password.is_empty() && owner_password.is_empty() {
        bail!("indica al menos una contraseña");
    }
    let mut doc = pdf::load(input)?;
    if doc.is_encrypted() {
        bail!("el PDF ya está protegido; quítale la contraseña primero");
    }
    ensure_id(&mut doc);

    let owner = if owner_password.is_empty() {
        user_password
    } else {
        owner_password
    };

    let mut permissions = Permissions::all();
    if !options.allow_print {
        permissions.remove(Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY);
    }
    if !options.allow_copy {
        permissions.remove(Permissions::COPYABLE);
    }
    if !options.allow_modify {
        permissions.remove(
            Permissions::MODIFIABLE
                | Permissions::ANNOTABLE
                | Permissions::FILLABLE
                | Permissions::ASSEMBLABLE,
        );
    }

    let state = {
        let version = EncryptionVersion::V2 {
            document: &doc,
            owner_password: owner,
            user_password,
            key_length: 128,
            permissions,
        };
        EncryptionState::try_from(version).context("no se pudo preparar el cifrado")?
    };

    doc.encrypt(&state)
        .context("no se pudo cifrar el PDF")?;
    pdf::save_to(&mut doc, output)?;
    Ok(())
}

/// Remove the password protection of a PDF and save an unencrypted copy.
pub fn unprotect(input: &str, output: &str, password: &str) -> Result<()> {
    let mut doc = lopdf::Document::load_with_password(input, password)
        .with_context(|| {
            format!("no se pudo abrir {input}: contraseña incorrecta o archivo no protegido")
        })?;
    // The loader already decrypted every object; just make sure nothing
    // re-encrypts on save.
    doc.encryption_state = None;
    pdf::save_to(&mut doc, output)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::save_to;
    use lopdf::Object;

    fn build_test_pdf(path: &str) {
        let mut doc = Document::new();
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

        let mut page_dict = lopdf::Dictionary::new();
        page_dict.set("Type", Object::Name(b"Page".to_vec()));
        page_dict.set("Parent", Object::Reference(page_id));
        page_dict.set("Resources", Object::Reference(resources_id));
        page_dict.set("MediaBox", Object::Array(vec![
            Object::Integer(0), Object::Integer(0), Object::Integer(612), Object::Integer(792),
        ]));
        page_dict.set("Contents", Object::Reference(doc.new_object_id()));
        doc.objects.insert(page_id, Object::Dictionary(page_dict));

        let mut pages_dict = lopdf::Dictionary::new();
        pages_dict.set("Type", Object::Name(b"Pages".to_vec()));
        pages_dict.set("Kids", Object::Array(vec![Object::Reference(page_id)]));
        pages_dict.set("Count", Object::Integer(1));
        let pages_id = doc.add_object(Object::Dictionary(pages_dict));

        let mut catalog = lopdf::Dictionary::new();
        catalog.set("Type", Object::Name(b"Catalog".to_vec()));
        catalog.set("Pages", Object::Reference(pages_id));
        let catalog_id = doc.add_object(Object::Dictionary(catalog));
        doc.trailer.set("Root", Object::Reference(catalog_id));
        doc.trailer.set("Size", Object::Integer(
            doc.objects.keys().map(|id| id.0).max().unwrap_or(0) as i64 + 1
        ));

        let id_bytes = b"testpdfid1234567890";
        doc.trailer.set(
            "ID",
            Object::Array(vec![
                Object::string_literal(id_bytes.to_vec()),
                Object::string_literal(id_bytes.to_vec()),
            ]),
        );

        doc.save(path).unwrap();
    }

    #[test]
    fn protect_unprotect_roundtrip() {
        let input = std::env::temp_dir().join("ff_test_protect.pdf");
        let protected = std::env::temp_dir().join("ff_test_protected.pdf");
        let unprotected = std::env::temp_dir().join("ff_test_unprotected.pdf");

        let input_str = input.to_str().unwrap();
        let protected_str = protected.to_str().unwrap();
        let unprotected_str = unprotected.to_str().unwrap();

        build_test_pdf(input_str);

        // Protect
        let opts = ProtectOptions {
            allow_print: true,
            allow_copy: false,
            allow_modify: false,
        };
        let result = protect(input_str, protected_str, "userpass", "ownerpass", &opts);
        assert!(result.is_ok(), "protect should succeed: {:?}", result.err());

        // Unprotect with correct user password
        let result = unprotect(protected_str, unprotected_str, "userpass");
        assert!(result.is_ok(), "unprotect should succeed: {:?}", result.err());

        // Unprotect with wrong password should fail
        let wrong = std::env::temp_dir().join("ff_test_wrong.pdf");
        let wrong_str = wrong.to_str().unwrap();
        let result = unprotect(protected_str, wrong_str, "wrongpass");
        assert!(result.is_err(), "unprotect with wrong password should fail");

        // Cleanup
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&protected);
        let _ = std::fs::remove_file(&unprotected);
        let _ = std::fs::remove_file(&wrong);
    }

    #[test]
    fn protect_empty_passwords_fails() {
        let input = std::env::temp_dir().join("ff_test_empty_pass.pdf");
        let output = std::env::temp_dir().join("ff_test_empty_pass_out.pdf");
        let input_str = input.to_str().unwrap();
        let output_str = output.to_str().unwrap();

        build_test_pdf(input_str);

        let opts = ProtectOptions {
            allow_print: true,
            allow_copy: true,
            allow_modify: true,
        };
        let result = protect(input_str, output_str, "", "", &opts);
        assert!(result.is_err(), "protect with empty passwords should fail");

        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&output);
    }
}
