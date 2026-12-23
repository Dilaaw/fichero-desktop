//! Lecture des tableaux (Excel et CSV). Les valeurs sont rendues comme Excel les affiche dans la langue de l'app.

use std::collections::HashMap;
use std::io::Read;

use flate2::read::DeflateDecoder;

use crate::lang::{Lang, Locale};

/// Au-delà, les lignes sont laissées de côté et l'interface le dit.
pub const MAX_ROWS: usize = 2000;
const MAX_COLS: usize = 60;
/// Taille décompressée maximale d'un élément du classeur.
const MAX_PART: u64 = 256 << 20;

#[derive(Debug, PartialEq)]
pub enum Error {
    /// Un autre format de tableur : à exporter.
    Format,
    Empty,
}

#[derive(Debug, PartialEq)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
    /// Le fichier contenait plus de lignes.
    pub more: bool,
}

pub fn read(bytes: &[u8], ext: &str, locale: Locale) -> Result<Table, Error> {
    let ext = ext.to_ascii_lowercase();
    let rows = if bytes.starts_with(b"PK") {
        workbook(bytes, locale).ok_or(Error::Format)?
    } else if matches!(ext.as_str(), "csv" | "tsv" | "txt") {
        csv(&decode(bytes))
    } else {
        return Err(Error::Format);
    };
    tidy(rows)
}

/// Retire les lignes et les colonnes vides, et aligne les longueurs.
fn tidy(mut rows: Vec<Vec<String>>) -> Result<Table, Error> {
    for cell in rows.iter_mut().flatten() {
        *cell = cell.replace("\r\n", "\n").replace('\r', "\n").trim().to_owned();
    }
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    let more = rows.len() > MAX_ROWS + 1;
    rows.truncate(MAX_ROWS + 1);
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let filled = |i: &usize| rows.iter().any(|r| r.get(*i).is_some_and(|c| !c.is_empty()));
    let cols: Vec<usize> = (0..width).filter(filled).take(MAX_COLS).collect();
    if cols.is_empty() {
        return Err(Error::Empty);
    }
    let rows = rows.iter().map(|r| cols.iter().map(|i| r.get(*i).cloned().unwrap_or_default()).collect()).collect();
    Ok(Table { rows, more })
}

/* ---------- CSV ---------- */

/// UTF-8 ou UTF-16, sinon l'encodage Windows des CSV d'Excel.
pub(crate) fn decode(b: &[u8]) -> String {
    let wide = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].as_chunks::<2>().0.iter().map(|c| f(*c)).collect::<Vec<_>>());
    match b {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        _ => match std::str::from_utf8(b) {
            Ok(s) => s.to_owned(),
            Err(_) => b.iter().map(|c| windows(*c)).collect(),
        },
    }
}

fn windows(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“',
        '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    if (0x80..0xA0).contains(&b) { HIGH[b as usize - 0x80] } else { b as char }
}

fn csv(text: &str) -> Vec<Vec<String>> {
    // Excel accepte une première ligne « sep=; ».
    let (hint, text) = match text.split_once('\n') {
        Some((first, rest)) if first.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("sep=")) => (first[4..].trim_end().chars().next(), rest),
        _ => (None, text),
    };
    let sep = hint.unwrap_or_else(|| separator(text));
    let (mut rows, mut row, mut cell) = (vec![], vec![], String::new());
    let (mut quoted, mut chars) = (false, text.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => cell.extend(chars.next()),
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            _ if quoted => cell.push(c),
            _ if c == sep => row.push(std::mem::take(&mut cell)),
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            _ => cell.push(c),
        }
    }
    row.push(cell);
    rows.push(row);
    rows
}

/// Le séparateur le plus présent hors guillemets dans les premières lignes.
fn separator(text: &str) -> char {
    let mut quoted = false;
    let mut count = [(';', 0), ('\t', 0), (',', 0), ('|', 0)];
    for c in text.lines().take(10).flat_map(str::chars) {
        if c == '"' {
            quoted = !quoted;
        } else if !quoted && let Some(n) = count.iter_mut().find(|n| n.0 == c) {
            n.1 += 1;
        }
    }
    // À égalité, l'ordre de la liste l'emporte ; une virgule peut être décimale.
    let best = count.iter().rev().max_by_key(|n| n.1).filter(|n| n.1 > 0).map_or(';', |n| n.0);
    let first = |c: char| text.lines().next().is_some_and(|l| l.contains(c));
    if best == ',' && first(';') { ';' } else if best == ',' && first('\t') { '\t' } else { best }
}

/* ---------- Classeur Excel ---------- */

struct Zip<'a> {
    bytes: &'a [u8],
    /// nom → (début de l'en-tête local, taille compressée, compressé)
    files: HashMap<String, (usize, usize, bool)>,
}

impl<'a> Zip<'a> {
    fn open(bytes: &'a [u8]) -> Option<Self> {
        let u16_at = |i: usize| Some(u16::from_le_bytes(bytes.get(i..i + 2)?.try_into().ok()?) as usize);
        let u32_at = |i: usize| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?) as usize);
        let end = bytes.windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let (count, mut at) = (u16_at(end + 10)?, u32_at(end + 16)?);
        let mut files = HashMap::new();
        for _ in 0..count {
            if bytes.get(at..at + 4)? != b"PK\x01\x02" {
                return None;
            }
            let (name, extra, note) = (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
            let path = String::from_utf8_lossy(bytes.get(at + 46..at + 46 + name)?).into_owned();
            files.insert(path, (u32_at(at + 42)?, u32_at(at + 20)?, u16_at(at + 10)? == 8));
            at += 46 + name + extra + note;
        }
        Some(Self { bytes, files })
    }

    fn text(&self, path: &str) -> Option<String> {
        let (at, size, packed) = *self.files.get(path.trim_start_matches('/'))?;
        let n = |i: usize| Some(u16::from_le_bytes(self.bytes.get(i..i + 2)?.try_into().ok()?) as usize);
        let start = at + 30 + n(at + 26)? + n(at + 28)?;
        let raw = self.bytes.get(start..start.checked_add(size)?)?;
        let mut out = vec![];
        if packed {
            DeflateDecoder::new(raw).take(MAX_PART).read_to_end(&mut out).ok()?;
        } else {
            out.extend(raw);
        }
        Some(String::from_utf8_lossy(&out).into_owned())
    }
}

enum Xml<'a> {
    /// Nom sans préfixe, attributs bruts, balise vide.
    Open(&'a str, &'a str, bool),
    Close(&'a str),
    Text(&'a str, bool),
}

/// Parcours minimal d'un XML bien formé.
struct Scan<'a>(&'a str);

impl<'a> Iterator for Scan<'a> {
    type Item = Xml<'a>;
    fn next(&mut self) -> Option<Xml<'a>> {
        loop {
            let s = self.0;
            if s.is_empty() {
                return None;
            }
            if !s.starts_with('<') {
                let end = s.find('<').unwrap_or(s.len());
                self.0 = &s[end..];
                return Some(Xml::Text(&s[..end], true));
            }
            if let Some(rest) = s.strip_prefix("<![CDATA[") {
                let end = rest.find("]]>")?;
                self.0 = &rest[end + 3..];
                return Some(Xml::Text(&rest[..end], false));
            }
            if s.starts_with("<!--") {
                self.0 = &s[s.find("-->")? + 3..];
                continue;
            }
            // Un « > » peut se trouver dans une valeur d'attribut.
            let mut quote = None;
            let end = s.bytes().position(|c| match quote {
                Some(q) => {
                    if c == q {
                        quote = None;
                    }
                    false
                }
                None if c == b'"' || c == b'\'' => {
                    quote = Some(c);
                    false
                }
                None => c == b'>',
            })?;
            let tag = &s[1..end];
            self.0 = &s[end + 1..];
            if tag.starts_with(['?', '!']) {
                continue;
            }
            let local = |n: &'a str| n.rsplit(':').next().unwrap_or(n);
            if let Some(name) = tag.strip_prefix('/') {
                return Some(Xml::Close(local(name.trim())));
            }
            let empty = tag.ends_with('/');
            let tag = tag.trim_end_matches('/');
            let (name, attrs) = tag.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((tag, ""));
            return Some(Xml::Open(local(name), attrs, empty));
        }
    }
}

fn attr(attrs: &str, key: &str) -> Option<String> {
    let mut rest = attrs;
    while let Some((name, after)) = rest.split_once('=') {
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (value, next) = after[1..].split_once(quote)?;
        if name.trim() == key {
            return Some(unescape(value));
        }
        rest = next;
    }
    None
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e < 12) else { break };
        let code = |s: &str, radix| u32::from_str_radix(s, radix).ok().and_then(char::from_u32);
        match &rest[1..end] {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            e if e.starts_with("#x") => out.extend(code(&e[2..], 16)),
            e if e.starts_with('#') => out.extend(code(&e[1..], 10)),
            _ => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    // Excel écrit ainsi les retours chariot dans les cellules.
    out.replace("_x000D_", "")
}

/// Première feuille visible du classeur.
fn workbook(bytes: &[u8], locale: Locale) -> Option<Vec<Vec<String>>> {
    let zip = Zip::open(bytes)?;
    let book = zip.text("xl/workbook.xml")?;
    let (mut target, mut base1904) = (None, false);
    for x in Scan(&book) {
        match x {
            Xml::Open("workbookPr", a, _) => base1904 = attr(a, "date1904").is_some_and(|v| v == "1" || v == "true"),
            Xml::Open("sheet", a, _) if target.is_none() && attr(a, "state").is_none_or(|s| s == "visible") => {
                // Le préfixe de l'attribut « id » dépend du logiciel.
                target = ["r:id", "relationships:id", "ns1:id", "d3p1:id"].iter().find_map(|k| attr(a, k));
            }
            _ => {}
        }
    }
    let rels = zip.text("xl/_rels/workbook.xml.rels").unwrap_or_default();
    let path = Scan(&rels).find_map(|x| match x {
        Xml::Open("Relationship", a, _) if attr(a, "Id") == target && target.is_some() => attr(a, "Target"),
        _ => None,
    });
    let path = match path {
        Some(p) if p.starts_with('/') => p,
        Some(p) => format!("xl/{p}"),
        None => "xl/worksheets/sheet1.xml".into(),
    };
    let sheet = zip.text(&path)?;
    let shared = zip.text("xl/sharedStrings.xml").map(|s| strings(&s)).unwrap_or_default();
    let formats = zip.text("xl/styles.xml").map(|s| styles(&s, locale)).unwrap_or_default();
    Some(cells(&sheet, &shared, &formats, base1904, locale))
}

/// Textes partagés, sans les annotations phonétiques.
fn strings(xml: &str) -> Vec<String> {
    let (mut out, mut cur, mut on, mut phonetic) = (vec![], String::new(), false, false);
    for x in Scan(xml) {
        match x {
            Xml::Open("si", _, true) => out.push(String::new()),
            Xml::Close("si") => out.push(std::mem::take(&mut cur)),
            Xml::Open("rPh", _, empty) => phonetic = !empty,
            Xml::Close("rPh") => phonetic = false,
            Xml::Open("t", _, empty) => on = !empty && !phonetic,
            Xml::Close("t") => on = false,
            Xml::Text(t, escaped) if on => cur.push_str(&if escaped { unescape(t) } else { t.to_owned() }),
            _ => {}
        }
    }
    out
}

/// Format de nombre de chaque style de cellule.
fn styles(xml: &str, locale: Locale) -> Vec<String> {
    let (mut custom, mut out, mut inside) = (HashMap::new(), vec![], false);
    for x in Scan(xml) {
        match x {
            Xml::Open("numFmt", a, _) => {
                custom.extend(attr(a, "numFmtId").zip(attr(a, "formatCode")));
            }
            Xml::Open("cellXfs", ..) => inside = true,
            Xml::Close("cellXfs") => inside = false,
            Xml::Open("xf", a, _) if inside => {
                let id = attr(a, "numFmtId").unwrap_or_default();
                out.push(custom.get(&id).cloned().unwrap_or_else(|| builtin(&id, locale)));
            }
            _ => {}
        }
    }
    out
}

/// Formats intégrés, tels qu'Excel les adapte à la région.
fn builtin(id: &str, locale: Locale) -> String {
    let price = |number: &str| match locale.lang() {
        Lang::Fr => format!("{number} \"{}\"", locale.currency()),
        Lang::En => format!("\"{}\"{number}", locale.currency()),
    };
    let us = locale.american();
    match id {
        "1" => "0",
        "2" => "0.00",
        "3" | "37" | "38" | "41" => "#,##0",
        "4" | "39" | "40" | "43" => "#,##0.00",
        "5" | "6" | "42" => return price("#,##0"),
        "7" | "8" | "44" => return price("#,##0.00"),
        "9" => "0%",
        "10" => "0.00%",
        "14" if us => "m/d/yyyy",
        "14" => "dd/mm/yyyy",
        "15" => "d-mmm-yy",
        "16" => "d-mmm",
        "17" => "mmm-yy",
        "18" => "h:mm AM/PM",
        "19" => "h:mm:ss AM/PM",
        "20" => "hh:mm",
        "21" => "hh:mm:ss",
        "22" if us => "m/d/yyyy h:mm",
        "22" => "dd/mm/yyyy hh:mm",
        "45" => "mm:ss",
        "46" => "[h]:mm:ss",
        "47" => "mm:ss",
        _ => "General",
    }
    .into()
}

/// Les lignes et colonnes masquées ou filtrées dans Excel ne sont pas reprises.
fn cells(xml: &str, shared: &[String], formats: &[String], base1904: bool, locale: Locale) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut hidden, mut cols) = (vec![], vec![], false, vec![]);
    let (mut col, mut kind, mut style) = (0, String::new(), 0);
    let (mut value, mut on, mut phonetic) = (String::new(), false, false);
    for x in Scan(xml) {
        match x {
            Xml::Open("col", a, _) if attr(a, "hidden").is_some_and(|v| v == "1" || v == "true") => {
                let n = |k| attr(a, k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                cols.push(n("min")..=n("max"));
            }
            Xml::Open("row", a, false) => {
                hidden = attr(a, "hidden").is_some_and(|v| v == "1" || v == "true");
                row = vec![];
                col = 0;
            }
            Xml::Close("row") => {
                if !hidden && row.iter().any(|c: &String| !c.trim().is_empty()) {
                    rows.push(std::mem::take(&mut row));
                    if rows.len() > MAX_ROWS + 1 {
                        break;
                    }
                }
            }
            Xml::Open("c", a, empty) => {
                col = attr(a, "r").and_then(|r| column(&r)).unwrap_or(col + 1);
                if !empty {
                    kind = attr(a, "t").unwrap_or_default();
                    style = attr(a, "s").and_then(|s| s.parse().ok()).unwrap_or(0);
                    value.clear();
                }
            }
            Xml::Close("c") => {
                if value.is_empty() || col == 0 || col > 16384 || cols.iter().any(|r| r.contains(&col)) {
                    continue;
                }
                let text = match kind.as_str() {
                    "s" => value.trim().parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
                    "b" => match (locale.lang(), value.trim() == "1") {
                        (Lang::Fr, true) => "VRAI",
                        (Lang::Fr, false) => "FAUX",
                        (Lang::En, true) => "TRUE",
                        (Lang::En, false) => "FALSE",
                    }
                    .into(),
                    "" | "n" => match value.trim().parse::<f64>() {
                        Ok(v) => show(v, formats.get(style).map_or("General", String::as_str), base1904, locale),
                        Err(_) => value.clone(),
                    },
                    _ => value.clone(),
                };
                if row.len() < col {
                    row.resize(col, String::new());
                }
                row[col - 1] = text;
            }
            Xml::Open("rPh", _, empty) => phonetic = !empty,
            Xml::Close("rPh") => phonetic = false,
            Xml::Open("v" | "t", _, empty) => on = !empty && !phonetic,
            Xml::Close("v" | "t") => on = false,
            Xml::Text(t, escaped) if on => value.push_str(&if escaped { unescape(t) } else { t.to_owned() }),
            _ => {}
        }
    }
    rows
}

/// « AB12 » → 28.
fn column(cell: &str) -> Option<usize> {
    let n = cell.bytes().take_while(u8::is_ascii_alphabetic).try_fold(0usize, |n, b| n.checked_mul(26)?.checked_add((b.to_ascii_uppercase() - b'A') as usize + 1))?;
    (n > 0).then_some(n)
}

/* ---------- Affichage des nombres ---------- */

/// Espace insécable : un prix ne se coupe pas en deux lignes.
const NBSP: char = '\u{A0}';

/// Signe décimal et séparateur de milliers.
fn marks(lang: Lang) -> (char, char) {
    if lang == Lang::Fr { (',', NBSP) } else { ('.', ',') }
}

/// Nombre tel qu'Excel l'affiche avec ce format.
fn show(v: f64, code: &str, base1904: bool, locale: Locale) -> String {
    let lang = locale.lang();
    let parts = sections(code);
    let negative = v < 0.0 && parts.len() > 1;
    let part = match parts.len() {
        0 => return general(v, lang),
        1 => &parts[0],
        n if n > 2 && v == 0.0 => &parts[2],
        _ if v < 0.0 => &parts[1],
        _ => &parts[0],
    };
    let tokens = tokens(part, locale);
    if tokens.iter().any(|t| matches!(t, Token::Date(..))) {
        return if v < 0.0 { general(v, lang) } else { date(v, &tokens, base1904, named(part).unwrap_or(lang)) };
    }
    let digits = tokens.iter().any(|t| matches!(t, Token::Digit(_)));
    if tokens.iter().any(|t| matches!(t, Token::General)) || (!digits && part.contains('@')) {
        let lit = |t: &Token| match t {
            Token::Lit(s) => s.clone(),
            Token::General => general(if negative { -v } else { v }, lang),
            _ => String::new(),
        };
        return if digits || part.contains('@') { general(v, lang) } else { tokens.iter().map(lit).collect::<String>().trim().into() };
    }
    let text = number(v.abs(), &tokens, lang);
    // Avec une seule section, le signe est ajouté devant.
    let sign = if v < 0.0 && !negative && text.bytes().any(|b| (b'1'..=b'9').contains(&b)) { "-" } else { "" };
    format!("{sign}{}", text.trim())
}

fn sections(code: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut escaped) = (vec![], String::new(), false, false);
    for c in code.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if !quoted => escaped = true,
            '"' => quoted = !quoted,
            ';' if !quoted => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur);
    // « Général » ou un code vide.
    if out.len() == 1 && (out[0].is_empty() || out[0].eq_ignore_ascii_case("general")) { vec![] } else { out }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Lit(String),
    Digit(char),
    Point,
    /// Séparateur de milliers, ou division par mille en fin de nombre.
    Comma,
    Percent,
    /// Lettre et nombre de répétitions ; `true` pour une durée entre crochets.
    Date(char, usize, bool),
    Noon,
    General,
}

/// Langue imposée par le format, comme « [$-40C] » ou « [$-fr-FR] ».
fn named(code: &str) -> Option<Lang> {
    let tag = code.split("[$").skip(1).find_map(|s| s.split(']').next()?.split_once('-'))?.1;
    let known = |id: &str| u32::from_str_radix(id, 16).ok().map(|n| n & 0x3FF);
    match tag.get(..2)?.to_ascii_lowercase().as_str() {
        "fr" => Some(Lang::Fr),
        "en" => Some(Lang::En),
        _ => match known(tag.split(',').next()?)? {
            0x0C => Some(Lang::Fr),
            0x09 => Some(Lang::En),
            _ => None,
        },
    }
}

fn tokens(code: &str, locale: Locale) -> Vec<Token> {
    // Formats « date longue » et « heure » du système.
    let code = match locale.american() {
        true if code.contains("[$-F800]") => "dddd, mmmm d, yyyy",
        true if code.contains("[$-F400]") => "h:mm:ss AM/PM",
        _ if code.contains("[$-F800]") => "dddd d mmmm yyyy",
        _ if code.contains("[$-F400]") => "hh:mm:ss",
        _ => code,
    };
    let mut out = vec![];
    let c: Vec<char> = code.chars().collect();
    let mut i = 0;
    let starts = |i: usize, s: &str| c[i..].iter().take(s.len()).collect::<String>().eq_ignore_ascii_case(s);
    while i < c.len() {
        match c[i] {
            '"' => {
                let end = c[i + 1..].iter().position(|x| *x == '"').map_or(c.len(), |n| i + 1 + n);
                out.push(Token::Lit(c[i + 1..end].iter().collect()));
                i = end;
            }
            '\\' => {
                out.extend(c.get(i + 1).map(|x| Token::Lit(x.to_string())));
                i += 1;
            }
            // Largeur d'un caractère, ou remplissage : sans objet hors d'une cellule.
            '_' | '*' => i += 1,
            '[' => {
                let end = c[i..].iter().position(|x| *x == ']').map_or(c.len(), |n| i + n);
                let inside: String = c[i + 1..end].iter().collect();
                if let Some(money) = inside.strip_prefix('$') {
                    out.push(Token::Lit(money.split('-').next().unwrap_or("").into()));
                } else if let Some(k) = inside.chars().next().map(|k| k.to_ascii_lowercase()).filter(|k| "hms".contains(*k) && inside.chars().all(|x| x.eq_ignore_ascii_case(k))) {
                    out.push(Token::Date(k, inside.len(), true));
                }
                i = end;
            }
            _ if starts(i, "general") => {
                out.push(Token::General);
                i += 6;
            }
            _ if starts(i, "am/pm") => {
                out.push(Token::Noon);
                i += 4;
            }
            'd' | 'D' | 'm' | 'M' | 'y' | 'Y' | 'h' | 'H' | 's' | 'S' => {
                let k = c[i].to_ascii_lowercase();
                let n = c[i..].iter().take_while(|x| x.to_ascii_lowercase() == k).count();
                out.push(Token::Date(k, n, false));
                i += n - 1;
            }
            '0' | '#' | '?' => out.push(Token::Digit(c[i])),
            '.' => out.push(Token::Point),
            ',' => out.push(Token::Comma),
            '%' => out.push(Token::Percent),
            '@' => {}
            x => out.push(Token::Lit(x.to_string())),
        }
        i += 1;
    }
    out
}

/// Chiffres de `v` arrondis à `dec` décimales, comme on le ferait à la main sur 15 chiffres.
fn fixed(v: f64, dec: usize) -> (String, String) {
    let s = format!("{v:.14e}");
    let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let point = exp.parse::<i32>().unwrap_or(0) + 1;
    let mut d: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    let lead = (1 - point).max(0) as usize;
    d.splice(0..0, std::iter::repeat_n(0, lead));
    let whole = point.max(1) as usize;
    let cut = whole + dec;
    let up = d.get(cut).is_some_and(|x| *x >= 5);
    d.resize(cut, 0);
    let mut carry = up;
    for x in d.iter_mut().rev() {
        if !carry {
            break;
        }
        *x = if *x == 9 { 0 } else { *x + 1 };
        carry = *x == 0;
    }
    if carry {
        d.insert(0, 1);
    }
    let text: String = d.iter().map(|x| (x + b'0') as char).collect();
    let (a, b) = text.split_at(text.len() - dec);
    (a.trim_start_matches('0').to_owned(), b.to_owned())
}

/// Format « Standard » : au plus dix chiffres, sans exposant pour ne pas abîmer un code-barres.
fn general(v: f64, lang: Lang) -> String {
    let room = fixed(v.abs(), 0).0.len().max(1);
    let (a, b) = fixed(v.abs(), 10usize.saturating_sub(room));
    let b = b.trim_end_matches('0');
    let sign = if v < 0.0 && !(a.is_empty() && b.is_empty()) { "-" } else { "" };
    let a = if a.is_empty() { "0" } else { &a };
    if b.is_empty() { format!("{sign}{a}") } else { format!("{sign}{a}{}{b}", marks(lang).0) }
}

fn number(v: f64, tokens: &[Token], lang: Lang) -> String {
    let (comma, thousands) = marks(lang);
    let point = tokens.iter().position(|t| *t == Token::Point).unwrap_or(tokens.len());
    let is_digit = |t: &Token| matches!(t, Token::Digit(_));
    let last = tokens.iter().rposition(is_digit).unwrap_or(0);
    let last_whole = tokens[..point].iter().rposition(is_digit).unwrap_or(0);
    let commas = tokens.iter().enumerate().filter(|(_, t)| **t == Token::Comma);
    let (group, scale) = commas.fold((false, 0), |(g, s), (i, _)| if i > last || (i > last_whole && i < point) { (g, s + 1) } else { (true, s) });
    let percent = tokens.iter().filter(|t| **t == Token::Percent).count() as i32;
    let decimals: Vec<char> = tokens[point..].iter().filter_map(|t| if let Token::Digit(c) = t { Some(*c) } else { None }).collect();
    let (whole, part) = fixed(v * 100f64.powi(percent) / 1000f64.powi(scale), decimals.len());
    // Les chiffres se rangent par la droite dans les emplacements, comme un numéro de téléphone.
    let places = tokens[..point].iter().filter(|t| is_digit(t)).count();
    let whole: Vec<char> = whole.chars().collect();
    let (mut out, mut seen) = (String::new(), 0);
    let push = |out: &mut String, right: usize, zero: char| {
        let digit = whole.len().checked_sub(right + 1).map(|i| whole[i]);
        if let Some(d) = digit.or((zero == '0').then_some('0')) {
            out.push(d);
            if group && right > 0 && right.is_multiple_of(3) {
                out.push(thousands);
            }
        }
    };
    let mut shown = 0;
    let keep = part.trim_end_matches('0').len().max(decimals.iter().rposition(|c| *c == '0').map_or(0, |i| i + 1));
    for (i, t) in tokens.iter().enumerate() {
        match t {
            Token::Digit(c) if i < point => {
                if seen == 0 {
                    (places..whole.len()).rev().for_each(|right| push(&mut out, right, *c));
                }
                seen += 1;
                push(&mut out, places - seen, *c);
            }
            Token::Digit(_) => {
                if shown < keep {
                    out.extend(part.chars().nth(shown));
                }
                shown += 1;
            }
            Token::Point if keep > 0 => out.push(comma),
            Token::Percent => out.push('%'),
            Token::Lit(s) => out.push_str(&s.replace(' ', "\u{A0}")),
            _ => {}
        }
    }
    out.trim_matches(|c: char| c == NBSP || c == ' ').to_owned()
}

/// Année, mois, jour depuis le nombre de jours écoulés depuis 1970.
fn civil(days: i64) -> (i64, usize, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month as usize, doy - (153 * mp + 2) / 5 + 1)
}

struct Names {
    months: [&'static str; 12],
    short: [&'static str; 12],
    days: [&'static str; 7],
    /// Point des jours abrégés.
    dot: &'static str,
}
const FRENCH: Names = Names {
    months: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    short: ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
    days: ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
    dot: ".",
};
const ENGLISH: Names = Names {
    months: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    short: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    dot: "",
};

fn date(v: f64, tokens: &[Token], base1904: bool, lang: Lang) -> String {
    let names = if lang == Lang::Fr { &FRENCH } else { &ENGLISH };
    let total = (v * 86400.0).round() as i64;
    let (serial, time) = (total.div_euclid(86400), total.rem_euclid(86400));
    // Excel compte un 29 février 1900 qui n'a pas existé.
    let days = serial - if base1904 { 24_107 } else if serial < 60 { 25_568 } else { 25_569 };
    let (year, month, day) = civil(days);
    let weekday = (days + 3).rem_euclid(7) as usize;
    let noon = tokens.contains(&Token::Noon);
    let pad = |n: i64, w: usize| format!("{n:0w$}");
    let near = |i: usize, back: bool| {
        let f = |t: &Token| if let Token::Date(k, ..) = t { Some(*k) } else { None };
        if back { tokens[..i].iter().rev().find_map(f) } else { tokens[i + 1..].iter().find_map(f) }
    };
    let mut out = String::new();
    for (i, t) in tokens.iter().enumerate() {
        match t {
            Token::Date('h', n, true) => out.push_str(&pad(total / 3600, *n)),
            Token::Date('m', n, true) => out.push_str(&pad(total / 60, *n)),
            Token::Date('s', n, true) => out.push_str(&pad(total, *n)),
            Token::Date('y', n, _) => out.push_str(&if *n > 2 { pad(year, 4) } else { pad(year.rem_euclid(100), 2) }),
            Token::Date('d', n, _) => match n {
                1 | 2 => out.push_str(&pad(day, *n)),
                3 => out.extend(names.days[weekday].chars().take(3).chain(names.dot.chars())),
                _ => out.push_str(names.days[weekday]),
            },
            Token::Date('h', n, _) => {
                let h = time / 3600;
                out.push_str(&pad(if noon { (h + 11) % 12 + 1 } else { h }, *n.min(&2)));
            }
            Token::Date('s', n, _) => out.push_str(&pad(time % 60, *n.min(&2))),
            // « m » : minutes après une heure ou avant des secondes, sinon mois.
            Token::Date('m', n, _) if *n < 3 && (near(i, true) == Some('h') || near(i, false) == Some('s')) => out.push_str(&pad(time / 60 % 60, *n)),
            Token::Date('m', n, _) => match n {
                1 | 2 => out.push_str(&pad(month as i64, *n)),
                3 => out.push_str(names.short[month - 1]),
                5 => out.extend(names.months[month - 1].chars().take(1).flat_map(char::to_uppercase)),
                _ => out.push_str(names.months[month - 1]),
            },
            Token::Noon => out.push_str(if time < 43200 { "AM" } else { "PM" }),
            Token::Lit(s) => out.push_str(s),
            Token::Comma => out.push(','),
            Token::Point if !matches!(tokens.get(i + 1), Some(Token::Digit(_))) => out.push('.'),
            _ => {}
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fr() -> Locale {
        Locale::choose("fr-FR", None)
    }
    fn read(bytes: &[u8], ext: &str) -> Result<Table, Error> {
        super::read(bytes, ext, fr())
    }
    fn show(v: f64, code: &str, base1904: bool) -> String {
        super::show(v, code, base1904, fr())
    }

    /// Archive non compressée : assez pour vérifier la lecture.
    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut out, mut index) = (vec![], vec![]);
        for (name, body) in files {
            let at = out.len() as u32;
            let size = (body.len() as u32).to_le_bytes();
            let head = |sig: &[u8], extra: &[u8]| [sig, extra, &[20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], &size, &size, &(name.len() as u16).to_le_bytes(), &[0, 0]].concat();
            out.extend(head(b"PK\x03\x04", &[]));
            out.extend(name.as_bytes());
            out.extend(body.as_bytes());
            index.extend(head(b"PK\x01\x02", &[20, 0]));
            index.extend([0; 10]);
            index.extend(at.to_le_bytes());
            index.extend(name.as_bytes());
        }
        let (start, n) = (out.len() as u32, (files.len() as u16).to_le_bytes());
        out.extend(&index);
        out.extend([b"PK\x05\x06\0\0\0\0".as_slice(), &n, &n, &(index.len() as u32).to_le_bytes(), &start.to_le_bytes(), &[0, 0]].concat());
        out
    }

    fn grid(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter().map(|r| r.iter().map(|c| (*c).into()).collect()).collect()
    }

    #[test]
    fn csv_from_french_and_english_software() {
        let want = grid(&[&["Nom", "Prix"], &["Savon; doux", "4,50 €"], &["Dit \"Le Grand\"", "2\nlots"]]);
        let fr = "Nom;Prix\r\n\"Savon; doux\";4,50 €\r\n\"Dit \"\"Le Grand\"\"\";\"2\r\nlots\"\r\n";
        assert_eq!(read(fr.as_bytes(), "csv").unwrap().rows, want);
        assert_eq!(read(format!("\u{FEFF}{fr}").as_bytes(), "CSV").unwrap().rows, want);
        assert_eq!(read(format!("sep=;\r\n{fr}").as_bytes(), "csv").unwrap().rows, want);
        let en = "Nom,Prix\n\"Savon; doux\",\"4,50 €\"\n\"Dit \"\"Le Grand\"\"\",\"2\nlots\"";
        assert_eq!(read(en.as_bytes(), "csv").unwrap().rows, want);
        let mut wide = vec![0xFF, 0xFE];
        wide.extend(fr.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(read(&wide, "csv").unwrap().rows, want);
        assert_eq!(read(b"Pr\xE9nom;\x80\nZo\xEB;3", "csv").unwrap().rows, grid(&[&["Prénom", "€"], &["Zoë", "3"]]));
        assert_eq!(read(b"Nom;Taille\nA;1,5\nB;2,5\nC;3,5", "csv").unwrap().rows[1], ["A", "1,5"]);
        assert_eq!(read("Léa\nTom\n\nZoé\n".as_bytes(), "txt").unwrap().rows, grid(&[&["Léa"], &["Tom"], &["Zoé"]]));
    }

    #[test]
    fn empty_rows_and_columns_are_dropped() {
        assert_eq!(read(b";;\n;Nom;;Ville\n;;;\n;A;;\n", "csv").unwrap().rows, grid(&[&["Nom", "Ville"], &["A", ""]]));
        assert_eq!(read(b" ;\n;", "csv"), Err(Error::Empty));
        assert_eq!(read(b"", "csv"), Err(Error::Empty));
        assert_eq!(read(b"\xD0\xCF\x11\xE0", "xls"), Err(Error::Format));
        assert_eq!(read(b"PK\x03\x04", "numbers"), Err(Error::Format));
    }

    #[test]
    fn long_tables_are_cut_and_it_shows() {
        let t = read("x\n".repeat(MAX_ROWS + 5).as_bytes(), "csv").unwrap();
        assert_eq!((t.rows.len(), t.more), (MAX_ROWS + 1, true));
        assert!(!read("x\n".repeat(MAX_ROWS + 1).as_bytes(), "csv").unwrap().more);
    }

    #[test]
    fn workbook_reads_the_first_visible_sheet_as_displayed() {
        let book = zip(&[
            ("xl/workbook.xml", r#"<?xml version="1.0"?><workbook><workbookPr/><sheets><sheet name="a" state="hidden" r:id="rId1"/><sheet name="b &gt; c" sheetId="2" r:id="rId2"/></sheets></workbook>"#),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="/xl/worksheets/feuille.xml"/></Relationships>"#),
            ("xl/worksheets/sheet1.xml", "<worksheet/>"),
            ("xl/sharedStrings.xml", "<sst><si><t>Nom</t></si><si><r><t xml:space=\"preserve\">Caf\u{E9} </t></r><r><t>&amp; th&#233;</t></r><rPh><t>x</t></rPh></si><si/></sst>"),
            ("xl/styles.xml", r##"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="#,##0.00\ &quot;€&quot;"/></numFmts><cellStyleXfs><xf numFmtId="9"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="14"/></cellXfs></styleSheet>"##),
            ("xl/worksheets/feuille.xml", r#"<x:worksheet><x:cols><x:col min="5" max="5" hidden="1"/></x:cols><x:sheetData>
                <x:row r="2"><x:c r="B2" t="s"><x:v>0</x:v></x:c><x:c r="C2" t="inlineStr"><x:is><x:t>Prix</x:t></x:is></x:c><x:c r="D2" t="str"><x:f>"D"</x:f><x:v>Date</x:v></x:c><x:c r="E2"><x:v>9</x:v></x:c></x:row>
                <x:row r="3" hidden="1"><x:c r="B3"><x:v>1</x:v></x:c></x:row>
                <x:row r="4"><x:c r="B4" t="s"><x:v>1</x:v></x:c><x:c r="C4" s="1"><x:v>1204.5</x:v></x:c><x:c r="D4" s="2"><x:v>46378</x:v></x:c></x:row>
                <x:row r="5"><x:c r="B5"><x:v>3760123456789</x:v></x:c><x:c r="C5" s="1"/><x:c r="D5" t="b"><x:v>1</x:v></x:c></x:row></x:sheetData></x:worksheet>"#),
        ]);
        let rows = read(&book, "xlsx").unwrap().rows;
        assert_eq!(rows, grid(&[&["Nom", "Prix", "Date"], &["Café & thé", "1\u{A0}204,50\u{A0}€", "22/12/2026"], &["3760123456789", "", "VRAI"]]));
    }

    #[test]
    fn numbers_look_like_they_do_in_excel() {
        let s = |v, code| show(v, code, false).replace(NBSP, " ");
        assert_eq!(s(4.5, "0.00"), "4,50");
        assert_eq!(s(0.1 + 0.2, "General"), "0,3");
        assert_eq!(s(1.0 / 3.0, "General"), "0,333333333");
        assert_eq!(s(-12.25, "General"), "-12,25");
        assert_eq!(s(0.0, "General"), "0");
        assert_eq!(s(2.675, "0.00"), "2,68");
        assert_eq!(s(9.999, "0.00"), "10,00");
        assert_eq!(s(0.04, "0.0"), "0,0");
        assert_eq!(s(1234567.891, "#,##0.00\\ \"€\""), "1 234 567,89 €");
        assert_eq!(s(1234.0, "_-* #,##0.00\\ \"€\"_-;\\-* #,##0.00\\ \"€\"_-;_-* \"-\"??\\ \"€\"_-;_-@_-"), "1 234,00 €");
        assert_eq!(s(-1234.0, "_-* #,##0.00\\ \"€\"_-;\\-* #,##0.00\\ \"€\"_-;_-* \"-\"??\\ \"€\"_-;_-@_-"), "-1 234,00 €");
        assert_eq!(s(0.0, "_-* #,##0.00\\ \"€\"_-;\\-* #,##0.00\\ \"€\"_-;_-* \"-\"??\\ \"€\"_-;_-@_-"), "- €");
        assert_eq!(s(12.0, "#,##0.00 [$€-40C]"), "12,00 €");
        assert_eq!(s(12.0, "[$$-409]#,##0.00"), "$12,00");
        assert_eq!(s(-5.0, "#,##0;[Red]-#,##0"), "-5");
        assert_eq!(s(-5.0, "0"), "-5");
        assert_eq!(s(0.125, "0%"), "13%");
        assert_eq!(s(0.2, "0.0%"), "20,0%");
        assert_eq!(s(1000.0, "00000"), "01000");
        assert_eq!(s(612345678.0, "0#\" \"##\" \"##\" \"##\" \"##"), "06 12 34 56 78");
        assert_eq!(s(1.5, "0.##"), "1,5");
        assert_eq!(s(2.0, "0.##"), "2");
        assert_eq!(s(1500000.0, "0.0,,\"M\""), "1,5M");
        assert_eq!(s(250.0, "0\" g\""), "250 g");
        assert_eq!(s(7.0, "\"Lot n° \"General"), "Lot n° 7");
        assert_eq!(s(42.0, "@"), "42");
    }

    #[test]
    fn dates_are_written_in_french() {
        let s = |v, code| show(v, code, false);
        assert_eq!(s(46378.0, "dd/mm/yyyy"), "22/12/2026");
        assert_eq!(s(46378.0, "[$-F800]dddd\\,\\ mmmm\\ dd\\,\\ yyyy"), "mardi 22 décembre 2026");
        assert_eq!(s(46378.0, "[$-40C]d\\ mmmm\\ yyyy;@"), "22 décembre 2026");
        assert_eq!(s(46378.0, "d-mmm-yy"), "22-déc.-26");
        assert_eq!(s(46378.5625, "dd/mm/yy hh:mm"), "22/12/26 13:30");
        assert_eq!(s(0.999999999, "hh:mm:ss"), "00:00:00");
        assert_eq!(s(0.5625, "h:mm AM/PM"), "1:30 PM");
        assert_eq!(s(1.5, "[h]:mm"), "36:00");
        assert_eq!(s(1.0, "dd/mm/yyyy"), "01/01/1900");
        assert_eq!(s(61.0, "dd/mm/yyyy"), "01/03/1900");
        assert_eq!(show(44916.0, "dd/mm/yyyy", true), "22/12/2026");
    }

    #[test]
    fn english_follows_its_own_rules() {
        let s = |tag: &str, v: f64, code: &str| super::show(v, code, false, Locale::choose(tag, None)).replace(NBSP, " ");
        assert_eq!(s("en-GB", 1234567.891, "#,##0.00"), "1,234,567.89");
        assert_eq!(s("en-GB", 1.0 / 3.0, "General"), "0.333333333");
        assert_eq!(s("en-US", 12.0, "[$$-409]#,##0.00"), "$12.00");
        assert_eq!(s("en-GB", 46378.0, "d-mmm-yy"), "22-Dec-26");
        assert_eq!(s("en-GB", 46378.0, "ddd d mmmm"), "Tue 22 December");
        assert_eq!(s("en-GB", 46378.0, "[$-F800]dddd\\,\\ mmmm\\ dd\\,\\ yyyy"), "Tuesday 22 December 2026");
        assert_eq!(s("en-US", 46378.0, "[$-F800]dddd\\,\\ mmmm\\ dd\\,\\ yyyy"), "Tuesday, December 22, 2026");
        assert_eq!(s("en-US", 0.5625, "[$-F400]h:mm:ss\\ AM/PM"), "1:30:00 PM");
        // Un format peut imposer sa langue.
        assert_eq!(s("en-GB", 46378.0, "[$-40C]d\\ mmmm\\ yyyy;@"), "22 décembre 2026");
        assert_eq!(s("fr-FR", 46378.0, "[$-809]d\\ mmmm\\ yyyy;@"), "22 December 2026");
        assert_eq!(s("fr-FR", 46378.0, "[$-en-US]mmmm\\ d\\,\\ yyyy;@"), "December 22, 2026");
        let b = |tag, id, v| s(tag, v, &builtin(id, Locale::choose(tag, None)));
        assert_eq!(b("en-US", "14", 46378.0), "12/22/2026");
        assert_eq!(b("en-GB", "14", 46378.0), "22/12/2026");
        assert_eq!(b("en-US", "44", 4.5), "$4.50");
        assert_eq!(b("en-GB", "7", 1204.5), "£1,204.50");
        assert_eq!(b("nl-NL", "7", 4.5), "€4.50");
        assert_eq!(b("fr-FR", "7", 1204.5), "1 204,50 €");
    }

    #[test]
    fn damaged_files_never_crash() {
        let book = zip(&[("xl/workbook.xml", "<workbook><sheets><sheet r:id='a'/></sheets></workbook>"), ("xl/worksheets/sheet1.xml", "<worksheet><row><c r='ZZZZZZZZZZZZZZZZZ1'><v>1</v></c><c r='A1' t='s'><v>99</v></c></row></worksheet>")]);
        for n in 0..book.len() {
            let _ = read(&book[..n], "xlsx");
        }
        for i in 0..book.len() {
            let mut b = book.clone();
            b[i] ^= 0xFF;
            let _ = read(&b, "xlsx");
        }
        for text in ["é", "sep", "sepé", "sep=", "sep=\n", "aéé\n", "\"", "\"\"\"", "é;\"\n"] {
            let _ = read(text.as_bytes(), "csv");
        }
        for code in ["\"", "[", "[$", "\\", "_", ";", ";;;;", "0.", ".", "0,", "%", "mmmmmm", "[h", "[$-", "[$-é]d", "[$-FFFFFFFFFFF]d", "0.0.0", "?/?", "0.00E+00", "é"] {
            for v in [0.0, -1.0, 1e300, -1e300, 1e-300, f64::NAN, f64::INFINITY] {
                let _ = show(v, code, false);
            }
        }
    }
}
