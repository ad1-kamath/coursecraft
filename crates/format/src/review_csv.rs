//! Review CSV export and import for course comments (format version 1).
//!
//! The contract is `docs/spec/review-csv.md`: one header row, fourteen
//! columns, UTF-8 with BOM and CRLF when written; on read, UTF-8 or UTF-16
//! (Excel's "Unicode text"), comma, semicolon or tab delimiters, and spreadsheet
//! formula escaping undone. Input is hostile: file size, row count, column
//! count and cell size are capped, bad rows are reported per row with their
//! record number, and nothing here panics.

use std::io::Read;

#[cfg(test)]
mod tests;

/// Version shared by author and reviewer exports.
pub fn course_version_of(course: &coursecraft_course::Course) -> String {
    course
        .build_id
        .clone()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| course.schema_version.to_string())
}

/// Generate an opaque local id, failing closed if host randomness is unavailable.
pub fn random_comment_id() -> Option<String> {
    let mut bytes = [0; 16];
    getrandom::getrandom(&mut bytes).ok()?;
    Some(format!("c-{:032x}", u128::from_le_bytes(bytes)))
}

/// Format version written and read by this module. Version 1 is the
/// fourteen-column header set in [`REVIEW_CSV_HEADERS`].
pub const REVIEW_CSV_FORMAT_VERSION: u32 = 1;
/// Largest review CSV accepted on read, and the most a reader stream is
/// asked for (32 MiB). Checked before any parsing.
pub const MAX_REVIEW_CSV_BYTES: usize = 32 * 1024 * 1024;
/// Largest number of comment records accepted after the header row.
pub const MAX_REVIEW_CSV_ROWS: usize = 200_000;
/// Largest size of one cell, in bytes, on read and on write.
pub const MAX_REVIEW_CSV_CELL_BYTES: usize = 256 * 1024;
/// Largest number of fields in one record.
pub const MAX_REVIEW_CSV_COLUMNS: usize = 128;

/// The version 1 header names, in the order the writer emits them.
pub const REVIEW_CSV_HEADERS: [&str; 14] = [
    "comment_id",
    "reply_to",
    "slide_id",
    "slide",
    "layer",
    "x",
    "y",
    "time_ms",
    "reviewer",
    "date",
    "comment",
    "status",
    "course_id",
    "course_version",
];

const COLUMN_COUNT: usize = REVIEW_CSV_HEADERS.len();

/// Status of a review comment, as written in the `status` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReviewStatus {
    /// Still to deal with. The default when the cell is empty.
    #[default]
    Open,
    /// The author fixed whatever the comment raised.
    Fixed,
    /// The author decided not to fix it.
    WontFix,
}

impl ReviewStatus {
    /// The canonical cell text: `open`, `fixed`, or `won't fix`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ReviewStatus::Open => "open",
            ReviewStatus::Fixed => "fixed",
            ReviewStatus::WontFix => "won't fix",
        }
    }

    /// Read a status cell. Case and the usual spellings of "won't fix"
    /// (`wont fix`, `wont_fix`, `won't-fix`, …, curly apostrophe included)
    /// all normalize to the canonical value; empty reads as [`ReviewStatus::Open`].
    /// Anything else is `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let lowered = text.trim().to_ascii_lowercase().replace('\u{2019}', "'");
        match lowered.as_str() {
            "" | "open" => Some(ReviewStatus::Open),
            "fixed" => Some(ReviewStatus::Fixed),
            "won't fix" | "wont fix" | "wontfix" | "won't_fix" | "wont_fix" | "won't-fix"
            | "wont-fix" => Some(ReviewStatus::WontFix),
            _ => None,
        }
    }
}

/// One comment row of a review CSV — one comment, in the column order of
/// [`REVIEW_CSV_HEADERS`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReviewCommentRow {
    /// Stable comment id (`comment_id`). Must not be empty.
    pub id: String,
    /// Id of the comment this replies to (`reply_to`); empty for top-level.
    pub reply_to: String,
    /// Slide id the pin is on (`slide_id`). Must not be empty.
    pub slide_id: String,
    /// Display label as exported (`slide`, e.g. `Slide 3: Title`). Display
    /// text only; identity is [`Self::slide_id`].
    pub slide: String,
    /// Layer id the pin is on (`layer`); empty for the base slide.
    pub layer: String,
    /// Pin x in slide pixels (`x`); `None` writes an empty cell.
    pub x: Option<f64>,
    /// Pin y in slide pixels (`y`); `None` writes an empty cell.
    pub y: Option<f64>,
    /// Timeline position in milliseconds (`time_ms`); `None` writes empty.
    pub time_ms: Option<u64>,
    /// Display name of the reviewer (`reviewer`).
    pub reviewer: String,
    /// When the comment was written (`date`), ISO 8601 as written. The
    /// reader keeps the text verbatim and never parses it.
    pub date: String,
    /// The comment text (`comment`). Must not be empty.
    pub comment: String,
    /// Comment status (`status`).
    pub status: ReviewStatus,
    /// Course the comment was exported from (`course_id`).
    pub course_id: String,
    /// That course's version when exported (`course_version`), opaque text.
    pub course_version: String,
}

/// One row the reader refused, with its record number. The header is row 1,
/// so the first comment row is row 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewCsvRowError {
    /// Record number in the file (header = 1).
    pub row: usize,
    /// What is wrong with the row, in plain words.
    pub message: String,
}

impl std::fmt::Display for ReviewCsvRowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "row {}: {}", self.row, self.message)
    }
}

impl std::error::Error for ReviewCsvRowError {}

/// A review CSV read successfully enough to use: the rows that parsed, in
/// file order (duplicates included; merging is the importer's job), plus
/// a count and bounded diagnostics for refused rows.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedReviewCsv {
    /// Format version read. Currently always [`REVIEW_CSV_FORMAT_VERSION`].
    pub format_version: u32,
    /// Delimiter detected from the header row (comma, semicolon or tab).
    pub delimiter: char,
    /// Record numbers corresponding to accepted rows.
    pub row_numbers: Vec<usize>,
    /// Comment rows that parsed, in file order.
    pub rows: Vec<ReviewCommentRow>,
    /// All refused records, including diagnostics beyond the first thousand.
    pub error_count: usize,
    /// Rows that were refused, in file order.
    pub errors: Vec<ReviewCsvRowError>,
}

/// Size and count caps for [`parse_review_csv_with_limits`] and
/// [`parse_review_csv_reader`]. The defaults are the spec's limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviewCsvLimits {
    /// Largest accepted input, in bytes.
    pub max_bytes: usize,
    /// Largest number of comment records after the header.
    pub max_rows: usize,
    /// Largest accepted cell, in bytes.
    pub max_cell_bytes: usize,
    /// Largest number of fields in one record.
    pub max_columns: usize,
}

impl Default for ReviewCsvLimits {
    fn default() -> Self {
        Self {
            max_bytes: MAX_REVIEW_CSV_BYTES,
            max_rows: MAX_REVIEW_CSV_ROWS,
            max_cell_bytes: MAX_REVIEW_CSV_CELL_BYTES,
            max_columns: MAX_REVIEW_CSV_COLUMNS,
        }
    }
}

/// Review CSV failures that refuse a whole file (or, when writing, refuse
/// to write one). Per-row problems are [`ReviewCsvRowError`]s instead.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ReviewCsvError {
    /// The input is larger than the byte cap.
    #[error("review CSV file is too large")]
    TooLarge,
    /// The input has more comment rows than the row cap.
    #[error("review CSV file has too many rows")]
    TooManyRows,
    /// The input is not decodable UTF-8 or UTF-16 text.
    #[error("review CSV is not valid UTF-8 or UTF-16 text: {0}")]
    InvalidEncoding(String),
    /// The input is empty or holds no header row.
    #[error("review CSV is missing its header row")]
    MissingHeader,
    /// The header row itself is malformed (for example broken quoting).
    #[error("invalid review CSV header: {0}")]
    InvalidHeader(String),
    /// A required column is not in the header row. Names the column.
    #[error("review CSV is missing the {0} column")]
    MissingColumn(String),
    /// Writing was refused because a cell holds a control character or a
    /// non-finite number.
    #[error("cannot write review CSV: {0}")]
    InvalidCell(String),
    /// Writing was refused because a cell exceeds the cell size cap.
    #[error("cannot write review CSV: the {0} cell is too large")]
    CellTooLarge(String),
    /// Reading from a stream failed.
    #[error("could not read review CSV: {0}")]
    Read(String),
}

// ------------------------------------------------------------------ writing

/// Write `rows` as a version 1 review CSV: UTF-8 with BOM, comma
/// delimiter, CRLF endings, RFC 4180 quoting, and a leading `'` on any
/// cell a spreadsheet would run as a formula.
///
/// # Errors
/// Returns [`ReviewCsvError::TooManyRows`], [`ReviewCsvError::InvalidCell`]
/// or [`ReviewCsvError::CellTooLarge`] when a row cannot be written in a
/// form the reader would accept back.
pub fn write_review_csv(rows: &[ReviewCommentRow]) -> Result<Vec<u8>, ReviewCsvError> {
    write_review_csv_with_limits(rows, &ReviewCsvLimits::default())
}

/// [`write_review_csv`] with explicit caps.
pub fn write_review_csv_with_limits(
    rows: &[ReviewCommentRow],
    limits: &ReviewCsvLimits,
) -> Result<Vec<u8>, ReviewCsvError> {
    if rows.len() > limits.max_rows {
        return Err(ReviewCsvError::TooManyRows);
    }
    if limits.max_columns < COLUMN_COUNT {
        return Err(ReviewCsvError::InvalidHeader("too many columns".into()));
    }
    let mut text = String::from("\u{feff}");
    append_row(
        &mut text,
        &REVIEW_CSV_HEADERS
            .iter()
            .map(|h| (*h).to_owned())
            .collect::<Vec<_>>(),
    );
    if text.len() > limits.max_bytes {
        return Err(ReviewCsvError::TooLarge);
    }
    for row in rows {
        let cells = row_cells(row, limits)?;
        // Preflight encoded length before appending a record. For N fields
        // there are N-1 separators plus a two-byte CRLF.
        let mut remaining = limits.max_bytes.saturating_sub(text.len());
        for cell in &cells {
            if cell.len() > limits.max_cell_bytes {
                return Err(ReviewCsvError::CellTooLarge("value".into()));
            }
            let quotes = cell.matches('"').count();
            let framing = if cell.contains([',', '"', '\r', '\n']) {
                2
            } else {
                0
            };
            let size = cell.len() + quotes + framing + usize::from(needs_guard(cell)) + 1;
            remaining = remaining
                .checked_sub(size)
                .ok_or(ReviewCsvError::TooLarge)?;
        }
        if remaining == 0 {
            return Err(ReviewCsvError::TooLarge);
        }
        append_row(&mut text, &cells);
    }
    Ok(text.into_bytes())
}

/// The fourteen cell strings for one row, in header order, unescaped.
fn row_cells(
    row: &ReviewCommentRow,
    limits: &ReviewCsvLimits,
) -> Result<Vec<String>, ReviewCsvError> {
    validate_text_cell(&row.id, "comment_id", limits)?;
    validate_text_cell(&row.reply_to, "reply_to", limits)?;
    validate_text_cell(&row.slide_id, "slide_id", limits)?;
    validate_text_cell(&row.slide, "slide", limits)?;
    validate_text_cell(&row.layer, "layer", limits)?;
    validate_text_cell(&row.reviewer, "reviewer", limits)?;
    validate_text_cell(&row.date, "date", limits)?;
    validate_text_cell(&row.comment, "comment", limits)?;
    validate_text_cell(&row.course_id, "course_id", limits)?;
    validate_text_cell(&row.course_version, "course_version", limits)?;
    require_non_empty(&row.id, "comment_id")?;
    require_non_empty(&row.slide_id, "slide_id")?;
    require_non_empty(&row.comment, "comment")?;
    Ok(vec![
        row.id.clone(),
        row.reply_to.clone(),
        row.slide_id.clone(),
        row.slide.clone(),
        row.layer.clone(),
        number_cell(row.x, "x")?,
        number_cell(row.y, "y")?,
        row.time_ms.map_or_else(String::new, |ms| ms.to_string()),
        row.reviewer.clone(),
        row.date.clone(),
        row.comment.clone(),
        row.status.as_str().to_owned(),
        row.course_id.clone(),
        row.course_version.clone(),
    ])
}

fn require_non_empty(value: &str, column: &str) -> Result<(), ReviewCsvError> {
    if value.trim().is_empty() {
        return Err(ReviewCsvError::InvalidCell(format!(
            "the {column} cell is empty"
        )));
    }
    Ok(())
}

fn number_cell(value: Option<f64>, column: &str) -> Result<String, ReviewCsvError> {
    match value {
        None => Ok(String::new()),
        Some(number) if number.is_finite() => Ok(number.to_string()),
        Some(_) => Err(ReviewCsvError::InvalidCell(format!(
            "the {column} value is not a finite number"
        ))),
    }
}

fn validate_text_cell(
    value: &str,
    column: &str,
    limits: &ReviewCsvLimits,
) -> Result<(), ReviewCsvError> {
    if has_disallowed_control(value) {
        return Err(ReviewCsvError::InvalidCell(format!(
            "the {column} cell contains a control character"
        )));
    }
    if value.len() > limits.max_cell_bytes {
        return Err(ReviewCsvError::CellTooLarge(column.to_owned()));
    }
    Ok(())
}

/// Append one CRLF-terminated record, escaping and quoting each cell.
fn append_row(out: &mut String, cells: &[String]) {
    for (index, cell) in cells.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        append_cell(out, cell);
    }
    out.push_str("\r\n");
}

fn needs_guard(raw: &str) -> bool {
    raw.trim_start_matches('\'')
        .chars()
        .next()
        .is_some_and(is_formula_lead)
}

fn append_cell(out: &mut String, raw: &str) {
    let mut cell = String::with_capacity(raw.len().saturating_add(2));
    if needs_guard(raw) {
        cell.push('\'');
    }
    cell.push_str(raw);
    if cell.contains([',', '"', '\r', '\n']) {
        out.push('"');
        for ch in cell.chars() {
            if ch == '"' {
                out.push_str("\"\"");
            } else {
                out.push(ch);
            }
        }
        out.push('"');
    } else {
        out.push_str(&cell);
    }
}

/// First characters a spreadsheet treats specially: the formula escape set.
fn is_formula_lead(ch: char) -> bool {
    matches!(ch, '=' | '+' | '-' | '@' | '\t' | '\r')
}

// ------------------------------------------------------------------ reading

/// Read a review CSV from memory with the default caps. The byte cap is
/// checked against the slice length before anything is decoded.
///
/// # Errors
/// Returns [`ReviewCsvError`] for fatal problems (too large, undecodable,
/// missing header or required column). Bad rows do not fail the read; they
/// come back in [`ParsedReviewCsv::errors`].
pub fn parse_review_csv(bytes: &[u8]) -> Result<ParsedReviewCsv, ReviewCsvError> {
    parse_review_csv_with_limits(bytes, &ReviewCsvLimits::default())
}

/// [`parse_review_csv`] with explicit caps.
pub fn parse_review_csv_with_limits(
    bytes: &[u8],
    limits: &ReviewCsvLimits,
) -> Result<ParsedReviewCsv, ReviewCsvError> {
    if bytes.len() > limits.max_bytes {
        return Err(ReviewCsvError::TooLarge);
    }
    let text = decode_text(bytes)?;
    parse_review_csv_text(&text, limits)
}

/// Read a review CSV from a stream, asking for at most cap + 1 bytes, so a
/// hostile stream claiming a huge size is refused after at most the cap
/// has been read.
///
/// # Errors
/// Returns [`ReviewCsvError`] for fatal problems, as [`parse_review_csv`].
pub fn parse_review_csv_reader<R: Read>(
    reader: R,
    limits: &ReviewCsvLimits,
) -> Result<ParsedReviewCsv, ReviewCsvError> {
    let mut bytes = Vec::new();
    reader
        .take((limits.max_bytes.saturating_add(1)) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| ReviewCsvError::Read(e.to_string()))?;
    parse_review_csv_with_limits(&bytes, limits)
}

fn parse_review_csv_text(
    text: &str,
    limits: &ReviewCsvLimits,
) -> Result<ParsedReviewCsv, ReviewCsvError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Err(ReviewCsvError::MissingHeader);
    }
    let delimiter = detect_delimiter(text);
    let mut columns = None;
    let mut row_numbers = Vec::new();
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    let mut error_count = 0usize;
    let mut reject = |row, message| {
        error_count += 1;
        if errors.len() < 1000 {
            errors.push(ReviewCsvRowError { row, message });
        }
    };
    let mut counted = 0usize;
    RecordParser::parse(text, delimiter, limits, |row_number, record| {
        if row_number == 1 {
            if let Some(problem) = record.broken {
                return Err(ReviewCsvError::InvalidHeader(problem));
            }
            columns = Some(ColumnMap::from_header(&record.fields)?);
            return Ok(());
        }
        if record.is_blank() && record.broken.is_none() {
            return Ok(());
        }
        counted = counted.saturating_add(1);
        if counted > limits.max_rows {
            return Err(ReviewCsvError::TooManyRows);
        }
        if let Some(problem) = record.broken {
            reject(row_number, problem);
            return Ok(());
        }
        match record_to_row(
            &record,
            columns.as_ref().ok_or(ReviewCsvError::MissingHeader)?,
            limits,
            delimiter,
        ) {
            Ok(Some(row)) => {
                row_numbers.push(row_number);
                rows.push(row)
            }
            Ok(None) => {}
            Err(message) => reject(row_number, message),
        }
        Ok(())
    })?;
    Ok(ParsedReviewCsv {
        error_count,
        row_numbers,
        format_version: REVIEW_CSV_FORMAT_VERSION,
        delimiter,
        rows,
        errors,
    })
}

/// Decode UTF-8 (BOM optional) or UTF-16 LE/BE (BOM, or an unmistakable
/// zero-byte pattern without one). Strict: bad bytes are an error, never
/// replacement characters.
/// Read one file with a raw byte cap and a remaining decoded batch budget.
pub fn read_feedback_text(reader: impl Read, remaining: usize) -> Result<String, ReviewCsvError> {
    // Even UTF-16 needs at most two input bytes per UTF-8 byte plus a BOM.
    let limit = remaining
        .saturating_mul(2)
        .saturating_add(3)
        .min(MAX_REVIEW_CSV_BYTES);
    let mut bytes = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| ReviewCsvError::Read(e.to_string()))?;
    if bytes.len() > limit {
        return Err(ReviewCsvError::TooLarge);
    }
    let text = decode_text(&bytes)?;
    if text.len() > remaining.min(MAX_REVIEW_CSV_BYTES) {
        return Err(ReviewCsvError::TooLarge);
    }
    Ok(text)
}

fn decode_text(bytes: &[u8]) -> Result<String, ReviewCsvError> {
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return utf8_text(rest);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return utf16_text(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        return utf16_text(rest, false);
    }
    if looks_like_utf16(bytes, true) {
        return utf16_text(bytes, true);
    }
    if looks_like_utf16(bytes, false) {
        return utf16_text(bytes, false);
    }
    utf8_text(bytes)
}

fn utf8_text(bytes: &[u8]) -> Result<String, ReviewCsvError> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|e| ReviewCsvError::InvalidEncoding(e.to_string()))
}

/// `little_endian` selects the byte order. An odd trailing byte and lone
/// surrogates are errors.
fn utf16_text(bytes: &[u8], little_endian: bool) -> Result<String, ReviewCsvError> {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks(2) {
        let pair = chunk.get(..2).ok_or_else(|| {
            ReviewCsvError::InvalidEncoding("odd number of bytes in UTF-16 text".to_owned())
        })?;
        let [first, second] = [
            pair.first().copied().unwrap_or(0),
            pair.get(1).copied().unwrap_or(0),
        ];
        let unit = if little_endian {
            u16::from_le_bytes([first, second])
        } else {
            u16::from_be_bytes([first, second])
        };
        units.push(unit);
    }
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|e| ReviewCsvError::InvalidEncoding(e.to_string()))
}

/// True when `bytes` has the zero-byte pattern of BOM-less UTF-16 in the
/// given order, in at least the first two code units.
fn looks_like_utf16(bytes: &[u8], little_endian: bool) -> bool {
    let pattern = bytes.get(..4);
    match (little_endian, pattern) {
        (true, Some([first, 0, _, 0])) => *first != 0,
        (false, Some([0, first, 0, _])) => *first != 0,
        _ => false,
    }
}

/// Count commas and semicolons outside quotes in the first record and
/// return the more frequent one; a tie (including a one-column header)
/// reads as comma-separated.
fn detect_delimiter(text: &str) -> char {
    let (mut commas, mut semicolons) = (0usize, 0usize);
    let mut chars = text.chars().peekable();
    let mut tabs = 0usize;
    let mut in_quotes = false;
    while let Some(ch) = chars.next() {
        match ch {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                let _ = chars.next();
            }
            '"' => in_quotes = !in_quotes,
            '\r' | '\n' if !in_quotes => break,
            '\t' if !in_quotes => tabs += 1,
            ',' if !in_quotes => commas = commas.saturating_add(1),
            ';' if !in_quotes => semicolons = semicolons.saturating_add(1),
            _ => {}
        }
    }
    if tabs > commas.max(semicolons) {
        '\t'
    } else if semicolons > commas.max(tabs) {
        ';'
    } else {
        ','
    }
}

// ------------------------------------------------------------ record parser

/// One raw CSV record: its fields (quotes already resolved) and, when the
/// quoting was broken, why. A broken record is still returned so the
/// caller can name its row number.
#[derive(Debug)]
struct RawRecord {
    fields: Vec<String>,
    broken: Option<String>,
}

impl RawRecord {
    fn is_blank(&self) -> bool {
        self.fields.iter().all(|field| field.trim().is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldState {
    StartField,
    Unquoted,
    Quoted,
    AfterQuote,
}

struct RecordParser {
    delimiter: char,
    fields: Vec<String>,
    field: String,
    state: FieldState,
    broken: Option<String>,
    record_active: bool,
    pending: Option<RawRecord>,
    max_columns: usize,
}

impl RecordParser {
    fn parse(
        text: &str,
        delimiter: char,
        limits: &ReviewCsvLimits,
        mut accept: impl FnMut(usize, RawRecord) -> Result<(), ReviewCsvError>,
    ) -> Result<(), ReviewCsvError> {
        let mut number = 1;
        let mut parser = Self {
            delimiter,
            fields: Vec::new(),
            field: String::new(),
            state: FieldState::StartField,
            broken: None,
            record_active: false,
            pending: None,
            max_columns: limits.max_columns,
        };
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            // Skip empty physical lines without allocating even a field vector.
            if number > 1 && !parser.record_active && matches!(ch, '\r' | '\n') {
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                number += 1;
                continue;
            }
            match parser.state {
                FieldState::StartField => parser.step_start(ch, &mut chars),
                FieldState::Unquoted => parser.step_unquoted(ch, &mut chars),
                FieldState::Quoted => parser.step_quoted(ch, &mut chars),
                FieldState::AfterQuote => parser.step_after_quote(ch, &mut chars),
            }
            if parser.field.len()
                > limits
                    .max_cell_bytes
                    .saturating_add(1)
                    .max(if number == 1 { 32 } else { 0 })
            {
                parser.mark_broken("a cell is too large");
                parser.field.clear();
            }
            if let Some(record) = parser.pending.take() {
                accept(number, record)?;
                number += 1;
            }
        }
        if parser.state == FieldState::Quoted {
            parser.mark_broken("a quoted field is never closed");
        }
        if parser.record_active {
            parser.finish_record();
        }
        if let Some(record) = parser.pending {
            accept(number, record)?;
        }
        Ok(())
    }

    fn mark_broken(&mut self, message: &str) {
        if self.broken.is_none() {
            self.broken = Some(message.to_owned());
        }
    }

    fn finish_field(&mut self) {
        if self.fields.len() >= self.max_columns {
            self.mark_broken("too many columns");
            self.field.clear();
        } else {
            self.fields.push(std::mem::take(&mut self.field));
        }
        self.state = FieldState::StartField;
    }

    fn finish_record(&mut self) {
        self.finish_field();
        self.pending = Some(RawRecord {
            fields: std::mem::take(&mut self.fields),
            broken: self.broken.take(),
        });
        self.record_active = false;
    }

    /// If `ch` is a record separator, consume a following LF after CR and
    /// finish the record. Returns whether it did.
    fn end_record_on(
        &mut self,
        ch: char,
        chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    ) -> bool {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    let _ = chars.next();
                }
                self.finish_record();
                true
            }
            '\n' => {
                self.finish_record();
                true
            }
            _ => false,
        }
    }

    fn step_start(&mut self, ch: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
        self.record_active = true;
        match ch {
            '"' => self.state = FieldState::Quoted,
            c if c == self.delimiter => self.finish_field(),
            '\r' | '\n' => {
                let _ = self.end_record_on(ch, chars);
            }
            _ => {
                self.field.push(ch);
                self.state = FieldState::Unquoted;
            }
        }
    }

    fn step_unquoted(&mut self, ch: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
        match ch {
            c if c == self.delimiter => self.finish_field(),
            '\r' | '\n' => {
                let _ = self.end_record_on(ch, chars);
            }
            '"' => self.mark_broken("a quote inside an unquoted field"),
            _ => self.field.push(ch),
        }
    }

    fn step_quoted(&mut self, ch: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
        match ch {
            '"' => {
                if chars.peek() == Some(&'"') {
                    let _ = chars.next();
                    self.field.push('"');
                } else {
                    self.state = FieldState::AfterQuote;
                }
            }
            _ => self.field.push(ch),
        }
    }

    fn step_after_quote(&mut self, ch: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
        match ch {
            c if c == self.delimiter => self.finish_field(),
            '\r' | '\n' => {
                let _ = self.end_record_on(ch, chars);
            }
            '"' => self.mark_broken("an unexpected quote after a closing quote"),
            _ => {
                self.mark_broken("characters after a closing quote");
                self.field.push(ch);
                self.state = FieldState::Unquoted;
            }
        }
    }
}

// ------------------------------------------------------------- column mapping

/// Where each known column sits in the header, by index into the fields.
#[derive(Debug, Default)]
struct ColumnMap {
    indexes: [Option<usize>; COLUMN_COUNT],
}

impl ColumnMap {
    fn from_header(fields: &[String]) -> Result<Self, ReviewCsvError> {
        let mut map = Self::default();
        for (index, raw) in fields.iter().enumerate() {
            let name = raw.trim().to_ascii_lowercase();
            if let Some(slot) = REVIEW_CSV_HEADERS.iter().position(|known| *known == name)
                && map.indexes[slot].is_none()
            {
                map.indexes[slot] = Some(index);
            }
        }
        for required in ["comment_id", "slide_id", "comment"] {
            if let Some(slot) = REVIEW_CSV_HEADERS
                .iter()
                .position(|known| *known == required)
                && map.indexes[slot].is_none()
            {
                return Err(ReviewCsvError::MissingColumn(required.to_owned()));
            }
        }
        Ok(map)
    }

    fn cell<'a>(&self, fields: &'a [String], column: &str) -> &'a str {
        let slot = REVIEW_CSV_HEADERS
            .iter()
            .position(|known| *known == column)
            .unwrap_or(usize::MAX);
        let index = self
            .indexes
            .get(slot)
            .copied()
            .flatten()
            .unwrap_or(usize::MAX);
        fields.get(index).map_or("", String::as_str)
    }
}

/// Convert one raw record into a comment row. `Err` is the per-row error
/// message; `Ok(None)` is a record that held nothing (already filtered by
/// the caller, kept for safety).
fn record_to_row(
    record: &RawRecord,
    columns: &ColumnMap,
    limits: &ReviewCsvLimits,
    delimiter: char,
) -> Result<Option<ReviewCommentRow>, String> {
    if record.fields.len() > limits.max_columns {
        return Err(format!(
            "the row has {} columns, at most {} are allowed",
            record.fields.len(),
            limits.max_columns
        ));
    }
    for field in &record.fields {
        if strip_formula_guard(field).len() > limits.max_cell_bytes {
            return Err("a cell is too large".to_owned());
        }
        if has_disallowed_control(field) {
            return Err("a cell contains a control character".to_owned());
        }
    }
    let get = |column: &str| strip_formula_guard(columns.cell(&record.fields, column));
    let id = get("comment_id").trim().to_owned();
    if id.is_empty() {
        return Err("the comment_id cell is empty".to_owned());
    }
    let slide_id = get("slide_id").trim().to_owned();
    if slide_id.is_empty() {
        return Err("the slide_id cell is empty".to_owned());
    }
    let comment = get("comment").to_owned();
    if comment.trim().is_empty() {
        return Err("the comment cell is empty".to_owned());
    }
    let status_text = get("status");
    let status = ReviewStatus::parse(status_text)
        .ok_or_else(|| "the status cell is not open, fixed, or won't fix".to_owned())?;
    Ok(Some(ReviewCommentRow {
        id,
        reply_to: get("reply_to").trim().to_owned(),
        slide_id,
        slide: get("slide").to_owned(),
        layer: get("layer").trim().to_owned(),
        x: parse_number(get("x"), "x", delimiter)?,
        y: parse_number(get("y"), "y", delimiter)?,
        time_ms: parse_time_ms(get("time_ms"))?,
        reviewer: get("reviewer").to_owned(),
        date: get("date").trim().to_owned(),
        comment,
        status,
        course_id: get("course_id").trim().to_owned(),
        course_version: get("course_version").trim().to_owned(),
    }))
}

/// Undo the writer's formula escape: drop a leading `'` only when the
/// character after it is one the writer escapes.
fn strip_formula_guard(raw: &str) -> &str {
    match raw.strip_prefix('\'') {
        Some(rest) if needs_guard(rest) => rest,
        _ => raw,
    }
}

/// Parse an optional number cell. Empty is `None`; surrounding spaces are
/// ignored. With a `;` delimiter a decimal comma is accepted too, because
/// Excel re-saves with `;` in many locales also write numbers that way and
/// a comma is then unambiguous.
fn parse_number(raw: &str, column: &str, delimiter: char) -> Result<Option<f64>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let normalized;
    let candidate = if delimiter == ';' && trimmed.contains(',') && !trimmed.contains('.') {
        normalized = trimmed.replace(',', ".");
        normalized.as_str()
    } else {
        trimmed
    };
    match candidate.parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(Some(value)),
        _ => Err(format!("the {column} cell is not a number")),
    }
}

fn parse_time_ms(raw: &str) -> Result<Option<u64>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<u64>()
        .map(Some)
        .map_err(|_| "the time_ms cell is not a whole number of milliseconds".to_owned())
}

/// NUL and the other control characters (C0 and C1, DEL included) other
/// than tab, CR and LF cannot appear in a cell the writer would emit, so
/// the reader refuses them per row. Unicode noncharacters such as
/// U+FFFE/U+FFFF are not controls: the writer emits them and the reader
/// takes them back, matching what `comment.add` and import accept.
fn has_disallowed_control(text: &str) -> bool {
    text.chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\t' | '\r' | '\n'))
}
