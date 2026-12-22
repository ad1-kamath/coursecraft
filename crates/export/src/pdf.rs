//! Hand-written PDF 1.4 writer for the review pages.
//!
//! One A4 landscape page per [`ReviewPage`]: the heading, the slide picture as
//! a JPEG, the speaker notes and the slide's text. Text that does not fit
//! continues on a page headed `"{heading} (continued)"`. Lines WinAnsi can
//! write are set in Helvetica exactly as before; a line in any other script
//! is drawn with the course's text renderer as a greyscale picture carrying
//! its words as actual text, so no font program is embedded.

use std::sync::Arc;

use coursecraft_course::Course;
use coursecraft_render::{
    MediaSource, SystemFontProvider, TextLinePicture, TextLineRasterizer, WrappedTextLine,
};

use crate::pages::{ExportError, ReviewOptions, ReviewPage, review_pages};

/// A4 landscape, in points.
const PAGE_WIDTH: f32 = 842.0;
const PAGE_HEIGHT: f32 = 595.0;
/// Margin on every side, in points.
const MARGIN: f32 = 36.0;
/// Width available to text and pictures.
const CONTENT_WIDTH: f32 = PAGE_WIDTH - 2.0 * MARGIN;
/// The tallest slide picture, so a portrait slide leaves room for its heading
/// and the page margin. A 16:9 picture at full width is about 433 pt tall.
const MAX_IMAGE_HEIGHT: f32 = 440.0;
const HEADING_SIZE: f32 = 16.0;
/// Most wrapped lines a non-Latin heading may occupy, keeping total heading
/// height bounded so the slide picture and continuation body fit on the page.
const MAX_HEADING_LINES: usize = 2;
const NOTES_SIZE: f32 = 10.0;
const NOTES_LEADING: f32 = 12.0;
const TEXT_SIZE: f32 = 9.0;
const TEXT_LEADING: f32 = 11.0;
/// Most rasterised text lines in one document: a bound so a hostile or
/// enormous text cannot mint thousands of pictures. Lines past the bound
/// fall back to WinAnsi, as they did before.
const MAX_TEXT_PICTURES: usize = 2000;
/// Most pixels in one rasterised text line.
const MAX_TEXT_PICTURE_PIXELS: usize = 600_000;

/// Helvetica advance widths for ASCII 0x20..=0x7E, in 1/1000 em.
const HELVETICA_WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// CP1252 characters that are not Latin-1, and their WinAnsi bytes.
const CP1252_SPECIALS: &[(char, u8)] = &[
    ('\u{20AC}', 0x80),
    ('\u{201A}', 0x82),
    ('\u{0192}', 0x83),
    ('\u{201E}', 0x84),
    ('\u{2026}', 0x85),
    ('\u{2020}', 0x86),
    ('\u{2021}', 0x87),
    ('\u{02C6}', 0x88),
    ('\u{2030}', 0x89),
    ('\u{0160}', 0x8A),
    ('\u{2039}', 0x8B),
    ('\u{0152}', 0x8C),
    ('\u{017D}', 0x8E),
    ('\u{2018}', 0x91),
    ('\u{2019}', 0x92),
    ('\u{201C}', 0x93),
    ('\u{201D}', 0x94),
    ('\u{2022}', 0x95),
    ('\u{2013}', 0x96),
    ('\u{2014}', 0x97),
    ('\u{02DC}', 0x98),
    ('\u{2122}', 0x99),
    ('\u{0161}', 0x9A),
    ('\u{203A}', 0x9B),
    ('\u{0153}', 0x9C),
    ('\u{017E}', 0x9E),
    ('\u{0178}', 0x9F),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Font {
    Bold,
    Regular,
}

struct Line {
    font: Font,
    size: f32,
    x: f32,
    baseline: f32,
    bytes: Vec<u8>,
}

/// A text line drawn as a greyscale picture because WinAnsi cannot carry it.
struct TextPicture {
    picture: TextLinePicture,
    obj: usize,
}

/// Where one [`TextPicture`] sits on its page, and the words it stands for.
struct TextPlacement {
    picture: usize,
    x: f32,
    bottom: f32,
    width: f32,
    height: f32,
    actual: String,
}

struct PdfPage {
    /// The review page's heading without any continuation suffix.
    base: String,
    /// Index into the review page list for the picture, if this page has one.
    image: Option<usize>,
    image_rect: Option<(f32, f32, f32, f32)>,
    lines: Vec<Line>,
    text_pictures: Vec<TextPicture>,
    placements: Vec<TextPlacement>,
    image_obj: usize,
    page_obj: usize,
    content_obj: usize,
}

impl PdfPage {
    fn new(base: &str) -> Self {
        Self {
            base: base.to_owned(),
            image: None,
            image_rect: None,
            lines: Vec::new(),
            text_pictures: Vec::new(),
            placements: Vec::new(),
            image_obj: 0,
            page_obj: 0,
            content_obj: 0,
        }
    }
}

/// Write `pages` as a PDF 1.4 document.
///
/// # Errors
/// The writer is currently infallible; the result matches the other exporters
/// and leaves room for a failing encoder later.
pub fn write_pdf(course: &Course, pages: &[ReviewPage]) -> Result<Vec<u8>, ExportError> {
    write_pdf_inner(course, pages, None)
}

#[cfg(test)]
thread_local! {
    // Test-only switch: rasterise text lines with no installed-font
    // provider, so a machine that has fonts for a script still proves the
    // bundled-only drawing (the web player's situation).
    static NO_INSTALLED_TEXT_FONTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test-only: turn the no-installed-fonts switch above on or off.
#[cfg(test)]
pub(crate) fn set_no_installed_text_fonts_for_test(on: bool) {
    NO_INSTALLED_TEXT_FONTS.with(|flag| flag.set(on));
}

/// The installed-font provider of this machine (desktop only), matching the
/// slide pictures, so text lines draw in the fonts the editor shows. Absent
/// on wasm, where no installed fonts exist.
#[cfg(not(target_arch = "wasm32"))]
fn desktop_text_provider() -> Option<Arc<dyn SystemFontProvider>> {
    #[cfg(test)]
    if NO_INSTALLED_TEXT_FONTS.with(std::cell::Cell::get) {
        return None;
    }
    Some(Arc::new(
        coursecraft_render::IndexFontProvider::desktop().clone(),
    ))
}

#[cfg(target_arch = "wasm32")]
fn desktop_text_provider() -> Option<Arc<dyn SystemFontProvider>> {
    None
}

fn write_pdf_inner(
    course: &Course,
    pages: &[ReviewPage],
    media: Option<&dyn MediaSource>,
) -> Result<Vec<u8>, ExportError> {
    let mut rasterizer = make_rasterizer(course, pages, media);
    let mut layout = layout_pages(pages, &mut rasterizer);

    // Object numbers: 1 catalogue, 2 page tree, 3 info, 4 bold font,
    // 5 regular font, then one image per page that has a picture, then one
    // greyscale picture per rasterised text line, then the page
    // dictionaries, then the content streams. A document whose text is all
    // WinAnsi allocates no text pictures and writes exactly the objects it
    // always wrote.
    let mut next = 6usize;
    for page in &mut layout {
        if page.image.is_some() {
            page.image_obj = next;
            next = next.saturating_add(1);
        }
    }
    for page in &mut layout {
        for picture in &mut page.text_pictures {
            picture.obj = next;
            next = next.saturating_add(1);
        }
    }
    let page_base = next;
    for (index, page) in layout.iter_mut().enumerate() {
        page.page_obj = page_base.saturating_add(index);
    }
    let content_base = page_base.saturating_add(layout.len());
    for (index, page) in layout.iter_mut().enumerate() {
        page.content_obj = content_base.saturating_add(index);
    }
    let total = if layout.is_empty() {
        5
    } else {
        content_base.saturating_add(layout.len()).saturating_sub(1)
    };

    let mut objects: Vec<(usize, Vec<u8>)> = Vec::with_capacity(total);
    objects.push((1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()));
    let kids = layout
        .iter()
        .map(|page| format!("{} 0 R", page.page_obj))
        .collect::<Vec<_>>()
        .join(" ");
    objects.push((
        2,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids,
            layout.len()
        )
        .into_bytes(),
    ));
    objects.push((3, info_object(course)));
    objects.push((
        4,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    ));
    objects.push((
        5,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    ));
    for page in &layout {
        if let Some(index) = page.image
            && let Some(review) = pages.get(index)
        {
            objects.push((page.image_obj, image_object(review)));
        }
    }
    for page in &layout {
        for picture in &page.text_pictures {
            objects.push((picture.obj, text_picture_object(&picture.picture)));
        }
    }
    for page in &layout {
        objects.push((page.page_obj, page_object(page)));
    }
    for page in &layout {
        objects.push((page.content_obj, content_object(page)));
    }
    objects.sort_by_key(|(number, _)| *number);

    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = vec![0usize; total.saturating_add(1)];
    for (number, body) in &objects {
        if let Some(slot) = offsets.get_mut(*number) {
            *slot = out.len();
        }
        out.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }

    let xref_offset = out.len();
    out.extend_from_slice(b"xref\n");
    out.extend_from_slice(format!("0 {}\n", total.saturating_add(1)).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for number in 1..=total {
        let offset = offsets.get(number).copied().unwrap_or(0);
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{}\n%%EOF",
            total.saturating_add(1),
            xref_offset
        )
        .as_bytes(),
    );
    Ok(out)
}

/// Chain [`review_pages`] and [`write_pdf`].
///
/// # Errors
/// Returns any error from drawing or encoding the pages, or writing the PDF.
pub fn export_pdf(
    course: &Course,
    media: &dyn MediaSource,
    options: &ReviewOptions,
) -> Result<Vec<u8>, ExportError> {
    let pages = review_pages(course, media, options)?;
    write_pdf_inner(course, &pages, Some(media))
}

fn info_object(course: &Course) -> Vec<u8> {
    let mut info = Vec::new();
    info.extend_from_slice(b"<< /Title ");
    push_pdf_utf16be_hex(&mut info, &course.title);
    info.extend_from_slice(b" /Producer (CourseCraft) >>");
    info
}

fn push_pdf_utf16be_hex(out: &mut Vec<u8>, text: &str) {
    use std::io::Write;
    out.extend_from_slice(b"<FEFF");
    for unit in text.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out.push(b'>');
}

fn image_object(page: &ReviewPage) -> Vec<u8> {
    let mut object = Vec::new();
    object.extend_from_slice(
        format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            page.width,
            page.height,
            page.jpeg.len()
        )
        .as_bytes(),
    );
    object.extend_from_slice(&page.jpeg);
    object.extend_from_slice(b"\nendstream");
    object
}

/// One greyscale text-line picture, compressed with the PDF run-length
/// filter: white rows are long repeats, so the stream stays small without
/// any encoder dependency.
fn text_picture_object(picture: &TextLinePicture) -> Vec<u8> {
    let encoded = encode_run_length(&picture.gray);
    let mut object = Vec::new();
    object.extend_from_slice(
        format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /RunLengthDecode /Length {} >>\nstream\n",
            picture.width_px,
            picture.height_px,
            encoded.len()
        )
        .as_bytes(),
    );
    object.extend_from_slice(&encoded);
    object.extend_from_slice(b"\nendstream");
    object
}

/// Encode `data` for `/RunLengthDecode`: a header byte `n` copies the next
/// `n + 1` literal bytes, `257 - n` repeats the next byte `n` times, and
/// 128 ends the stream.
fn encode_run_length(data: &[u8]) -> Vec<u8> {
    fn flush_literals(out: &mut Vec<u8>, literals: &[u8]) {
        for chunk in literals.chunks(128) {
            if chunk.is_empty() {
                continue;
            }
            out.push((chunk.len() - 1) as u8);
            out.extend_from_slice(chunk);
        }
    }
    let mut out = Vec::with_capacity(
        data.len()
            .saturating_add(data.len() / 128)
            .saturating_add(1),
    );
    let mut literals: Vec<u8> = Vec::new();
    let mut index = 0usize;
    while index < data.len() {
        let byte = data[index];
        let mut run = 1usize;
        while index + run < data.len() && data.get(index + run) == Some(&byte) && run < 128 {
            run += 1;
        }
        if run >= 3 {
            flush_literals(&mut out, &literals);
            literals.clear();
            let mut remaining = run;
            // A run longer than the counter holds is repeated in parts;
            // any tail of one or two bytes goes back to the literals.
            while remaining >= 3 {
                let part = remaining.min(128);
                out.push((257 - part) as u8);
                out.push(byte);
                remaining -= part;
            }
            for _ in 0..remaining {
                literals.push(byte);
            }
            index += run;
        } else {
            literals.push(byte);
            index += 1;
            if literals.len() >= 128 {
                flush_literals(&mut out, &literals);
                literals.clear();
            }
        }
    }
    flush_literals(&mut out, &literals);
    out.push(128);
    out
}

fn page_object(page: &PdfPage) -> Vec<u8> {
    let mut dict = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH} {PAGE_HEIGHT}] /Resources << /Font << /F1 4 0 R /F2 5 0 R >>"
    );
    let mut xobjects = String::new();
    if page.image.is_some() {
        xobjects.push_str(&format!(" /Im0 {} 0 R", page.image_obj));
    }
    for (index, picture) in page.text_pictures.iter().enumerate() {
        xobjects.push_str(&format!(
            " /Im{} {} 0 R",
            index.saturating_add(1),
            picture.obj
        ));
    }
    if !xobjects.is_empty() {
        dict.push_str(&format!(" /XObject <<{xobjects} >>"));
    }
    dict.push_str(&format!(" >> /Contents {} 0 R >>", page.content_obj));
    dict.into_bytes()
}

fn content_object(page: &PdfPage) -> Vec<u8> {
    let mut data = Vec::new();
    if let Some((x, y, width, height)) = page.image_rect {
        data.extend_from_slice(format!("q {width} 0 0 {height} {x} {y} cm /Im0 Do Q\n").as_bytes());
    }
    for line in &page.lines {
        let font = match line.font {
            Font::Bold => "F1",
            Font::Regular => "F2",
        };
        data.extend_from_slice(
            format!(
                "BT /{font} {} Tf 1 0 0 1 {} {} Tm (",
                line.size, line.x, line.baseline
            )
            .as_bytes(),
        );
        data.extend_from_slice(&line.bytes);
        data.extend_from_slice(b") Tj ET\n");
    }
    for placement in &page.placements {
        // The picture carries the words for searching and copying: the
        // marked content's actual text is the line itself, in UTF-16BE.
        data.extend_from_slice(b"/Span << /ActualText <FEFF");
        for unit in placement.actual.encode_utf16() {
            data.extend_from_slice(format!("{unit:04X}").as_bytes());
        }
        data.extend_from_slice(b"> >> BDC\n");
        data.extend_from_slice(
            format!(
                "q {} 0 0 {} {} {} cm /Im{} Do Q\nEMC\n",
                placement.width,
                placement.height,
                placement.x,
                placement.bottom,
                placement.picture.saturating_add(1)
            )
            .as_bytes(),
        );
    }
    let mut object = Vec::new();
    object.extend_from_slice(format!("<< /Length {} >>\nstream\n", data.len()).as_bytes());
    object.extend_from_slice(&data);
    object.extend_from_slice(b"\nendstream");
    object
}

/// The picture size in points: full text width, or narrower when the slide is
/// so tall that the full-width picture would run off the page.
pub(crate) fn image_size(pixel_width: u32, pixel_height: u32) -> (f32, f32) {
    let height = CONTENT_WIDTH * pixel_height as f32 / pixel_width.max(1) as f32;
    if height > MAX_IMAGE_HEIGHT {
        (
            MAX_IMAGE_HEIGHT * pixel_width as f32 / pixel_height.max(1) as f32,
            MAX_IMAGE_HEIGHT,
        )
    } else {
        (CONTENT_WIDTH, height)
    }
}

/// Whether WinAnsi can write every character of `text` (whitespace aside,
/// which wrapping discards). Such lines keep the exact bytes they always had.
fn can_winansi(text: &str) -> bool {
    text.chars()
        .all(|ch| ch.is_whitespace() || winansi_byte(ch).is_some())
}

/// A rasterizer for the lines WinAnsi cannot write, or `None` when every
/// line is WinAnsi, so a Western European document is untouched.
fn make_rasterizer(
    course: &Course,
    pages: &[ReviewPage],
    media: Option<&dyn MediaSource>,
) -> Option<TextLineRasterizer> {
    let needs = pages.iter().any(|page| {
        !can_winansi(&page.heading)
            || !can_winansi(&page.notes)
            || page.text.iter().any(|line| !can_winansi(line))
    });
    needs.then(|| TextLineRasterizer::new(Some(course), media, desktop_text_provider()))
}

/// Lay out every review page, adding continuation pages where text overflows.
fn layout_pages(pages: &[ReviewPage], rasterizer: &mut Option<TextLineRasterizer>) -> Vec<PdfPage> {
    let top = PAGE_HEIGHT - MARGIN;
    let mut budget = MAX_TEXT_PICTURES;
    let mut out = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let mut current = PdfPage::new(&page.heading);
        let mut cursor = top;
        push_heading(
            &mut current,
            &mut cursor,
            &page.heading,
            rasterizer,
            &mut budget,
        );

        if page.width > 0 && page.height > 0 {
            let (width, height) = image_size(page.width, page.height);
            if height.is_finite() && height > 0.0 {
                current.image = Some(index);
                let x = MARGIN + (CONTENT_WIDTH - width) / 2.0;
                current.image_rect = Some((x, cursor - height, width, height));
                cursor = cursor - height - 12.0;
            }
        }

        for paragraph in page.notes.split('\n') {
            push_paragraph(
                &mut current,
                &mut out,
                &mut cursor,
                paragraph,
                NOTES_SIZE,
                NOTES_LEADING,
                rasterizer,
                &mut budget,
            );
        }

        if !page.notes.is_empty() && !page.text.is_empty() {
            cursor -= 6.0;
        }

        for paragraph in &page.text {
            for sub in paragraph.split('\n') {
                push_paragraph(
                    &mut current,
                    &mut out,
                    &mut cursor,
                    sub,
                    TEXT_SIZE,
                    TEXT_LEADING,
                    rasterizer,
                    &mut budget,
                );
            }
        }
        out.push(current);
    }
    out
}

/// Push one paragraph: WinAnsi paragraphs wrap and draw exactly as before;
/// any other paragraph wraps by its real font widths and its whole lines
/// are drawn as pictures, mixed scripts included.
#[allow(clippy::too_many_arguments)]
fn push_paragraph(
    page: &mut PdfPage,
    out: &mut Vec<PdfPage>,
    cursor: &mut f32,
    paragraph: &str,
    size: f32,
    leading: f32,
    rasterizer: &mut Option<TextLineRasterizer>,
    budget: &mut usize,
) {
    if can_winansi(paragraph) || rasterizer.is_none() {
        for line in wrap(paragraph, size, CONTENT_WIDTH) {
            ensure_room(page, out, cursor, size, rasterizer, budget);
            push_line(page, cursor, Font::Regular, size, leading, &line);
        }
        return;
    }
    let wrapped = rasterizer
        .as_mut()
        .map_or_else(Vec::new, |r| r.wrap(paragraph, size, false, CONTENT_WIDTH));
    for line in &wrapped {
        ensure_room(page, out, cursor, size, rasterizer, budget);
        push_raster_line(
            page,
            cursor,
            Font::Regular,
            size,
            leading,
            line,
            rasterizer,
            budget,
        );
    }
}

fn push_heading(
    page: &mut PdfPage,
    cursor: &mut f32,
    text: &str,
    rasterizer: &mut Option<TextLineRasterizer>,
    budget: &mut usize,
) {
    if !can_winansi(text)
        && let Some(raster) = rasterizer.as_mut()
    {
        let wrapped = raster.wrap(text, HEADING_SIZE, true, CONTENT_WIDTH);
        let drawn_len = wrapped.len().min(MAX_HEADING_LINES);
        if drawn_len > 0 {
            for (index, line) in wrapped.iter().take(drawn_len).enumerate() {
                let leading = if index + 1 == drawn_len {
                    HEADING_SIZE + 8.0
                } else {
                    HEADING_SIZE + 4.0
                };
                push_raster_line(
                    page,
                    cursor,
                    Font::Bold,
                    HEADING_SIZE,
                    leading,
                    line,
                    rasterizer,
                    budget,
                );
            }
            return;
        }
    }
    page.lines.push(Line {
        font: Font::Bold,
        size: HEADING_SIZE,
        x: MARGIN,
        baseline: *cursor - HEADING_SIZE,
        bytes: encode_winansi(text),
    });
    *cursor -= HEADING_SIZE + 8.0;
}

/// Draw one wrapped line as a greyscale picture at the same baseline a
/// WinAnsi line at `size` would have, right-aligned for a right-to-left
/// paragraph. Falls back to WinAnsi when the picture budget is spent or a
/// rendered picture exceeds the pixel cap; lines that draw no ink simply
/// advance the cursor without emitting WinAnsi `?` replacements.
#[allow(clippy::too_many_arguments)]
fn push_raster_line(
    page: &mut PdfPage,
    cursor: &mut f32,
    font: Font,
    size: f32,
    leading: f32,
    line: &WrappedTextLine,
    rasterizer: &mut Option<TextLineRasterizer>,
    budget: &mut usize,
) {
    if *budget == 0 {
        push_line(page, cursor, font, size, leading, &line.text);
        return;
    }
    let Some(raster) = rasterizer.as_mut() else {
        push_line(page, cursor, font, size, leading, &line.text);
        return;
    };
    let Some(picture) = raster.render_line(line) else {
        *cursor -= leading;
        return;
    };
    if picture.gray.len() > MAX_TEXT_PICTURE_PIXELS
        || picture.width_px == 0
        || picture.height_px == 0
    {
        push_line(page, cursor, font, size, leading, &line.text);
        return;
    }
    *budget = budget.saturating_sub(1);
    let baseline = *cursor - size;
    let baseline_from_top = picture.baseline_from_top_pt.min(picture.height_pt);
    let right_edge = MARGIN + CONTENT_WIDTH;
    let x = if line.rtl {
        right_edge - picture.width_pt
    } else {
        MARGIN
    };
    let index = page.text_pictures.len();
    page.placements.push(TextPlacement {
        picture: index,
        x,
        bottom: baseline - (picture.height_pt - baseline_from_top),
        width: picture.width_pt,
        height: picture.height_pt,
        actual: line.text.clone(),
    });
    page.text_pictures.push(TextPicture { picture, obj: 0 });
    *cursor -= leading;
}

fn push_line(
    page: &mut PdfPage,
    cursor: &mut f32,
    font: Font,
    size: f32,
    leading: f32,
    text: &str,
) {
    page.lines.push(Line {
        font,
        size,
        x: MARGIN,
        baseline: *cursor - size,
        bytes: encode_winansi(text),
    });
    *cursor -= leading;
}

fn ensure_room(
    page: &mut PdfPage,
    out: &mut Vec<PdfPage>,
    cursor: &mut f32,
    size: f32,
    rasterizer: &mut Option<TextLineRasterizer>,
    budget: &mut usize,
) {
    if *cursor - size >= MARGIN {
        return;
    }
    let heading = format!("{} (continued)", page.base);
    let mut next = PdfPage::new(&page.base);
    let mut next_cursor = PAGE_HEIGHT - MARGIN;
    push_heading(&mut next, &mut next_cursor, &heading, rasterizer, budget);
    let previous = std::mem::replace(page, next);
    out.push(previous);
    *cursor = next_cursor;
}

/// Wrap `text` to `max_width` points at `size`.
fn wrap(text: &str, size: f32, max_width: f32) -> Vec<String> {
    let space = char_width(' ', size);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut width = 0.0f32;
        for word in paragraph.split_whitespace() {
            let word_width = text_width(word, size);
            if !line.is_empty() && width + space + word_width > max_width {
                lines.push(std::mem::take(&mut line));
                width = 0.0;
            }
            if !line.is_empty() {
                line.push(' ');
                width += space;
            }
            for ch in word.chars() {
                let advance = char_width(ch, size);
                if !line.is_empty() && width + advance > max_width {
                    lines.push(std::mem::take(&mut line));
                    width = 0.0;
                }
                line.push(ch);
                width += advance;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines
}

fn text_width(text: &str, size: f32) -> f32 {
    text.chars().map(|ch| char_width(ch, size)).sum()
}

fn char_width(ch: char, size: f32) -> f32 {
    let code = ch as u32;
    let units = if (0x20..=0x7E).contains(&code) {
        HELVETICA_WIDTHS
            .get((code - 0x20) as usize)
            .copied()
            .unwrap_or(556) as f32
    } else {
        550.0
    };
    units * size / 1000.0
}

/// Encode `text` as a WinAnsi PDF string body.
///
/// Characters outside WinAnsi become `?`; the string delimiters `(`, `)` and
/// the backslash are escaped.
#[must_use]
pub fn encode_winansi(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let byte = winansi_byte(ch).unwrap_or(b'?');
        if matches!(byte, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(byte);
    }
    out
}

fn winansi_byte(ch: char) -> Option<u8> {
    let code = ch as u32;
    if (0x20..=0x7E).contains(&code) || (0xA0..=0xFF).contains(&code) {
        return Some(code as u8);
    }
    CP1252_SPECIALS
        .iter()
        .find_map(|(candidate, byte)| (*candidate == ch).then_some(*byte))
}
