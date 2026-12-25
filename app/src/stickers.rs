//! Sheets of stickers: a Data Matrix code with the battery's number, the number, and a plus for the way it goes on. As a PDF in
//! real size, so that any printer can do it.
//!
//! Dots of 0.6 mm were read by a phone in the first test, through clear tape and from a distance that shows the whole
//! charger; 0.5 mm were not.
use datamatrix::{DataMatrix, SymbolList};
use std::path::PathBuf;

const POINTS: f64 = 72.0 / 25.4;
const MARGIN: f64 = 12.0;
const GAP: f64 = 2.0;
/// White around the code, in dots.
const QUIET: f64 = 1.5;
/// Room for the ruler and the notes at the bottom.
const FOOT: f64 = 24.0;
const RULER: f64 = 100.0;

/// On the sheet, and in the window. The poles of a 9 V block are both at the same end, and in the charger that is the end where
/// round batteries have their minus.
pub const HOW: [&str; 4] = [
    "Print at 100 % (\"actual size\"), without \"fit to page\".",
    "Stick it on the side that faces up in the charger: the camera has to see it.",
    "Round batteries can be turned. The + points to the plus pole.",
    "9 V blocks can't: put the block in first and look which side is up. The + points away from its contacts.",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paper {
    A4,
    Letter,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Sheet {
    pub first: i64,
    pub count: i64,
    /// Bigger ones for a bad camera or a far charger.
    pub big: bool,
    pub paper: Paper,
    /// Rows at the top that were cut out before.
    pub used: i64,
}

impl Sheet {
    fn dot(&self) -> f64 {
        if self.big { 0.7 } else { 0.6 }
    }
    /// Width and height of a sticker in mm. The number needs the same room whatever it is.
    pub fn size(&self) -> (f64, f64) {
        let code = (10.0 + 2.0 * QUIET) * self.dot();
        (code + 10.7, code)
    }
    fn page(&self) -> (f64, f64) {
        match self.paper {
            Paper::A4 => (210.0, 297.0),
            Paper::Letter => (215.9, 279.4),
        }
    }
    /// Columns and rows on a page.
    pub fn grid(&self) -> (i64, i64) {
        let ((pw, ph), (w, h)) = (self.page(), self.size());
        let fit = |room: f64, one: f64| ((room - 2.0 * MARGIN + GAP) / (one + GAP)).floor() as i64;
        (fit(pw, w), fit(ph - FOOT, h))
    }

    pub fn pdf(&self) -> Result<Vec<u8>, String> {
        let ((pw, ph), (w, h), (columns, rows)) = (self.page(), self.size(), self.grid());
        let mut pages: Vec<String> = Vec::new();
        for i in 0..self.count {
            let place = i + self.used.clamp(0, rows - 1) * columns;
            let (page, row, column) = (place / (columns * rows), place / columns % rows, place % columns);
            if pages.len() as i64 <= page {
                pages.push(self.ruler());
            }
            let (x, y) = (MARGIN + column as f64 * (w + GAP), ph - MARGIN - h - row as f64 * (h + GAP));
            self.sticker(pages.last_mut().expect("just made"), x, y, self.first + i)?;
        }
        Ok(write(&pages, pw, ph))
    }

    fn ruler(&self) -> String {
        let y = MARGIN;
        let line = |x1: f64, y1: f64, x2: f64, y2: f64| {
            format!("{:.3} {:.3} m {:.3} {:.3} l S\n", x1 * POINTS, y1 * POINTS, x2 * POINTS, y2 * POINTS)
        };
        let mut out = String::from("0 G 0.6 w\n");
        out += &(line(MARGIN, y, MARGIN + RULER, y)
            + &line(MARGIN, y - 1.5, MARGIN, y + 1.5)
            + &line(MARGIN + RULER, y - 1.5, MARGIN + RULER, y + 1.5));
        out += &text(MARGIN + RULER + 3.0, y - 1.0, 9.0, "This line must be 100 mm long.");
        for (i, l) in HOW.iter().enumerate() {
            out += &text(MARGIN, y + 4.0 + 4.2 * (HOW.len() - 1 - i) as f64, 9.0, l);
        }
        out
    }

    fn sticker(&self, out: &mut String, x: f64, y: f64, number: i64) -> Result<(), String> {
        let code = DataMatrix::encode_str(&number.to_string(), SymbolList::default().enforce_square()).map_err(|e| format!("{e:?}"))?;
        let map = code.bitmap();
        let (w, h) = self.size();
        let dot = self.dot();
        if map.width() != 10 {
            return Err(format!("{number} is too long for a sticker"));
        }
        // where to cut
        *out +=
            &format!("0.65 G 0.3 w [2 2] 0 d {:.3} {:.3} {:.3} {:.3} re S [] 0 d 0 g\n", x * POINTS, y * POINTS, w * POINTS, h * POINTS);
        for (column, row) in map.pixels() {
            // a hair larger, so that no white lines show between the dots
            let (px, py) = (x + (QUIET + column as f64) * dot - 0.005, y + h - (QUIET + row as f64 + 1.0) * dot - 0.005);
            *out += &format!("{:.3} {:.3} {:.3} {:.3} re\n", px * POINTS, py * POINTS, (dot + 0.01) * POINTS, (dot + 0.01) * POINTS);
        }
        *out += "f\n";
        *out += &text(x + h + 0.2, y + h / 2.0 - 1.05, 8.5, &number.to_string());
        // towards the plus pole
        *out += &text(x + w - 3.0, y + h / 2.0 - 1.3, 12.0, "+");
        Ok(())
    }
}

fn text(x: f64, y: f64, size: f64, s: &str) -> String {
    let s = s.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
    format!("BT /F {size} Tf {:.3} {:.3} Td ({s}) Tj ET\n", x * POINTS, y * POINTS)
}

fn write(pages: &[String], w: f64, h: f64) -> Vec<u8> {
    let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R /ViewerPreferences << /PrintScaling /None >> >>".to_string()];
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()));
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into());
    for (i, p) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Resources << /Font << /F 3 0 R >> >> /Contents {} 0 R >>",
            w * POINTS,
            h * POINTS,
            5 + 2 * i
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{p}\nendstream", p.len() + 1));
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut at = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        at.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let start = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).bytes());
    at.iter().for_each(|a| out.extend(format!("{a:010} 00000 n \n").bytes()));
    out.extend(format!("trailer << /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", at.len() + 1).bytes());
    out
}

/// Saves the sheet in the downloads and opens it: every PDF viewer can print.
pub fn open(sheet: &Sheet) -> Result<PathBuf, String> {
    let dirs = directories::UserDirs::new().ok_or("no home folder")?;
    let folder = dirs.download_dir().unwrap_or(dirs.home_dir());
    let last = sheet.first + sheet.count - 1;
    let name =
        if sheet.count == 1 { format!("battery-sticker-{last}.pdf") } else { format!("battery-stickers-{}-{last}.pdf", sheet.first) };
    let file = folder.join(name);
    std::fs::write(&file, sheet.pdf()?).map_err(|e| format!("{}: {e}", file.display()))?;
    crate::service::show(&file).map_err(|e| format!("saved as {}, but it can't be opened: {e}", file.display()))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheets() {
        let mut s = Sheet { first: 1, count: 1, big: false, paper: Paper::A4, used: 0 };
        let (columns, rows) = s.grid();
        assert!(columns >= 8 && rows >= 24, "{columns} x {rows}");
        s.count = columns * rows;
        let count = |s: &Sheet| String::from_utf8(s.pdf().unwrap()).unwrap().matches("/Type /Page ").count();
        assert_eq!(count(&s), 1);
        s.used = 1;
        assert_eq!(count(&s), 2);
        // every number the app reads fits, and nothing longer
        for n in [1, 42, 4602, 9999] {
            assert!(Sheet { first: n, count: 1, big: true, paper: Paper::Letter, used: 0 }.pdf().is_ok());
        }
        assert!(Sheet { first: 1_234_567, count: 1, ..s }.pdf().is_err());
        if let Ok(dir) = std::env::var("SHOTS") {
            let s = Sheet { first: 4600, count: 60, big: false, paper: Paper::A4, used: 2 };
            std::fs::write(format!("{dir}/stickers.pdf"), s.pdf().unwrap()).unwrap();
        }
    }
}
