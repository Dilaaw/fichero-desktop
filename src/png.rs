//! Encodage minimal : PNG en niveaux de gris et PDF composé d'images.

use std::io::Write;

use flate2::{Compression, Crc, write::ZlibEncoder};

pub(crate) fn zlib(data: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(data).and_then(|_| z.finish()).expect("écriture en mémoire")
}

pub fn gray(pixels: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut lines = Vec::with_capacity((w + 1) * h);
    for row in pixels.chunks_exact(w) {
        lines.push(0);
        lines.extend(row);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        let mut crc = Crc::new();
        crc.update(kind);
        crc.update(data);
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(data);
        out.extend(crc.sum().to_be_bytes());
    };
    let mut head = Vec::from((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, 0, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &zlib(&lines));
    chunk(b"IEND", &[]);
    out
}

/// PDF construit page par page, chaque page étant une image en niveaux de gris.
#[derive(Default)]
pub struct Pdf {
    body: Vec<u8>,
    offsets: Vec<usize>,
    pages: usize,
}

impl Pdf {
    fn object(&mut self, content: &[u8]) {
        if self.body.is_empty() {
            self.body.extend(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
        }
        // Les objets 1 et 2 (catalogue et liste des pages) sont écrits à la fin.
        self.offsets.push(self.body.len());
        let n = self.offsets.len() + 2;
        writeln!(self.body, "{n} 0 obj").unwrap();
        self.body.extend(content);
        self.body.extend(b"\nendobj\n");
    }

    pub fn page(&mut self, pixels: &[u8], w: usize, h: usize, width_mm: f64) {
        let (pw, ph) = (width_mm * 72.0 / 25.4, width_mm * 72.0 / 25.4 * h as f64 / w as f64);
        let first = 3 + self.pages * 3;
        let stream = |dict: String, data: &[u8]| {
            let mut o = format!("<<{dict}/Length {}>>\nstream\n", data.len()).into_bytes();
            o.extend(data);
            o.extend(b"\nendstream");
            o
        };
        self.object(
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 {pw:.2} {ph:.2}]/Contents {} 0 R/Resources<</XObject<</I {} 0 R>>>>>>",
                first + 1,
                first + 2
            )
            .as_bytes(),
        );
        self.object(&stream(String::new(), format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /I Do Q").as_bytes()));
        self.object(&stream(
            format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/ColorSpace/DeviceGray/BitsPerComponent 8/Filter/FlateDecode"),
            &zlib(pixels),
        ));
        self.pages += 1;
    }

    pub fn finish(mut self) -> Vec<u8> {
        let kids: String = (0..self.pages).map(|i| format!("{} 0 R ", 3 + i * 3)).collect();
        let catalog = self.body.len();
        self.body.extend(b"1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n");
        let list = self.body.len();
        write!(self.body, "2 0 obj\n<</Type/Pages/Count {}/Kids[{kids}]>>\nendobj\n", self.pages).unwrap();
        let xref = self.body.len();
        write!(self.body, "xref\n0 {}\n0000000000 65535 f \n", self.offsets.len() + 3).unwrap();
        for at in [catalog, list].iter().chain(&self.offsets) {
            writeln!(self.body, "{at:010} 00000 n ").unwrap();
        }
        write!(self.body, "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n", self.offsets.len() + 3).unwrap();
        self.body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_pdf_reads_back_with_its_pages() {
        let mut pdf = Pdf::default();
        let pixels: Vec<u8> = (0..210 * 297).map(|i| (i % 256) as u8).collect();
        pdf.page(&pixels, 210, 297, 210.0);
        pdf.page(&pixels, 210, 297, 210.0);
        let pages = crate::import::pdf(&pdf.finish()).expect("PDF lisible par macOS");
        assert_eq!(pages.len(), 2);
        assert!((pages[0].width_mm - 210.0).abs() < 0.1 && (pages[0].height_mm - 297.0).abs() < 0.1);
        assert_eq!(pages[0].png[16..24], [0, 0, 6, 144, 0, 0, 9, 72], "1680 × 2376 points");
    }

    #[test]
    fn plain_text_is_laid_out_on_several_pages() {
        let text = "Une ligne de texte.\n".repeat(200);
        let count = |size| {
            let pages = crate::import::text_document(text.as_bytes(), size).unwrap();
            assert!(pages.iter().all(|p| (p.width_mm - size.0).abs() < 0.1 && (size.1 == 0.0 || (p.height_mm - size.1).abs() < 0.1)));
            pages.len()
        };
        assert!(count((210.0, 297.0)) > 1);
        assert!(count((148.0, 210.0)) > count((210.0, 297.0)));
        assert!(count((58.0, 40.0)) > 10);
    }

    #[test]
    fn text_on_a_roll_stops_after_the_last_line() {
        let long = |lines: usize| {
            let pages = crate::import::text_document("Une ligne.\n".repeat(lines).as_bytes(), (58.0, 0.0)).unwrap();
            assert_eq!(pages.len(), 1);
            pages[0].height_mm
        };
        assert!(long(2) < 30.0, "{}", long(2));
        assert!(long(40) > 5.0 * long(2));
    }

    #[test]
    fn garbage_is_refused() {
        assert!(crate::import::pdf(b"pas un pdf").is_err());
    }
}
