#[cfg(test)]
mod tests;
use crate::Vec;

use crate::byte_str::ByteStr;
use crate::parser::{
    errors::SyntaxError, Directive, DirectiveNode, EntryWidths, IndentedComment, InlineComment,
    JournalSink, TransactionEntry, TransactionNode, TransactionTitle,
};
#[cfg(feature = "cli")]
use crate::parser::{DecimalMarks, IncludedFiles};
#[cfg(test)]
use crate::parser::{JournalCstNode, JournalFile};

pub struct FormatJournalOptions {
    estimated_length: usize,
    entry_spacing: usize,
    end_of_line: EndOfLine,
}

/// How the lines of formatted journals end
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EndOfLine {
    /// Like the first line of the journal, with LF or CRLF
    #[default]
    Auto,
    /// With LF (`\n`), like in Unix
    Lf,
    /// With CRLF (`\r\n`), like in Windows
    Crlf,
}

impl EndOfLine {
    /// If the lines of a journal end with CRLF
    #[inline]
    fn crlf(self, content: &[u8]) -> bool {
        match self {
            EndOfLine::Auto => ends_lines_with_crlf(content),
            EndOfLine::Lf => false,
            EndOfLine::Crlf => true,
        }
    }
}

/// Parse `auto`, `lf` or `crlf`, in any case
impl core::str::FromStr for EndOfLine {
    type Err = ();

    #[inline]
    fn from_str(value: &str) -> Result<Self, ()> {
        if value.eq_ignore_ascii_case("auto") {
            Ok(EndOfLine::Auto)
        } else if value.eq_ignore_ascii_case("lf") {
            Ok(EndOfLine::Lf)
        } else if value.eq_ignore_ascii_case("crlf") {
            Ok(EndOfLine::Crlf)
        } else {
            Err(())
        }
    }
}

impl Default for FormatJournalOptions {
    #[inline]
    fn default() -> Self {
        Self {
            estimated_length: 1024,
            entry_spacing: {
                let compile_time_value = option_env!("HLEDGER_FMT_ENTRY_SPACING")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(2);

                #[cfg(feature = "env")]
                {
                    std::env::var("HLEDGER_FMT_ENTRY_SPACING")
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(compile_time_value)
                }

                #[cfg(not(feature = "env"))]
                {
                    compile_time_value
                }
            },
            end_of_line: {
                let compile_time_value = option_env!("HLEDGER_FMT_END_OF_LINE")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_default();

                #[cfg(feature = "env")]
                {
                    std::env::var("HLEDGER_FMT_END_OF_LINE")
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(compile_time_value)
                }

                #[cfg(not(feature = "env"))]
                {
                    compile_time_value
                }
            },
        }
    }
}

impl FormatJournalOptions {
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub(crate) fn with_estimated_length(mut self, estimated_length: usize) -> Self {
        self.estimated_length = estimated_length;
        self
    }

    #[inline]
    pub fn with_entry_spacing(mut self, entry_spacing: usize) -> Self {
        self.entry_spacing = entry_spacing;
        self
    }

    #[must_use]
    #[inline]
    pub fn entry_spacing(&self) -> usize {
        self.entry_spacing
    }

    #[inline]
    pub fn with_end_of_line(mut self, end_of_line: EndOfLine) -> Self {
        self.end_of_line = end_of_line;
        self
    }

    #[must_use]
    #[inline]
    pub fn end_of_line(&self) -> EndOfLine {
        self.end_of_line
    }
}

#[cfg(test)]
fn format_content(nodes: &JournalFile, crlf: bool) -> Vec<u8> {
    format_content_with_options(nodes, &FormatJournalOptions::default(), crlf)
}

#[cfg(test)]
pub(crate) fn format_content_with_options(
    nodes: &JournalFile,
    opts: &FormatJournalOptions,
    crlf: bool,
) -> Vec<u8> {
    let mut buffer = Vec::with_capacity(opts.estimated_length);
    format_nodes(nodes, &mut buffer, opts.entry_spacing, crlf);
    buffer
}

/// If the lines of a journal end with CRLF, like in Windows, which is
/// known by its first line, to end the formatted lines like them
#[inline]
pub(crate) fn ends_lines_with_crlf(content: &[u8]) -> bool {
    memchr::memchr(b'\n', content)
        .is_some_and(|newline| newline > 0 && content[newline - 1] == b'\r')
}

/// End a line with LF, or with CRLF
#[inline(always)]
fn push_newline(buffer: &mut Vec<u8>, crlf: bool) {
    if crlf {
        buffer.push(b'\r');
    }
    buffer.push(b'\n');
}

/// Format the content of a journal while parsing it, block by block,
/// without building its full tree
pub(crate) fn format_bytes(
    content: &[u8],
    opts: &FormatJournalOptions,
) -> Result<Vec<u8>, SyntaxError> {
    let mut sink = FormatterSink {
        buffer: Vec::with_capacity(opts.estimated_length),
        entry_spacing: opts.entry_spacing,
        unchanged: None,
        estimated_length: opts.estimated_length,
        crlf: opts.end_of_line.crlf(content),
        #[cfg(feature = "cli")]
        included_files: None,
    };
    crate::parser::parse_into(content, &mut sink)?;
    Ok(sink.buffer)
}

/// Format the content of a journal like [`format_bytes`], returning none
/// when the formatted content is the same as the content.
///
/// While they are the same, the formatted content is compared in chunks and
/// discarded, so formatted journals are checked without allocating their
/// formatted content.
///
/// The files included by `include` directives are read to know the decimal
/// marks that they declare, if given, and the decimal marks that the journal
/// inherits from the journals that include it are declared before it.
#[cfg(feature = "cli")]
pub(crate) fn format_bytes_if_changed<'c>(
    content: &'c [u8],
    opts: &FormatJournalOptions,
    included_files: Option<&'c mut dyn IncludedFiles>,
    inherited: DecimalMarks<'c>,
) -> Result<Option<Vec<u8>>, SyntaxError> {
    let mut sink = FormatterSink {
        buffer: Vec::with_capacity(COMPARED_CHUNK_LENGTH * 2),
        entry_spacing: opts.entry_spacing,
        unchanged: Some(Unchanged {
            content,
            compared: 0,
        }),
        estimated_length: opts.estimated_length,
        crlf: opts.end_of_line.crlf(content),
        included_files,
    };
    crate::parser::parse_into_with(content, &mut sink, inherited)?;
    sink.compare();
    Ok(match sink.unchanged {
        Some(Unchanged { content, compared }) if compared == content.len() => None,
        // the formatted content is the start of the content
        Some(Unchanged { content, compared }) => Some(content[..compared].to_vec()),
        None => Some(sink.buffer),
    })
}

/// Length of formatted content from which it is compared with the content
const COMPARED_CHUNK_LENGTH: usize = 32 * 1024;

/// Content of a journal while it is the same as its formatted content
struct Unchanged<'c> {
    content: &'c [u8],
    /// Length of the content already compared with the formatted content
    compared: usize,
}

/// Formats the nodes of a journal into a buffer as the parser completes them
struct FormatterSink<'c> {
    buffer: Vec<u8>,
    entry_spacing: usize,
    /// The content while it's the same as the formatted content, if checking it.
    /// The buffer only keeps the formatted content not compared yet.
    unchanged: Option<Unchanged<'c>>,
    /// Estimated length of the formatted content
    estimated_length: usize,
    /// If the lines end with CRLF instead of LF
    crlf: bool,
    /// Files included by `include` directives, to read the decimal marks
    /// that they declare
    #[cfg(feature = "cli")]
    included_files: Option<&'c mut dyn IncludedFiles>,
}

impl FormatterSink<'_> {
    /// Compare the formatted content, after writing each node, when checking
    /// if the content changes and there is enough of it
    #[inline(always)]
    fn node_written(&mut self) {
        if self.unchanged.is_some() && self.buffer.len() >= COMPARED_CHUNK_LENGTH {
            self.compare();
        }
    }

    /// Compare the formatted content not compared yet with the content. When
    /// they differ, the buffer gets the content compared before, so it keeps
    /// the whole formatted content from then on.
    fn compare(&mut self) {
        let Some(unchanged) = &mut self.unchanged else {
            return;
        };
        let end = unchanged.compared + self.buffer.len();
        if unchanged.content.get(unchanged.compared..end) == Some(&self.buffer[..]) {
            unchanged.compared = end;
            self.buffer.clear();
        } else {
            let mut buffer = Vec::with_capacity(self.estimated_length.max(end));
            buffer.extend_from_slice(&unchanged.content[..unchanged.compared]);
            buffer.extend_from_slice(&self.buffer);
            self.buffer = buffer;
            self.unchanged = None;
        }
    }
}

impl<'a> JournalSink<'a> for FormatterSink<'_> {
    #[inline]
    fn byte_order_mark(&mut self) {
        self.buffer
            .extend_from_slice(crate::parser::BYTE_ORDER_MARK);
    }

    #[inline]
    fn empty_line(&mut self) {
        push_newline(&mut self.buffer, self.crlf);
        self.node_written();
    }

    #[inline]
    fn single_line_comment(&mut self, comment: IndentedComment<'a>) {
        format_single_line_comment(&mut self.buffer, &comment, self.crlf);
        self.node_written();
    }

    #[inline]
    fn multiline_comment(&mut self, content: ByteStr<'a>, ended: bool) {
        format_multiline_comment(&mut self.buffer, &content, ended, self.crlf);
        self.node_written();
    }

    #[inline]
    fn directives_group(&mut self, nodes: &mut Vec<DirectiveNode<'a>>, max_name_content_len: u16) {
        format_directives_group(&mut self.buffer, nodes, max_name_content_len, self.crlf);
        self.node_written();
    }

    #[inline]
    fn transaction(
        &mut self,
        title: TransactionTitle<'a>,
        title_comment: Option<InlineComment<'a>>,
        entries: &mut Vec<TransactionNode<'a>>,
        first_entry_indent: u16,
        widths: EntryWidths,
    ) {
        format_transaction(
            &mut self.buffer,
            &title,
            title_comment.as_ref(),
            entries,
            first_entry_indent,
            &widths,
            self.entry_spacing,
            self.crlf,
        );
        self.node_written();
    }

    #[cfg(feature = "cli")]
    #[inline]
    fn include(&mut self, files: &'a [u8], decimal_marks: &mut DecimalMarks<'a>) {
        if let Some(included_files) = self.included_files.as_deref_mut() {
            included_files.include(files, decimal_marks);
        }
    }
}

#[cfg(test)]
fn format_nodes(nodes: &JournalFile, buffer: &mut Vec<u8>, entry_spacing: usize, crlf: bool) {
    #[cfg(any(test, feature = "tracing"))]
    {
        let span = tracing::span!(tracing::Level::TRACE, "format_nodes");
        let _enter = span.enter();
        tracing::trace!("nodes={:#?}", nodes);
    }

    for node in nodes {
        match node {
            JournalCstNode::SingleLineComment(comment) => {
                format_single_line_comment(buffer, comment, crlf);
            }
            JournalCstNode::ByteOrderMark => {
                buffer.extend_from_slice(crate::parser::BYTE_ORDER_MARK);
            }
            JournalCstNode::EmptyLine => {
                push_newline(buffer, crlf);
            }
            JournalCstNode::MultilineComment { content, ended } => {
                format_multiline_comment(buffer, content, *ended, crlf);
            }
            JournalCstNode::DirectivesGroup {
                nodes,
                max_name_content_len,
            } => {
                format_directives_group(buffer, nodes, *max_name_content_len, crlf);
            }
            JournalCstNode::Transaction {
                title,
                title_comment,
                entries,
                first_entry_indent,
                widths,
            } => {
                format_transaction(
                    buffer,
                    title,
                    title_comment.as_ref(),
                    entries,
                    *first_entry_indent,
                    widths,
                    entry_spacing,
                    crlf,
                );
            }
        }
    }

    #[cfg(any(test, feature = "tracing"))]
    {
        let span = tracing::span!(tracing::Level::TRACE, "format_nodes(formatted)");
        let _enter = span.enter();

        tracing::trace!("buffer=\"{}\"", String::from_utf8_lossy(buffer));
    }
}

#[inline]
fn format_single_line_comment(buffer: &mut Vec<u8>, comment: &IndentedComment, crlf: bool) {
    push_spaces(buffer, comment.indent as usize);
    buffer.push(comment.prefix as u8);
    buffer.extend_from_slice(&comment.content);
    push_newline(buffer, crlf);
}

#[inline]
fn format_multiline_comment(buffer: &mut Vec<u8>, content: &[u8], ended: bool, crlf: bool) {
    buffer.extend_from_slice(b"comment");
    push_newline(buffer, crlf);
    // the content is kept as it is, with its line endings
    buffer.extend_from_slice(content);
    if !content.is_empty() && !content.ends_with(b"\n") {
        // not ended comment at the end of content without newline
        push_newline(buffer, crlf);
    }
    if ended {
        buffer.extend_from_slice(b"end comment");
        push_newline(buffer, crlf);
    }
}

#[inline]
fn format_directives_group(
    buffer: &mut Vec<u8>,
    nodes: &[DirectiveNode],
    max_name_content_len: u16,
    crlf: bool,
) {
    for node in nodes {
        match node {
            DirectiveNode::Directive(Directive {
                name,
                content,
                comment,
                name_chars_count,
                content_chars_count,
            }) => {
                buffer.extend_from_slice(name);
                buffer.push(b' ');
                buffer.extend_from_slice(content);

                if let Some(comment) = comment {
                    push_spaces(
                        buffer,
                        2 + max_name_content_len as usize
                            - *name_chars_count as usize
                            - *content_chars_count as usize,
                    );
                    buffer.push(comment.prefix as u8);
                    buffer.extend_from_slice(&comment.content);
                }
                push_newline(buffer, crlf);
            }
            DirectiveNode::Subdirective(content) => {
                push_spaces(buffer, 2);
                buffer.extend_from_slice(content);
                push_newline(buffer, crlf);
            }
            DirectiveNode::SingleLineComment(IndentedComment {
                content, prefix, ..
            }) => {
                push_spaces(buffer, max_name_content_len as usize + 3);
                buffer.push(*prefix as u8);
                buffer.extend_from_slice(content);
                push_newline(buffer, crlf);
            }
        }
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn format_transaction(
    buffer: &mut Vec<u8>,
    title: &TransactionTitle,
    title_comment: Option<&InlineComment>,
    entries: &[TransactionNode],
    first_entry_indent: u16,
    widths: &EntryWidths,
    entry_spacing: usize,
    crlf: bool,
) {
    // the parts of the title separated by one space, like hledger does
    let title_start = buffer.len();
    buffer.extend_from_slice(&title.date);
    if let Some(status) = title.status {
        buffer.push(b' ');
        buffer.push(status as u8);
    }
    if let Some(code) = &title.code {
        buffer.push(b' ');
        buffer.extend_from_slice(code);
    }
    if !title.description.is_empty() {
        buffer.push(b' ');
        buffer.extend_from_slice(&title.description);
    }
    let title_end = buffer.len();
    // only needed to align the comments of entries, so counted for the first
    let mut title_chars_count = None;

    if let Some(comment) = title_comment {
        push_spaces(buffer, 2);
        buffer.push(comment.prefix as u8);
        buffer.extend_from_slice(&comment.content);
    }
    push_newline(buffer, crlf);

    for entry in entries {
        match entry {
            TransactionNode::TransactionEntry(e) => {
                let line_start = buffer.len();
                extend_entry(buffer, e, first_entry_indent, widths, entry_spacing);

                if let Some(ref comment) = e.comment {
                    // align the comment after the widest rest of the last amount
                    let last = if !e.separators[1].is_empty() {
                        2
                    } else if !e.separators[0].is_empty() {
                        1
                    } else {
                        0
                    };
                    let comment_separation = entry_spacing + widths.amounts[last].1 as usize
                        - e.amounts_chars_counts[last].1 as usize;

                    let title_chars_count = *title_chars_count.get_or_insert_with(|| {
                        crate::byte_str::utf8_chars_count(&buffer[title_start..title_end])
                    });
                    // the line has the name and the value of the entry and
                    // spaces, so its characters are bytes if they are ASCII
                    let entry_line_chars_count = if e.ascii {
                        buffer.len() - line_start
                    } else {
                        crate::byte_str::utf8_chars_count(&buffer[line_start..])
                    };
                    let n_spaces = if title_chars_count + 2 > entry_line_chars_count + 2 {
                        title_chars_count + 2 - entry_line_chars_count
                    } else {
                        comment_separation
                    };
                    push_spaces(buffer, n_spaces);
                    buffer.push(comment.prefix as u8);
                    buffer.extend_from_slice(&comment.content);
                }
                push_newline(buffer, crlf);
            }
            TransactionNode::SingleLineComment(IndentedComment {
                content, prefix, ..
            }) => {
                push_spaces(buffer, first_entry_indent as usize);
                buffer.push(*prefix as u8);
                buffer.extend_from_slice(content);
                push_newline(buffer, crlf);
            }
        }
    }
}

/// Write the entry name and its value, aligning each part of its amounts
#[inline]
fn extend_entry(
    buffer: &mut Vec<u8>,
    entry: &TransactionEntry,
    indent: u16,
    widths: &EntryWidths,
    entry_spacing: usize,
) {
    push_spaces(buffer, indent as usize);
    buffer.extend_from_slice(&entry.name);

    for (k, amount) in entry.amounts.iter().enumerate() {
        // the text before the amount, its width and the widest one
        let (previous_chars_count, previous_width) = if k == 0 {
            (entry.name_chars_count as usize, widths.name)
        } else {
            let separator = &entry.separators[k - 1];
            if !separator.is_empty() {
                // align the separator after the widest rest of the previous amount
                let n_spaces = entry_spacing + widths.amounts[k - 1].1 as usize
                    - entry.amounts_chars_counts[k - 1].1 as usize;
                push_spaces(buffer, n_spaces);
            }
            buffer.extend_from_slice(separator);
            (separator.len(), widths.separators[k - 1])
        };

        if !amount.is_empty() {
            // align the part before the decimals with the widest one
            let n_spaces = entry_spacing + previous_width as usize - previous_chars_count
                + widths.amounts[k].0 as usize
                - entry.amounts_chars_counts[k].0 as usize;
            push_spaces(buffer, n_spaces);
        }
        buffer.extend_from_slice(&amount.before_decimals);
        buffer.extend_from_slice(&amount.after_decimals);
    }
}

/// Append `n` spaces to the buffer
#[inline(always)]
fn push_spaces(buffer: &mut Vec<u8>, n: usize) {
    buffer.resize(buffer.len() + n, b' ');
}
