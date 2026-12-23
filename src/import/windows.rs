//! PDF, texte et images, avec les outils de Windows.

use std::mem::size_of;

use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Graphics::Imaging::*;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::UI::Color;
use windows::Win32::Foundation::{ERROR_WRONG_PASSWORD, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::core::{Result as Win, w};

use super::{Error, LONGEST, MAX_SIDE, MM, SCALE, Sheet};
use crate::png;

fn stream(bytes: &[u8]) -> Win<InMemoryRandomAccessStream> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    Ok(stream)
}

/// Lit une image, quel que soit son format, en niveaux de gris.
fn gray(stream: &InMemoryRandomAccessStream) -> Win<Vec<u8>> {
    let image = BitmapDecoder::CreateAsync(stream)?.join()?;
    let pixels = image
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &BitmapTransform::new()?,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    // La transparence laisse voir le papier.
    let lines: Vec<u8> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[b, g, r, a]| {
            let ink = (*r as u32 * 299 + *g as u32 * 587 + *b as u32 * 114) / 1000;
            (ink + 255 - *a as u32).min(255) as u8
        })
        .collect();
    Ok(png::gray(&lines, image.OrientedPixelWidth()? as usize, image.OrientedPixelHeight()? as usize))
}

pub fn pdf(bytes: &[u8]) -> Result<Vec<Sheet>, Error> {
    let source = stream(bytes).map_err(|_| Error::Unreadable)?;
    let doc = PdfDocument::LoadFromStreamAsync(&source).and_then(|d| d.join()).map_err(|e| {
        if e.code() == ERROR_WRONG_PASSWORD.to_hresult() { Error::Locked } else { Error::Unreadable }
    })?;
    let pages: Vec<Sheet> = (0..doc.PageCount().unwrap_or(0)).filter_map(|n| pdf_page(&doc, n).ok().flatten()).collect();
    if pages.is_empty() { Err(Error::Unreadable) } else { Ok(pages) }
}

fn pdf_page(doc: &PdfDocument, n: u32) -> Win<Option<Sheet>> {
    let page = doc.GetPage(n)?;
    // Windows compte en 96es de pouce.
    let size = page.Size()?;
    let (w, h) = (size.Width as f64 * 0.75, size.Height as f64 * 0.75);
    let (wide, high) = ((w * SCALE).round(), (h * SCALE).round());
    if !(1.0..=MAX_SIDE).contains(&wide) || !(1.0..=MAX_SIDE).contains(&high) {
        return Ok(None);
    }
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(wide as u32)?;
    options.SetDestinationHeight(high as u32)?;
    options.SetBackgroundColor(Color { A: 255, R: 255, G: 255, B: 255 })?;
    options.SetIsIgnoringHighContrast(true)?;
    options.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;
    let out = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&out, &options)?.join()?;
    out.Seek(0)?;
    Ok(Some(Sheet { png: gray(&out)?, width_mm: w / MM, height_mm: h / MM }))
}

/// Une image que le navigateur intégré n'affiche pas : TIFF, ou HEIC si Windows sait le lire.
pub fn image(bytes: &[u8]) -> Option<Vec<u8>> {
    let tiff = matches!(bytes, [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..]);
    let heic = bytes.get(4..8) == Some(b"ftyp") && bytes.get(8..11) != Some(b"avi");
    (tiff || heic).then(|| gray(&stream(bytes).ok()?).ok()).flatten()
}

/// Feuille de dessin en mémoire, une surface GDI de quatre octets par point.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    font: HFONT,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: les objets créés ici ne sont libérés que par `Drop`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let size = -(12.0 * SCALE).round() as i32;
            let font = CreateFontW(
                size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Arial"),
            );
            SelectObject(dc, bitmap.into());
            SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            Some(Self { dc, bitmap, font, bits: bits.cast(), w, h })
        }
    }

    /// Écrit ce qui tient dans le cadre. Renvoie le nombre de caractères placés et la hauteur occupée.
    fn write(&self, text: &[u16], mut frame: RECT, measure: bool) -> (usize, i32) {
        // Une page n'en contient jamais autant : inutile de mettre en page tout le reste.
        let mut text = text[..text.len().min(40_000)].to_vec();
        let mut params = DRAWTEXTPARAMS { cbSize: size_of::<DRAWTEXTPARAMS>() as u32, ..Default::default() };
        let count = &raw mut params;
        let mut format = DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX | DT_EXPANDTABS;
        if measure {
            format |= DT_CALCRECT;
        }
        // SAFETY: `text` et `params` vivent jusqu'à la fin de l'appel.
        unsafe {
            let high = DrawTextExW(self.dc, &mut text, &mut frame, format, Some(count.cast_const()));
            ((*count).uiLengthDrawn as usize, high)
        }
    }

    fn clear(&self) {
        // SAFETY: la surface fait exactement `w` × `h` points.
        let _ = unsafe { PatBlt(self.dc, 0, 0, self.w, self.h, WHITENESS) };
    }

    fn gray(&self) -> Vec<u8> {
        // SAFETY: GDI a fini d'écrire, et la surface fait `w` × `h` × 4 octets.
        let pixels = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize)
        };
        pixels.as_chunks::<4>().0.iter().map(|p| p[1]).collect()
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: ces objets appartiennent à cette surface.
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteObject(self.font.into());
        }
    }
}

/// Texte brut, mis en page sur le papier choisi, en millimètres. Une hauteur nulle suit la longueur
/// du texte. Windows ne sait pas lire Word, RTF ni OpenDocument sans leurs logiciels.
pub fn text_document(bytes: &[u8], (w, h): (f64, f64)) -> Result<Vec<Sheet>, Error> {
    if [&b"PK"[..], b"{\\rtf", b"\xD0\xCF\x11\xE0"].iter().any(|start| bytes.starts_with(start)) {
        return Err(Error::Word);
    }
    let text: Vec<u16> = crate::table::decode(bytes).replace("\r\n", "\n").encode_utf16().collect();
    let dots = |mm: f64| (mm * MM * SCALE).round() as i32;
    let margin = dots((w / 11.7).min(18.0));
    let wide = dots(w);
    let page = |high: i32| {
        let fits = (1.0..=MAX_SIDE).contains(&(wide as f64)) && (1.0..=MAX_SIDE).contains(&(high as f64));
        fits.then(|| Canvas::new(wide, high)).flatten().ok_or(Error::Unreadable)
    };
    let frame = |high: i32| RECT { left: margin, top: margin, right: wide - margin, bottom: high - margin };
    let (mut at, mut sheets) = (0, Vec::new());
    let mut canvas = page(if h > 0.0 { dots(h) } else { 2 * margin + 1 })?;
    while at < text.len() {
        if h <= 0.0 {
            let (_, needed) = canvas.write(&text[at..], frame(dots(LONGEST)), true);
            canvas = page((needed + 2 * margin + 1).min(dots(LONGEST)))?;
        }
        canvas.clear();
        let (shown, _) = canvas.write(&text[at..], frame(canvas.h), false);
        if shown == 0 {
            break;
        }
        at += shown;
        sheets.push(Sheet {
            png: png::gray(&canvas.gray(), canvas.w as usize, canvas.h as usize),
            width_mm: w,
            height_mm: canvas.h as f64 / SCALE / MM,
        });
    }
    if sheets.is_empty() { Err(Error::Unreadable) } else { Ok(sheets) }
}

/// Polices installées.
pub fn fonts() -> Vec<String> {
    unsafe extern "system" fn add(font: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, names: LPARAM) -> i32 {
        // SAFETY: Windows passe une police valide et notre propre liste.
        let (font, names) = unsafe { (&*font, &mut *(names.0 as *mut Vec<String>)) };
        let end = font.lfFaceName.iter().position(|c| *c == 0).unwrap_or(font.lfFaceName.len());
        let name = String::from_utf16_lossy(&font.lfFaceName[..end]);
        // Les noms en « @ » sont les variantes verticales des polices asiatiques.
        if !name.is_empty() && !name.starts_with('@') {
            names.push(name);
        }
        1
    }
    let mut names: Vec<String> = vec![];
    // SAFETY: `names` vit plus longtemps que l'énumération.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let all = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
        EnumFontFamiliesExW(dc, &all, Some(add), LPARAM(&raw mut names as isize), 0);
        let _ = DeleteDC(dc);
    }
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}
