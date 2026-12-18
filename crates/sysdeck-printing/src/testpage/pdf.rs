//! A one-page PDF written by hand: no font file, no image, no third-party content. Text is
//! only ever written as a PDF *string* with the standard Helvetica fonts: printable ASCII and
//! Latin-1 (`WinAnsiEncoding`), anything else becomes `?`, and `\`, `(` and `)` are escaped,
//! so a value from a printer cannot close the string or add an operator.

/// A value is cut to this many characters, with an ellipsis.
pub const MAX_VALUE: usize = 90;
/// There is one page: lines past this are cut, never a second page and never a smaller font.
pub const MAX_LINES: usize = 60;

const PAGE_WIDTH: f32 = 595.0;
const PAGE_HEIGHT: f32 = 842.0;
const MARGIN: f32 = 36.0;
/// One tick of the rulers every 10 mm.
const TICK: f32 = 28.35;
const LEFT: f32 = 52.0;
const FIRST_LINE: f32 = 740.0;
const LINE: f32 = 11.5;

/// What the page says: a title and `label: value` lines.
pub struct Page {
    pub title: String,
    pub lines: Vec<(String, String)>,
}

/// The bytes of `text` in `WinAnsiEncoding` as a PDF string body, cut to `most` characters.
fn string(text: &str, most: usize) -> Vec<u8> {
    let mut chars = text.chars();
    let mut kept: Vec<char> = chars.by_ref().take(most).collect();
    if chars.next().is_some() {
        kept.pop();
        kept.push('\u{2026}');
    }
    let mut bytes = Vec::new();
    for c in kept {
        match c {
            '\\' | '(' | ')' => bytes.extend([b'\\', c as u8]),
            ' '..='~' => bytes.push(c as u8),
            '\u{2026}' => bytes.extend(b"\\205"),
            '\u{a0}'..='\u{ff}' => bytes.extend(format!("\\{:03o}", c as u32).bytes()),
            _ => bytes.push(b'?'),
        }
    }
    bytes
}

fn show(content: &mut Vec<u8>, font: &str, size: f32, at: (f32, f32), text: &[u8]) {
    content.extend(format!("BT /{font} {size} Tf {} {} Td (", at.0, at.1).bytes());
    content.extend(text);
    content.extend(b") Tj ET\n");
}

fn content(page: &Page) -> Vec<u8> {
    let mut out = Vec::new();
    let (width, height) = (PAGE_WIDTH - 2.0 * MARGIN, PAGE_HEIGHT - 2.0 * MARGIN);
    out.extend(format!("0.5 w {MARGIN} {MARGIN} {width} {height} re S\n").bytes());
    // The rulers: a tick every 10 mm along the bottom and the left edge of the box.
    let mut at = MARGIN;
    while at < PAGE_WIDTH - MARGIN {
        out.extend(format!("{at} {MARGIN} m {at} {} l S\n", MARGIN + 6.0).bytes());
        at += TICK;
    }
    at = MARGIN;
    while at < PAGE_HEIGHT - MARGIN {
        out.extend(format!("{MARGIN} {at} m {} {at} l S\n", MARGIN + 6.0).bytes());
        at += TICK;
    }
    // Nothing is drawn outside the box, however long a value is.
    out.extend(format!("q {MARGIN} {MARGIN} {width} {height} re W n\n").bytes());
    show(
        &mut out,
        "F2",
        16.0,
        (LEFT, 790.0),
        &string(&page.title, MAX_VALUE),
    );
    for (place, (label, value)) in page.lines.iter().take(MAX_LINES).enumerate() {
        let mut text = string(label, MAX_VALUE);
        text.extend(b": ");
        text.extend(string(value, MAX_VALUE));
        let y = FIRST_LINE - LINE * place as f32;
        show(&mut out, "F1", 8.0, (LEFT, y), &text);
    }
    out.extend(b"Q\n");
    out
}

/// The whole file: header, five objects, the table of offsets and the trailer.
pub fn render(page: &Page) -> Vec<u8> {
    let content = content(page);
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend(&content);
    stream.extend(b"endstream");
    let bodies: [Vec<u8>; 6] = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH} {PAGE_HEIGHT}] \
             /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>"
        )
        .into_bytes(),
        stream,
        font("Helvetica"),
        font("Helvetica-Bold"),
    ];
    let mut file = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (number, body) in bodies.iter().enumerate() {
        offsets.push(file.len());
        file.extend(format!("{} 0 obj\n", number + 1).bytes());
        file.extend(body);
        file.extend(b"\nendobj\n");
    }
    let table = file.len();
    file.extend(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).bytes());
    for offset in offsets {
        file.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    file.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n",
            bodies.len() + 1
        )
        .bytes(),
    );
    file
}

fn font(name: &str) -> Vec<u8> {
    format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>")
        .into_bytes()
}

#[cfg(test)]
mod structure_tests;
#[cfg(test)]
mod tests;
