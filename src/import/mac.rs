//! PDF et documents, avec CoreGraphics et CoreText.

use std::ptr;

use objc2::AnyThread;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSAttributedStringDocumentFormats;
use objc2_core_foundation::{CFAttributedString, CFData, CFRange, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_core_text::CTFramesetter;
use objc2_foundation::{NSAttributedString, NSData, NSDictionary};

use super::{Error, LONGEST, MAX_SIDE, MM, SCALE, Sheet};
use crate::png;

/// Dessine une page sur fond blanc et la renvoie en niveaux de gris.
fn draw(size: CGSize, paint: impl FnOnce(&CGContext)) -> Option<Sheet> {
    let (w, h) = ((size.width * SCALE).round(), (size.height * SCALE).round());
    if !(1.0..=MAX_SIDE).contains(&w) || !(1.0..=MAX_SIDE).contains(&h) {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    let mut pixels = vec![255u8; w * h];
    {
        let gray = CGColorSpace::new_device_gray()?;
        // SAFETY: `pixels` fait exactement w × h octets et survit au contexte.
        let ctx = unsafe {
            CGBitmapContextCreate(pixels.as_mut_ptr().cast(), w, h, 8, w, Some(&gray), CGImageAlphaInfo::None.0)
        }?;
        CGContext::set_interpolation_quality(Some(&ctx), CGInterpolationQuality::High);
        CGContext::scale_ctm(Some(&ctx), w as f64 / size.width, h as f64 / size.height);
        paint(&ctx);
    }
    Some(Sheet {
        png: png::gray(&pixels, w, h),
        width_mm: size.width * 25.4 / 72.0,
        height_mm: size.height * 25.4 / 72.0,
    })
}

pub fn pdf(bytes: &[u8]) -> Result<Vec<Sheet>, Error> {
    let count = {
        let doc = open(bytes)?;
        CGPDFDocument::number_of_pages(Some(&doc))
    };
    if count == 0 {
        return Err(Error::Unreadable);
    }
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(4)).min(count);
    let mut pages: Vec<(usize, Sheet)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..workers)
            .map(|k| {
                s.spawn(move || {
                    let Ok(doc) = open(bytes) else { return vec![] };
                    (1 + k..=count).step_by(workers).filter_map(|n| Some((n, pdf_page(&doc, n)?))).collect()
                })
            })
            .collect();
        threads.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    });
    pages.sort_by_key(|p| p.0);
    if pages.is_empty() { Err(Error::Unreadable) } else { Ok(pages.into_iter().map(|p| p.1).collect()) }
}

fn open(bytes: &[u8]) -> Result<objc2_core_foundation::CFRetained<CGPDFDocument>, Error> {
    let data = CFData::from_bytes(bytes);
    let provider = CGDataProvider::with_cf_data(Some(&data)).ok_or(Error::Unreadable)?;
    let doc = CGPDFDocument::with_provider(Some(&provider)).ok_or(Error::Unreadable)?;
    if CGPDFDocument::is_unlocked(Some(&doc)) { Ok(doc) } else { Err(Error::Locked) }
}

fn pdf_page(doc: &CGPDFDocument, n: usize) -> Option<Sheet> {
    let page = CGPDFDocument::page(Some(doc), n)?;
    let crop = CGPDFPage::box_rect(Some(&page), CGPDFBox::CropBox);
    let turned = CGPDFPage::rotation_angle(Some(&page)) % 180 != 0;
    let size = if turned { CGSize::new(crop.size.height, crop.size.width) } else { crop.size };
    draw(size, |ctx| {
        let fit = CGPDFPage::drawing_transform(Some(&page), CGPDFBox::CropBox, CGRect::new(CGPoint::ZERO, size), 0, true);
        CGContext::concat_ctm(Some(ctx), fit);
        CGContext::draw_pdf_page(Some(ctx), Some(&page));
    })
}

/// Word, RTF, OpenDocument ou texte : macOS lit le format, CoreText met en page sur le papier
/// choisi, en millimètres. Une hauteur nulle suit la longueur du texte.
pub fn text_document(bytes: &[u8], (w, h): (f64, f64)) -> Result<Vec<Sheet>, Error> {
    let options = NSDictionary::<_, AnyObject>::new();
    let text = unsafe {
        NSAttributedString::initWithData_options_documentAttributes_error(
            NSAttributedString::alloc(),
            &NSData::with_bytes(bytes),
            &options,
            None,
        )
    }
    .map_err(|_| Error::Unreadable)?;
    // SAFETY: NSAttributedString et CFAttributedString sont le même objet (« toll-free bridged »).
    let cf: &CFAttributedString = unsafe { &*(&*text as *const NSAttributedString).cast() };
    let setter = unsafe { CTFramesetter::with_attributed_string(cf) };
    let margin = (w / 11.7).min(18.0) * MM;
    let (total, mut at, mut sheets) = (text.length() as isize, 0, Vec::new());
    while at < total {
        let rest = CFRange { location: at, length: 0 };
        let width = w * MM - 2.0 * margin;
        let height = if h > 0.0 {
            h * MM - 2.0 * margin
        } else {
            let most = CGSize::new(width, LONGEST * MM - 2.0 * margin);
            unsafe { setter.suggest_frame_size_with_constraints(rest, None, most, ptr::null_mut()) }.height.ceil() + 1.0
        };
        let path = unsafe { CGPath::with_rect(CGRect::new(CGPoint::new(margin, margin), CGSize::new(width, height)), ptr::null()) };
        let page = CGSize::new(w * MM, height + 2.0 * margin);
        let frame = unsafe { setter.frame(rest, &path, None) };
        let shown = unsafe { frame.visible_string_range() }.length;
        if shown <= 0 {
            break;
        }
        sheets.push(draw(page, |ctx| unsafe { frame.draw(ctx) }).ok_or(Error::Unreadable)?);
        at += shown;
    }
    if sheets.is_empty() { Err(Error::Unreadable) } else { Ok(sheets) }
}

/// WebKit affiche tous les formats acceptés, HEIC et TIFF compris.
pub fn image(_: &[u8]) -> Option<Vec<u8>> {
    None
}

/// Polices installées.
pub fn fonts() -> Vec<String> {
    use objc2_core_foundation::{CFArray, CFString};
    let list = unsafe { objc2_core_text::CTFontManagerCopyAvailableFontFamilyNames() };
    // SAFETY: la documentation garantit un tableau de CFString.
    let list: &CFArray<CFString> = unsafe { &*(&*list as *const CFArray).cast() };
    let mut names: Vec<String> = list.iter().map(|n| n.to_string()).filter(|n| !n.starts_with('.')).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}
