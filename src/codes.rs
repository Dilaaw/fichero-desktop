//! QR codes et codes-barres, rendus en modules.

use qrcode::{Color, EcLevel, QrCode};
use serde::Serialize;

#[derive(Serialize, Debug, PartialEq)]
pub struct Matrix {
    pub w: usize,
    pub h: usize,
    /// Une lettre par module, ligne par ligne : `1` = noir.
    pub bits: String,
    /// Texte lisible sous un code-barres.
    pub label: String,
}

pub fn encode(kind: &str, text: &str) -> Option<Matrix> {
    match kind {
        "qr" => qr(text),
        "ean" => ean13(text),
        "128" => code128(text),
        _ => None,
    }
}

fn qr(text: &str) -> Option<Matrix> {
    let code = QrCode::with_error_correction_level(text, EcLevel::M).ok()?;
    let w = code.width();
    let bits = code.to_colors().iter().map(|c| if *c == Color::Dark { '1' } else { '0' }).collect();
    Some(Matrix { w, h: w, bits, label: String::new() })
}

fn bars(bits: String, label: String) -> Matrix {
    Matrix { w: bits.len(), h: 1, bits, label }
}

fn ean13(text: &str) -> Option<Matrix> {
    const L: [&str; 10] = [
        "0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011", "0110111", "0001011",
    ];
    const PARITY: [&str; 10] =
        ["LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL", "LGGLGL"];
    let mut d: Vec<u32> = text.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_digit(10)).collect::<Option<_>>()?;
    if d.len() != 12 && d.len() != 13 {
        return None;
    }
    let sum: u32 = d[..12].iter().enumerate().map(|(i, v)| v * if i % 2 == 0 { 1 } else { 3 }).sum();
    let check = (10 - sum % 10) % 10;
    if d.len() == 12 {
        d.push(check);
    } else if d[12] != check {
        return None;
    }
    let flip = |s: &str| -> String { s.chars().map(|c| if c == '1' { '0' } else { '1' }).collect() };
    let mut out = String::from("101");
    for (i, p) in PARITY[d[0] as usize].chars().enumerate() {
        let l = L[d[i + 1] as usize];
        out += &if p == 'L' { l.to_owned() } else { flip(l).chars().rev().collect() };
    }
    out += "01010";
    for v in &d[7..] {
        out += &flip(L[*v as usize]);
    }
    out += "101";
    Some(bars(out, d.iter().map(|v| v.to_string()).collect()))
}

#[rustfmt::skip]
const CODE128: [&str; 107] = [
    "212222","222122","222221","121223","121322","131222","122213","122312","132212","221213","221312","231212",
    "112232","122132","122231","113222","123122","123221","223211","221132","221231","213212","223112","312131",
    "311222","321122","321221","312212","322112","322211","212123","212321","232121","111323","131123","131321",
    "112313","132113","132311","211313","231113","231311","112133","112331","132131","113123","113321","133121",
    "313121","211331","231131","213113","213311","213131","311123","311321","331121","312113","312311","332111",
    "314111","221411","431111","111224","111422","121124","121421","141122","141221","112214","112412","122114",
    "122411","142112","142211","241211","221114","413111","241112","134111","111242","121142","121241","114212",
    "124112","124211","411212","421112","421211","212141","214121","412121","111143","111341","131141","114113",
    "114311","411113","411311","113141","114131","311141","411131","211412","211214","211232","2331112",
];

/// Jeu B, ou jeu C (deux fois plus compact) pour une suite paire de chiffres.
fn code128(text: &str) -> Option<Matrix> {
    let b = text.as_bytes();
    if b.is_empty() || b.len() > 60 || !b.iter().all(|c| (32..127).contains(c)) {
        return None;
    }
    let digits = b.len().is_multiple_of(2) && b.iter().all(u8::is_ascii_digit);
    let mut values: Vec<usize> = if digits {
        std::iter::once(105).chain(b.chunks(2).map(|p| ((p[0] - 48) * 10 + p[1] - 48) as usize)).collect()
    } else {
        std::iter::once(104).chain(b.iter().map(|c| (c - 32) as usize)).collect()
    };
    let sum: usize = values.iter().enumerate().map(|(i, v)| v * i.max(1)).sum();
    values.push(sum % 103);
    values.push(106);
    let mut out = String::new();
    for v in values {
        for (i, w) in CODE128[v].bytes().enumerate() {
            out.extend(std::iter::repeat_n(if i % 2 == 0 { '1' } else { '0' }, (w - b'0') as usize));
        }
    }
    Some(bars(out, text.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code128_table_is_consistent() {
        let mut seen = std::collections::HashSet::new();
        for (i, p) in CODE128.iter().enumerate() {
            let width: u32 = p.bytes().map(|b| (b - b'0') as u32).sum();
            assert_eq!(width, if i == 106 { 13 } else { 11 }, "symbole {i}");
            assert!(seen.insert(p), "symbole {i} en double");
        }
    }

    #[test]
    fn ean13_completes_and_checks_its_key() {
        let full = ean13("400638133393").unwrap();
        assert_eq!(full.label, "4006381333931");
        assert_eq!(full.w, 95);
        assert_eq!(ean13("4006381333931"), Some(full));
        assert_eq!(ean13("4006381333930"), None);
        assert_eq!(ean13("12"), None);
    }
}
