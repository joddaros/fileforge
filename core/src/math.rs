//! Utilidades de texto matemático: limpieza Unicode y conversión entre
//! símbolos Unicode (∫, ∑, α, x²) y notación LaTeX (\int, \sum, \alpha, x^{2}).

/* ---------- limpieza ---------- */

const LIGATURES: &[(char, &str)] = &[
    ('\u{FB00}', "ff"),
    ('\u{FB01}', "fi"),
    ('\u{FB02}', "fl"),
    ('\u{FB03}', "ffi"),
    ('\u{FB04}', "ffl"),
    ('\u{FB05}', "st"),
    ('\u{FB06}', "st"),
];

/// Limpieza segura para cualquier texto extraído: ligaduras tipográficas,
/// guion suave, caracteres de ancho cero y espacios especiales.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\u{00AD}' | '\u{200B}'..='\u{200D}' | '\u{FEFF}' => {}
            '\u{00A0}' | '\u{2007}' | '\u{202F}' => out.push(' '),
            _ => match LIGATURES.iter().find(|(c, _)| *c == ch) {
                Some((_, rep)) => out.push_str(rep),
                None => out.push(ch),
            },
        }
    }
    out
}

/* ---------- superíndices y subíndices ---------- */

const SUP: &[(char, char)] = &[
    ('0', '⁰'), ('1', '¹'), ('2', '²'), ('3', '³'), ('4', '⁴'),
    ('5', '⁵'), ('6', '⁶'), ('7', '⁷'), ('8', '⁸'), ('9', '⁹'),
    ('+', '⁺'), ('-', '⁻'), ('=', '⁼'), ('(', '⁽'), (')', '⁾'),
    ('a', 'ᵃ'), ('b', 'ᵇ'), ('c', 'ᶜ'), ('d', 'ᵈ'), ('e', 'ᵉ'),
    ('f', 'ᶠ'), ('g', 'ᵍ'), ('h', 'ʰ'), ('i', 'ⁱ'), ('j', 'ʲ'),
    ('k', 'ᵏ'), ('l', 'ˡ'), ('m', 'ᵐ'), ('n', 'ⁿ'), ('o', 'ᵒ'),
    ('p', 'ᵖ'), ('r', 'ʳ'), ('s', 'ˢ'), ('t', 'ᵗ'), ('u', 'ᵘ'),
    ('v', 'ᵛ'), ('w', 'ʷ'), ('x', 'ˣ'), ('y', 'ʸ'), ('z', 'ᶻ'),
];

const SUB: &[(char, char)] = &[
    ('0', '₀'), ('1', '₁'), ('2', '₂'), ('3', '₃'), ('4', '₄'),
    ('5', '₅'), ('6', '₆'), ('7', '₇'), ('8', '₈'), ('9', '₉'),
    ('+', '₊'), ('-', '₋'), ('=', '₌'), ('(', '₍'), (')', '₎'),
    ('a', 'ₐ'), ('e', 'ₑ'), ('h', 'ₕ'), ('i', 'ᵢ'), ('j', 'ⱼ'),
    ('k', 'ₖ'), ('l', 'ₗ'), ('m', 'ₘ'), ('n', 'ₙ'), ('o', 'ₒ'),
    ('p', 'ₚ'), ('r', 'ᵣ'), ('s', 'ₛ'), ('t', 'ₜ'), ('u', 'ᵤ'),
    ('v', 'ᵥ'), ('x', 'ₓ'),
];

/// Carácter normal → superíndice Unicode.
pub fn sup_of(c: char) -> Option<char> {
    SUP.iter().find(|(n, _)| *n == c).map(|(_, s)| *s)
}

/// Carácter normal → subíndice Unicode.
pub fn sub_of(c: char) -> Option<char> {
    SUB.iter().find(|(n, _)| *n == c).map(|(_, s)| *s)
}

fn sup_base(c: char) -> Option<char> {
    SUP.iter().find(|(_, s)| *s == c).map(|(n, _)| *n)
}

fn sub_base(c: char) -> Option<char> {
    SUB.iter().find(|(_, s)| *s == c).map(|(n, _)| *n)
}

/* ---------- tabla LaTeX ---------- */

const LATEX: &[(char, &str)] = &[
    ('α', "\\alpha"), ('β', "\\beta"), ('γ', "\\gamma"), ('δ', "\\delta"),
    ('ε', "\\epsilon"), ('ζ', "\\zeta"), ('η', "\\eta"), ('θ', "\\theta"),
    ('ι', "\\iota"), ('κ', "\\kappa"), ('λ', "\\lambda"), ('μ', "\\mu"),
    ('ν', "\\nu"), ('ξ', "\\xi"), ('π', "\\pi"), ('ρ', "\\rho"),
    ('σ', "\\sigma"), ('τ', "\\tau"), ('υ', "\\upsilon"), ('φ', "\\phi"),
    ('χ', "\\chi"), ('ψ', "\\psi"), ('ω', "\\omega"),
    ('Γ', "\\Gamma"), ('Δ', "\\Delta"), ('Θ', "\\Theta"), ('Λ', "\\Lambda"),
    ('Ξ', "\\Xi"), ('Π', "\\Pi"), ('Σ', "\\Sigma"), ('Υ', "\\Upsilon"),
    ('Φ', "\\Phi"), ('Ψ', "\\Psi"), ('Ω', "\\Omega"),
    ('∫', "\\int"), ('∬', "\\iint"), ('∭', "\\iiint"), ('∮', "\\oint"),
    ('∑', "\\sum"), ('∏', "\\prod"), ('√', "\\sqrt"),
    ('∞', "\\infty"), ('∂', "\\partial"), ('∇', "\\nabla"),
    ('±', "\\pm"), ('∓', "\\mp"), ('×', "\\times"), ('÷', "\\div"),
    ('·', "\\cdot"), ('⋅', "\\cdot"), ('∘', "\\circ"),
    ('≤', "\\leq"), ('≥', "\\geq"), ('≠', "\\neq"), ('≈', "\\approx"),
    ('≡', "\\equiv"), ('∼', "\\sim"), ('∝', "\\propto"),
    ('∈', "\\in"), ('∉', "\\notin"), ('⊂', "\\subset"), ('⊃', "\\supset"),
    ('⊆', "\\subseteq"), ('⊇', "\\supseteq"), ('∪', "\\cup"), ('∩', "\\cap"),
    ('∅', "\\emptyset"), ('∀', "\\forall"), ('∃', "\\exists"), ('¬', "\\neg"),
    ('∧', "\\wedge"), ('∨', "\\vee"),
    ('→', "\\rightarrow"), ('←', "\\leftarrow"), ('↔', "\\leftrightarrow"),
    ('⇒', "\\Rightarrow"), ('⇐', "\\Leftarrow"), ('⇔', "\\Leftrightarrow"),
    ('∴', "\\therefore"), ('∵', "\\because"),
    ('°', "^\\circ"), ('′', "'"), ('″', "''"), ('…', "\\ldots"),
    ('−', "-"), ('ℓ', "\\ell"), ('ℏ', "\\hbar"), ('ℜ', "\\Re"), ('ℑ', "\\Im"),
    ('ℵ', "\\aleph"), ('⊥', "\\perp"), ('∥', "\\parallel"), ('∠', "\\angle"),
    ('△', "\\triangle"), ('□', "\\square"), ('⊕', "\\oplus"), ('⊗', "\\otimes"),
    ('⊙', "\\odot"), ('⟨', "\\langle"), ('⟩', "\\rangle"),
    ('½', "\\frac{1}{2}"), ('¼', "\\frac{1}{4}"), ('¾', "\\frac{3}{4}"),
];

fn latex_of(c: char) -> Option<&'static str> {
    LATEX.iter().find(|(u, _)| *u == c).map(|(_, l)| *l)
}

fn unicode_of_cmd(name: &str) -> Option<char> {
    LATEX
        .iter()
        .find(|(_, l)| l.trim_start_matches('\\') == name || *l == format!("\\{name}"))
        .map(|(u, _)| *u)
}

/* ---------- Unicode → LaTeX ---------- */

/// Convierte símbolos Unicode y superíndices/subíndices a LaTeX.
pub fn to_latex(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        if let Some(_) = sup_base(chars[i]) {
            let mut run = String::new();
            while i < chars.len() {
                match sup_base(chars[i]) {
                    Some(b) => { run.push(b); i += 1; }
                    None => break,
                }
            }
            out.push_str(&format!("^{{{run}}}"));
            continue;
        }
        if let Some(_) = sub_base(chars[i]) {
            let mut run = String::new();
            while i < chars.len() {
                match sub_base(chars[i]) {
                    Some(b) => { run.push(b); i += 1; }
                    None => break,
                }
            }
            out.push_str(&format!("_{{{run}}}"));
            continue;
        }
        match latex_of(chars[i]) {
            Some(cmd) => out.push_str(cmd),
            None => out.push(chars[i]),
        }
        i += 1;
    }
    out
}

/* ---------- LaTeX → Unicode ---------- */

fn matching_brace(chars: &[char], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in chars.iter().enumerate().skip(start) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Convierte comandos LaTeX sencillos (\alpha, \int, x^{2}) a Unicode.
pub fn to_unicode(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            let mut j = i + 1;
            let mut name = String::new();
            if j < chars.len() && chars[j].is_ascii_alphabetic() {
                while j < chars.len() && chars[j].is_ascii_alphabetic() {
                    name.push(chars[j]);
                    j += 1;
                }
            } else if j < chars.len() {
                name.push(chars[j]);
                j += 1;
            }
            if let Some(u) = unicode_of_cmd(&name) {
                out.push(u);
                i = j;
                if i < chars.len() && chars[i] == ' ' {
                    i += 1;
                }
                continue;
            }
            out.push('\\');
            i += 1;
            continue;
        }
        if (c == '^' || c == '_') && i + 1 < chars.len() {
            if chars[i + 1] == '{' {
                if let Some(end) = matching_brace(&chars, i + 1) {
                    let inner = &chars[i + 2..end];
                    let converted: Option<String> = inner
                        .iter()
                        .map(|x| if c == '^' { sup_of(*x) } else { sub_of(*x) })
                        .collect();
                    if let Some(conv) = converted {
                        out.push_str(&conv);
                        i = end + 1;
                        continue;
                    }
                }
            } else if let Some(conv) = if c == '^' { sup_of(chars[i + 1]) } else { sub_of(chars[i + 1]) } {
                out.push(conv);
                i += 2;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latex_roundtrip() {
        assert_eq!(to_latex("∫ x² dx = x³/3"), "\\int x^{2} dx = x^{3}/3");
        assert_eq!(to_unicode("\\alpha^2 + \\beta"), "α² + β");
    }

    #[test]
    fn normalize_cleans() {
        assert_eq!(normalize("ﬁ\u{00AD}le\u{200B}x"), "filex");
    }

    #[test]
    fn subscripts() {
        assert_eq!(to_latex("H₂O"), "H_{2}O");
        assert_eq!(to_unicode("H_{2}O"), "H₂O");
    }

    #[test]
    fn latex_complex_symbols() {
        assert_eq!(to_latex("α β γ Σ ∫ √ ∞ ± ≤ ≠"), "\\alpha \\beta \\gamma \\Sigma \\int \\sqrt \\infty \\pm \\leq \\neq");
        assert_eq!(to_unicode("\\ell \\hbar"), "ℓℏ");
    }

    #[test]
    fn superscripts_mixed() {
        assert_eq!(to_latex("x² + y³"), "x^{2} + y^{3}");
        assert_eq!(to_unicode("x^{2} + y^{3}"), "x² + y³");
    }

    #[test]
    fn normalize_preserves_valid_unicode() {
        assert_eq!(normalize("café naïve"), "café naïve");
    }
}
