use crate::Vec;

pub mod errors;
#[cfg(test)]
mod tests;
use crate::format;

use crate::byte_str::ByteStr;
use errors::SyntaxError;

/// A journal file
#[cfg(test)]
pub type JournalFile<'a> = Vec<JournalCstNode<'a>>;

/// Each node in a journal file
#[cfg(test)]
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub enum JournalCstNode<'a> {
    /// An empty line
    EmptyLine,

    /// Multiline comment
    MultilineComment {
        /// The comment content
        content: ByteStr<'a>,
        /// If the comment is ended by `end comment`, which is optional
        /// for multiline comments at the end of the file
        ended: bool,
    },

    SingleLineComment(IndentedComment<'a>),

    /// Directives group
    DirectivesGroup {
        /// Directives in the group
        nodes: Vec<DirectiveNode<'a>>,
        /// Maximum length of the directive name + content (u16 max: 65,535 - more than sufficient)
        max_name_content_len: u16,
    },

    /// A transaction.
    ///
    /// Can be a transaction, a auto posting rule, a balance assertion, etc.
    ///
    /// The syntax is:
    ///
    /// ```text
    /// <title>  ; comment
    ///     <entry-name>  <entry-value>  ; comment
    /// ```
    Transaction {
        /// Transaction title
        title: TransactionTitle<'a>,
        /// Transaction title comment
        title_comment: Option<InlineComment<'a>>,
        /// Transaction entries
        entries: Vec<TransactionNode<'a>>,
        /// Indent of the first transaction entry (u16 max: 65,535 - more than sufficient)
        first_entry_indent: u16,
        /// Maximum widths of the parts of the entries, to align them
        widths: EntryWidths,
    },
}

/// Prefix of a single line comment
#[repr(u8)]
#[derive(Clone, Copy)]
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub enum CommentPrefix {
    /// '#'
    Hash = b'#',
    /// ';'
    Semicolon = b';',
}

impl CommentPrefix {
    #[inline]
    fn from_byte(byte: u8) -> Self {
        if byte == b'#' {
            CommentPrefix::Hash
        } else {
            CommentPrefix::Semicolon
        }
    }
}

/// A single line comment without indentation (inline comment)
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub struct InlineComment<'a> {
    /// The comment content
    pub content: ByteStr<'a>,
    /// The comment prefix ('#' or ';')
    pub prefix: CommentPrefix,
}

/// A single line comment that starts at the beginning of a line and tracks indentation
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub struct IndentedComment<'a> {
    /// The comment content
    pub content: ByteStr<'a>,
    /// The column number where the comment starts (u16 covers practical indent widths)
    pub indent: u16,
    /// The comment prefix ('#' or ';')
    pub prefix: CommentPrefix,
}

/// A directive
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub struct Directive<'a> {
    /// The directive name
    pub name: ByteStr<'a>,
    /// The directive content
    pub content: ByteStr<'a>,
    /// Comment associated with the directive
    pub comment: Option<InlineComment<'a>>,
    /// Cached character count for name
    pub(crate) name_chars_count: u16,
    /// Cached character count for content
    pub(crate) content_chars_count: u16,
}

/// A directive or a single line comment
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub enum DirectiveNode<'a> {
    Directive(Directive<'a>),
    Subdirective(ByteStr<'a>), // includes comments after the subdirective content
    SingleLineComment(IndentedComment<'a>),
}

/// Status mark of a transaction
#[repr(u8)]
#[derive(Clone, Copy)]
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub enum TransactionStatus {
    /// '*'
    Cleared = b'*',
    /// '!'
    Pending = b'!',
}

/// Parts of a transaction title, to write them separated by one space like
/// hledger does: `DATE[=DATE2] [STATUS] [(CODE)] [DESCRIPTION]`
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub struct TransactionTitle<'a> {
    /// Date and secondary date, or the whole title when it doesn't start
    /// with a date followed by whitespace, which is kept as is
    pub date: ByteStr<'a>,
    /// Status mark, none when the transaction is unmarked
    pub status: Option<TransactionStatus>,
    /// Code with its parentheses
    pub code: Option<ByteStr<'a>>,
    /// Description, empty when there is none
    pub description: ByteStr<'a>,
}

/// A transaction entry
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub struct TransactionEntry<'a> {
    /// Entry name
    pub name: ByteStr<'a>,
    /// Amounts of the entry value, like an amount, its cost and a balance
    /// assertion, empty when not present
    pub amounts: [EntryAmount<'a>; 3],
    /// Separators between the amounts (`@`, `@@`, `=`, `==`...)
    pub separators: [ByteStr<'a>; 2],
    /// Comment associated with the entry
    pub comment: Option<InlineComment<'a>>,
    /// Cached character count of the name
    pub(crate) name_chars_count: u16,
    /// Cached character counts of the parts before and after the decimals of
    /// each amount, kept together here to avoid padding inside the amounts
    pub(crate) amounts_chars_counts: [(u16, u16); 3],
}

/// An amount of a transaction entry value, split by its decimals to align them
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub struct EntryAmount<'a> {
    /// Part before the decimals, like the sign, the commodity and the units
    pub before_decimals: ByteStr<'a>,
    /// Rest of the amount, like the decimal mark, the decimals and the commodity
    pub after_decimals: ByteStr<'a>,
}

impl<'a> EntryAmount<'a> {
    /// Character counts of the parts before and after the decimals, which are
    /// their lengths when they are ASCII
    #[inline]
    fn chars_counts(&self, ascii: bool) -> (u16, u16) {
        if ascii {
            (
                self.before_decimals.len() as u16,
                self.after_decimals.len() as u16,
            )
        } else {
            (
                self.before_decimals.chars_count() as u16,
                self.after_decimals.chars_count() as u16,
            )
        }
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.before_decimals.is_empty() && self.after_decimals.is_empty()
    }
}

/// Maximum widths, in characters, of the parts of the entries of a
/// transaction, to align them (u16 max: 65,535 - more than sufficient)
#[derive(Default, Clone, Copy)]
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub struct EntryWidths {
    /// Width of the entry names
    pub(crate) name: u16,
    /// Widths of the parts before and after the decimals of each amount
    pub(crate) amounts: [(u16, u16); 3],
    /// Widths of the separators between amounts
    pub(crate) separators: [u16; 2],
}

impl EntryWidths {
    /// Widen the widths to fit the parts of the entry
    #[inline]
    fn update(&mut self, entry: &TransactionEntry) {
        self.name = self.name.max(entry.name_chars_count);
        for (width, counts) in self.amounts.iter_mut().zip(&entry.amounts_chars_counts) {
            width.0 = width.0.max(counts.0);
            width.1 = width.1.max(counts.1);
        }
        for (width, separator) in self.separators.iter_mut().zip(&entry.separators) {
            *width = (*width).max(separator.len() as u16);
        }
    }
}

/// A transaction entry or a single line comment
#[cfg_attr(any(test, feature = "tracing"), derive(Debug, PartialEq))]
pub enum TransactionNode<'a> {
    TransactionEntry(TransactionEntry<'a>),
    SingleLineComment(IndentedComment<'a>),
}

#[derive(Default)]
/// Temporary data used by the parser
struct ParserTempData<'a> {
    /// Location of the content of the current multiline comment
    multiline_comment_byte_start: usize,
    multiline_comment_byte_end: usize,
    /// Directives group nodes
    directives_group_nodes: Vec<DirectiveNode<'a>>,
    /// Maximum length of the directive names + contents (u16 max: 65,535 - more than sufficient)
    directives_group_max_name_content_len: u16,
    /// Transaction title
    transaction_title_byte_start: usize,
    transaction_title_byte_end: usize,
    /// Transaction title comment
    transaction_title_comment: Option<InlineComment<'a>>,
    /// Transaction entries
    transaction_entries: Vec<TransactionNode<'a>>,
    /// If the current transaction has entries (ignoring comments)
    transaction_has_no_comment_entries: bool,
    /// Indent of the first transaction entry (u16 max: 65,535 - more than sufficient)
    first_entry_indent: u16,
    /// Maximum widths of the parts of the entries, to align them
    entry_widths: EntryWidths,
}

impl<'a> ParserTempData<'a> {
    fn new() -> Self {
        Self::default()
    }
}

/// Receives the nodes of a journal, in order, as soon as the parser
/// completes each of them, so they can be stored or formatted while parsing.
///
/// The vectors of directives and transaction entries are lent to the sink,
/// which can take them or only read them. The parser empties them after, to
/// reuse them for the next group of directives or transaction.
pub(crate) trait JournalSink<'a> {
    fn empty_line(&mut self);
    fn single_line_comment(&mut self, comment: IndentedComment<'a>);
    fn multiline_comment(&mut self, content: ByteStr<'a>, ended: bool);
    fn directives_group(&mut self, nodes: &mut Vec<DirectiveNode<'a>>, max_name_content_len: u16);
    fn transaction(
        &mut self,
        title: TransactionTitle<'a>,
        title_comment: Option<InlineComment<'a>>,
        entries: &mut Vec<TransactionNode<'a>>,
        first_entry_indent: u16,
        widths: EntryWidths,
    );
}

/// Store the nodes in a journal file
#[cfg(test)]
impl<'a> JournalSink<'a> for JournalFile<'a> {
    #[inline]
    fn empty_line(&mut self) {
        self.push(JournalCstNode::EmptyLine);
    }

    #[inline]
    fn single_line_comment(&mut self, comment: IndentedComment<'a>) {
        self.push(JournalCstNode::SingleLineComment(comment));
    }

    #[inline]
    fn multiline_comment(&mut self, content: ByteStr<'a>, ended: bool) {
        self.push(JournalCstNode::MultilineComment { content, ended });
    }

    #[inline]
    // drain instead of `mem::take` to keep the parser vector capacity
    #[allow(clippy::drain_collect)]
    fn directives_group(&mut self, nodes: &mut Vec<DirectiveNode<'a>>, max_name_content_len: u16) {
        // copy the nodes, so the parser keeps the vector capacity for the
        // next group instead of growing a new vector from zero
        self.push(JournalCstNode::DirectivesGroup {
            nodes: nodes.drain(..).collect(),
            max_name_content_len,
        });
    }

    #[inline]
    // drain instead of `mem::take` to keep the parser vector capacity
    #[allow(clippy::drain_collect)]
    fn transaction(
        &mut self,
        title: TransactionTitle<'a>,
        title_comment: Option<InlineComment<'a>>,
        entries: &mut Vec<TransactionNode<'a>>,
        first_entry_indent: u16,
        widths: EntryWidths,
    ) {
        self.push(JournalCstNode::Transaction {
            title,
            title_comment,
            // copy the entries, so the parser keeps the vector capacity for
            // the next transaction instead of growing a new vector from zero
            entries: entries.drain(..).collect(),
            first_entry_indent,
            widths,
        });
    }
}

#[cfg(test)]
pub(crate) fn parse_content<'a>(bytes: &'a [u8]) -> Result<JournalFile<'a>, errors::SyntaxError> {
    // Start with a modest capacity; Vec grows as needed without huge upfront allocations.
    let mut journal = Vec::with_capacity(16);
    parse_into(bytes, &mut journal)?;
    Ok(journal)
}

/// Discard the nodes, to benchmark the parser alone
#[cfg(feature = "bench")]
pub(crate) struct DiscardSink;

#[cfg(feature = "bench")]
impl<'a> JournalSink<'a> for DiscardSink {
    #[inline]
    fn empty_line(&mut self) {}

    #[inline]
    fn single_line_comment(&mut self, _comment: IndentedComment<'a>) {}

    #[inline]
    fn multiline_comment(&mut self, _content: ByteStr<'a>, _ended: bool) {}

    #[inline]
    fn directives_group(
        &mut self,
        _nodes: &mut Vec<DirectiveNode<'a>>,
        _max_name_content_len: u16,
    ) {
    }

    #[inline]
    fn transaction(
        &mut self,
        _title: TransactionTitle<'a>,
        _title_comment: Option<InlineComment<'a>>,
        _entries: &mut Vec<TransactionNode<'a>>,
        _first_entry_indent: u16,
        _widths: EntryWidths,
    ) {
    }
}

/// Parse a journal content, passing its nodes to the sink in order
#[inline(always)]
pub(crate) fn parse_into<'a, S: JournalSink<'a>>(
    bytes: &'a [u8],
    sink: &mut S,
) -> Result<(), errors::SyntaxError> {
    #[cfg(any(test, feature = "tracing"))]
    {
        // TODO: if not using here, the `bytes` argument is propagared to all children
        // even when using skip(bytes)
        let _span = tracing::span!(
            tracing::Level::TRACE,
            "parse_into",
            bytes = format!("{}", crate::tracing::Utf8Slice(bytes))
        )
        .entered();
    }

    let mut inside_multiline_comment = false;
    let mut data = ParserTempData::new();

    let mut lineno = 1;
    let mut byteno = 0;
    let bytes_length = bytes.len();
    while byteno < bytes_length {
        let newline_pos = memchr::memchr(b'\n', &bytes[byteno..]);

        let line_end_including_newline = match newline_pos {
            Some(pos) => byteno + pos + 1,
            None => bytes_length, // last line without newline
        };
        // carriage returns at the end of lines are part of the line ending
        // (CRLF) or whitespace for hledger, so they are not part of the line
        let mut line_end = match newline_pos {
            Some(pos) => byteno + pos,
            None => bytes_length,
        };
        while line_end > byteno && *unsafe { bytes.get_unchecked(line_end - 1) } == b'\r' {
            line_end -= 1;
        }

        if line_end == byteno && !inside_multiline_comment {
            // empty line (inside multiline comments is part of their content)
            process_empty_line(sink, &mut data, bytes);
            byteno = line_end_including_newline;
            lineno += 1;
            continue;
        }

        let line = unsafe { bytes.get_unchecked(byteno..line_end) };

        #[cfg(any(test, feature = "tracing"))]
        {
            let _span = tracing::span!(
                tracing::Level::TRACE,
                "parse_into(line)",
                line = format!("{}", crate::tracing::Utf8Slice(line)),
                lineno,
                inside_multiline_comment,
            )
            .entered();
        }

        if inside_multiline_comment {
            if line == b"end comment" {
                save_multiline_comment(&mut data, sink, bytes, true);
                inside_multiline_comment = false;
            } else {
                if data.multiline_comment_byte_start == 0 {
                    data.multiline_comment_byte_start = byteno;
                }
                data.multiline_comment_byte_end = line_end_including_newline;
            }

            byteno = line_end_including_newline;
            lineno += 1;
            continue;
        }

        let first_byte = unsafe { *line.get_unchecked(0) };
        if first_byte.is_ascii_whitespace() {
            let line_length = line.len();
            let last_byte = unsafe { *line.get_unchecked(line_length - 1) };
            let all_whitespace = if line_length < 2 {
                // Single character line that is whitespace
                true
            } else {
                last_byte.is_ascii_whitespace()
                    && unsafe { line.get_unchecked(1..line_length - 1) }
                        .iter()
                        .all(|&b| b.is_ascii_whitespace())
            };

            if all_whitespace {
                // empty line (only spaces or tabs)
                process_empty_line(sink, &mut data, bytes);
            } else if data.transaction_title_byte_start == 0 && data.transaction_title_byte_end == 0
            {
                // probably single line comment that starts with a space,
                // but could be also a subdirective
                parse_single_line_comment_or_subdirective(line, lineno, &mut data, sink)?;
            } else {
                // maybe inside transaction entry, but could be also a single
                // line comment inside a transaction group
                parse_transaction_entry(line, &mut data);
            }
        } else if first_byte == b'#' || first_byte == b';' {
            #[cfg(any(test, feature = "tracing"))]
            {
                let _span = tracing::span!(
                    tracing::Level::TRACE,
                    "parse_into(single line comment)",
                    "line[0]" = format!("{}", first_byte as char),
                )
                .entered();
            }
            // single line comment
            let prefix = CommentPrefix::from_byte(first_byte);

            let content = ByteStr::from(&line[1..]);
            let comment = IndentedComment {
                content,
                prefix,
                indent: 0,
            };

            if data.directives_group_nodes.is_empty()
                && data.transaction_title_byte_start == 0
                && data.transaction_title_byte_end == 0
            {
                sink.single_line_comment(comment);
            } else if data.transaction_title_byte_start != 0 || data.transaction_title_byte_end != 0
            {
                data.transaction_entries
                    .push(TransactionNode::SingleLineComment(comment));
            } else {
                data.directives_group_nodes
                    .push(DirectiveNode::SingleLineComment(comment));
            }
        } else if let Some(name) = unsafe { maybe_start_with_directive(line) } {
            // a directive ends the current transaction
            if data.transaction_title_byte_start != 0 || data.transaction_title_byte_end != 0 {
                save_transaction(&mut data, sink, bytes);
            }
            parse_directive(name, line, &mut data);
        } else if line != b"comment" {
            // starts transaction

            if data.transaction_title_byte_start != 0 || data.transaction_title_byte_end != 0 {
                // if we are in a current transaction, save it adding a newline
                process_empty_line(sink, &mut data, bytes);
            } else if !data.directives_group_nodes.is_empty() {
                save_directives_group_nodes(&mut data, sink);
            }

            data.transaction_title_byte_start = byteno;
            parse_transaction_title(line, &mut data);
        } else {
            // a multiline comment ends the current directives group or transaction
            save_open_block(&mut data, sink, bytes);
            inside_multiline_comment = true;
        }

        byteno = line_end_including_newline;
        lineno += 1;
    }

    // Hledger treats not ended multiline comments at the end of the file as
    // multiline comments, so `end comment` is optional there
    if inside_multiline_comment {
        if data.multiline_comment_byte_start != 0 && data.multiline_comment_byte_end == 0 {
            data.multiline_comment_byte_end = byteno;
        }

        save_multiline_comment(&mut data, sink, bytes, false);
    } else if !data.directives_group_nodes.is_empty() {
        save_directives_group_nodes(&mut data, sink);
    } else if data.transaction_title_byte_start != 0 || data.transaction_title_byte_end != 0 {
        save_transaction(&mut data, sink, bytes);
    }

    Ok(())
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        skip(sink, bytes),
        fields(
            data = %{
                let directives_count = data.directives_group_nodes.len();
                let transaction_title_byte_start = data.transaction_title_byte_start;
                let transaction_title_byte_end = data.transaction_title_byte_end;
                format!(
                    "[directives={directives_count} \
                    transaction_title_byte_start={transaction_title_byte_start}, \
                    transaction_title_byte_end={transaction_title_byte_end}]"
                )
            }
        )
    )
)]
fn process_empty_line<'a, S: JournalSink<'a>>(
    sink: &mut S,
    data: &mut ParserTempData<'a>,
    bytes: &'a [u8],
) {
    save_open_block(data, sink, bytes);
    sink.empty_line();
}

/// Save the current directives group or transaction, if any
#[inline]
fn save_open_block<'a, S: JournalSink<'a>>(
    data: &mut ParserTempData<'a>,
    sink: &mut S,
    bytes: &'a [u8],
) {
    if !data.directives_group_nodes.is_empty() {
        save_directives_group_nodes(data, sink);
    } else if data.transaction_title_byte_start != 0 || data.transaction_title_byte_end != 0 {
        save_transaction(data, sink, bytes);
    }
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        fields(
            line = %format!("{:?}", crate::tracing::Utf8Slice(line)),
            name = %format!("{:?}", crate::tracing::Utf8Slice(name)),
            data = %{
                let directives_count = data.directives_group_nodes.len();
                let directives_group_max_name_content_len = data.directives_group_max_name_content_len;
                format!("[directives={directives_count} \
                         directives_group_max_name_content_len={directives_group_max_name_content_len}]")
            }
        )
    )
)]
fn parse_directive<'a>(name: &'a [u8], line: &'a [u8], data: &mut ParserTempData<'a>) {
    let name_length = name.len();
    let line_length = line.len();
    let mut start = name_length;
    if start < line_length && is_directive_delimiter(line[start]) {
        while start < line_length && is_directive_delimiter(line[start]) {
            start += 1;
        }
    }
    let mut end = start;

    let mut comment_colno_padding = 1;
    let mut there_is_coment = false;

    while end < line_length {
        let c = line[end];
        if c == b'\t' {
            end += 1;
            continue;
        }

        if c == b'#' || c == b';' {
            comment_colno_padding = end - 1;
            there_is_coment = true;
            break;
        }
        end += 1;
    }

    let mut content_end = end;

    // trim whitespace at the end of content
    while content_end > start && line[content_end - 1].is_ascii_whitespace() {
        content_end -= 1;
    }

    let mut comment = None;
    if there_is_coment {
        // it should be a comment
        comment = parse_inline_comment(line, line_length, comment_colno_padding, None);
    }

    let name = ByteStr::from(name);
    let content = ByteStr::from(&line[start..content_end]);
    save_directive(name, content, comment, data);
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        skip(data),
        fields(
            comment = %match &comment {
                Some(c) => format!("Some({:?})", crate::tracing::Utf8Slice(&c.content)),
                None => "None".to_string(),
            },
        )
    )
)]
fn save_directive<'a>(
    name: ByteStr<'a>,
    content: ByteStr<'a>,
    comment: Option<InlineComment<'a>>,
    data: &mut ParserTempData<'a>,
) {
    let content_len = content.chars_count();
    let name_length = name.chars_count();
    data.directives_group_nodes
        .push(DirectiveNode::Directive(Directive {
            name,
            content,
            comment,
            name_chars_count: name_length as u16,
            content_chars_count: content_len as u16,
        }));
    data.directives_group_max_name_content_len = data
        .directives_group_max_name_content_len
        .max((content_len + name_length) as u16);
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        fields(
            line = %format!("{:?}", crate::tracing::Utf8Slice(line)),
        )
    )
)]
#[inline]
fn parse_inline_comment<'a>(
    line: &'a [u8],
    line_length: usize,
    colno_padding: usize,
    from_comment_prefix: Option<CommentPrefix>,
) -> Option<InlineComment<'a>> {
    let (content_bytes, prefix) = if let Some(comment_prefix) = from_comment_prefix {
        (&line[colno_padding..line_length], comment_prefix)
    } else {
        // Use memchr2 to efficiently find comment markers
        let search_slice = &line[colno_padding..line_length];
        let pos = memchr::memchr2(b'#', b';', search_slice)?;
        let comment_prefix = CommentPrefix::from_byte(search_slice[pos]);
        let start = colno_padding + pos + 1;
        (&line[start..line_length], comment_prefix)
    };

    Some(InlineComment {
        content: ByteStr::from(content_bytes),
        prefix,
    })
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        skip(sink),
        fields(
            line = %format!("{:?}", crate::tracing::Utf8Slice(line)),
            data = %{
                let directives_count = data.directives_group_nodes.len();
                let entries_count = data.transaction_entries.len();
                format!("[directives={directives_count} entries={entries_count}]")
            }
        )
    )
)]
fn parse_single_line_comment_or_subdirective<'a, S: JournalSink<'a>>(
    line: &'a [u8],
    lineno: usize,
    data: &mut ParserTempData<'a>,
    sink: &mut S,
) -> Result<(), SyntaxError> {
    let mut is_subdirective = false;
    let mut comment_prefix = None;
    let mut end = 0;
    let line_length = line.len();

    while end < line_length {
        let c = line[end];
        if c == b'#' {
            comment_prefix = Some(CommentPrefix::Hash);
            end += 1;
            break;
        } else if c == b';' {
            comment_prefix = Some(CommentPrefix::Semicolon);
            end += 1;
            break;
        } else if !c.is_ascii_whitespace() {
            // if we're inside a directives group, is a subdirective
            if !data.directives_group_nodes.is_empty() {
                is_subdirective = true;
                break;
            }

            return Err(SyntaxError {
                message: format!("Unexpected character {:?}", c as char),
                lineno,
                colno_start: end + 1,
                colno_end: end + 2,
                expected: "'#', ';' or newline",
            });
        }
        end += 1;
    }

    let content_start = end;
    let end = line_length;

    let content = ByteStr::from(&line[content_start..end]);
    if let Some(prefix) = comment_prefix {
        let comment = IndentedComment {
            content,
            prefix,
            indent: (content_start - 1) as u16,
        };
        if data.directives_group_nodes.is_empty() {
            sink.single_line_comment(comment);
        } else if data.transaction_title_byte_start != 0 || data.transaction_title_byte_end != 0 {
            data.transaction_entries
                .push(TransactionNode::SingleLineComment(comment));
        } else {
            data.directives_group_nodes
                .push(DirectiveNode::SingleLineComment(comment));
        }
    } else if is_subdirective {
        data.directives_group_nodes
            .push(DirectiveNode::Subdirective(content));
    }

    Ok(())
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        skip(bytes, sink),
        fields(
            data = %{
                let multiline_comment_byte_start = data.multiline_comment_byte_start;
                let multiline_comment_byte_end = data.multiline_comment_byte_end;
                format!(
                    "[multiline_comment_byte_start={multiline_comment_byte_start} \
                      multiline_comment_byte_end={multiline_comment_byte_end}]"
                )
            }
        )
    )
)]
fn save_multiline_comment<'a, S: JournalSink<'a>>(
    data: &mut ParserTempData<'a>,
    sink: &mut S,
    bytes: &'a [u8],
    ended: bool,
) {
    let content =
        ByteStr::from(&bytes[data.multiline_comment_byte_start..data.multiline_comment_byte_end]);
    sink.multiline_comment(content, ended);
    data.multiline_comment_byte_start = 0;
    data.multiline_comment_byte_end = 0;
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        skip(sink),
        fields(
            data = %{
                let directives_count = data.directives_group_nodes.len();
                let directives_group_max_name_content_len = data.directives_group_max_name_content_len;
                format!(
                    "[directives={directives_count} \
                     directives_group_max_name_content_len={directives_group_max_name_content_len}]"
                )
            }
        )
    )
)]
fn save_directives_group_nodes<'a, S: JournalSink<'a>>(
    data: &mut ParserTempData<'a>,
    sink: &mut S,
) {
    sink.directives_group(
        &mut data.directives_group_nodes,
        data.directives_group_max_name_content_len,
    );
    data.directives_group_nodes.clear();
    data.directives_group_max_name_content_len = 0;
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        fields(
            line = %format!("{:?}", crate::tracing::Utf8Slice(line)),
            data = %{
                let first_entry_indent = data.first_entry_indent;
                let transaction_has_no_comment_entries = data.transaction_has_no_comment_entries;
                let entries_count = data.transaction_entries.len();
                format!(
                    "[first_entry_indent={first_entry_indent} \
                     transaction_has_no_comment_entries={transaction_has_no_comment_entries} \
                     entries={entries_count}]"
                )
            }
        )
    )
)]
fn parse_transaction_entry<'a>(line: &'a [u8], data: &mut ParserTempData<'a>) {
    let line_length = line.len();

    // indentation: a tab counts as 4 columns and any other whitespace as 1
    let mut indent: usize = 0;
    let mut end = 0;
    while end < line_length {
        let c = line[end];
        if c == b'\t' {
            indent += 4;
        } else if c.is_ascii_whitespace() {
            indent += 1;
        } else {
            break;
        }
        end += 1;
    }

    // the caller guarantees that the line is not whitespace only
    let Some(&first_char) = line.get(end) else {
        return;
    };

    if first_char == b';' || first_char == b'#' {
        // comment line inside the transaction
        //
        // if the first comment is indented with >=2 and first entry indent
        // is not setted, set it
        //
        // this is needed for transactions without entries, only comments
        if indent >= 2 && data.first_entry_indent == 0 {
            data.first_entry_indent = indent as u16;
        }
        data.transaction_entries
            .push(TransactionNode::SingleLineComment(IndentedComment {
                content: ByteStr::from(&line[end + 1..]),
                prefix: CommentPrefix::from_byte(first_char),
                indent: indent as u16,
            }));
        return;
    }

    // the entry name ends at two or more consecutive whitespaces (spaces or
    // tabs) or at the end of the line, a single tab is not a separator
    let entry_name_start = end;
    while end < line_length {
        if line[end].is_ascii_whitespace()
            && end + 1 < line_length
            && line[end + 1].is_ascii_whitespace()
        {
            break;
        }
        end += 1;
    }
    let mut entry_name_end = end;
    while entry_name_end > entry_name_start && line[entry_name_end - 1].is_ascii_whitespace() {
        entry_name_end -= 1;
    }

    let entry_name = ByteStr::from(&line[entry_name_start..entry_name_end]);

    if data.first_entry_indent == 0 {
        data.first_entry_indent = indent as u16;
    } else if !data.transaction_has_no_comment_entries {
        // if the first entry is a comment, the indent is not
        // properly setted so we need to set it here
        data.first_entry_indent = indent as u16;
    }
    // the value ends at a comment or at the end of the line
    let mut comment = None;
    let entry_value_end = match memchr::memchr2(b';', b'#', &line[end..]) {
        Some(pos) => {
            let prefix_pos = end + pos;
            comment = Some(InlineComment {
                content: ByteStr::from(&line[prefix_pos + 1..]),
                prefix: CommentPrefix::from_byte(line[prefix_pos]),
            });
            prefix_pos
        }
        None => line_length,
    };
    let mut entry_value_start = end;
    while entry_value_start < entry_value_end && line[entry_value_start].is_ascii_whitespace() {
        entry_value_start += 1;
    }

    let entry_value = &line[entry_value_start..entry_value_end];
    let EntryValue {
        amounts,
        separators,
    } = parse_entry_value(entry_value);
    // in ASCII, the most common case, characters are bytes, so the name and
    // the value don't need their characters counted
    let ascii = line[entry_name_start..entry_value_end].is_ascii();
    let entry = TransactionEntry {
        name_chars_count: if ascii {
            entry_name.len()
        } else {
            entry_name.chars_count()
        } as u16,
        name: entry_name,
        amounts_chars_counts: core::array::from_fn(|k| amounts[k].chars_counts(ascii)),
        amounts,
        separators,
        comment,
    };

    data.entry_widths.update(&entry);
    data.transaction_has_no_comment_entries = true;
    data.transaction_entries
        .push(TransactionNode::TransactionEntry(entry));
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        skip(data),
        fields(
            line = %format!("{:?}", crate::tracing::Utf8Slice(line)),
        )
    )
)]
fn parse_transaction_title<'a>(line: &'a [u8], data: &mut ParserTempData<'a>) {
    // '#' only opens a comment at the start of a line, so inside a
    // transaction title it is part of the description
    let comment_prefix_pos = memchr::memchr(b';', line);

    // the spaces before the comment or at the end are not part of the title
    let mut end = comment_prefix_pos.unwrap_or(line.len());
    while end > 0 && line[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    data.transaction_title_byte_end = data.transaction_title_byte_start + end;

    if let Some(pos) = comment_prefix_pos {
        data.transaction_title_comment = Some(InlineComment {
            content: ByteStr::from(&line[pos + 1..]),
            prefix: CommentPrefix::Semicolon,
        });
    }
}

#[inline(always)]
const fn is_date_char(c: u8) -> bool {
    c.is_ascii_digit() || c == b'-' || c == b'/' || c == b'.' || c == b'='
}

#[inline(always)]
fn trim_start_whitespace(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|c| !c.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    &bytes[start..]
}

/// Split a transaction title in its parts like hledger reads them (see
/// `transactionp`, `statusp` and `codep` in hledger's source): the date and
/// secondary date, followed by whitespace, an optional status mark, an
/// optional code in parentheses after whitespace, and the description.
///
/// Titles that don't start with a date followed by whitespace, like the
/// ones of periodic transactions and auto posting rules, are kept as is.
fn split_transaction_title(title: &[u8]) -> TransactionTitle<'_> {
    let date_end = title
        .iter()
        .position(|&c| !is_date_char(c))
        .unwrap_or(title.len());
    if !title.first().is_some_and(u8::is_ascii_digit)
        || (date_end < title.len() && !title[date_end].is_ascii_whitespace())
    {
        return TransactionTitle {
            date: ByteStr::from(title),
            status: None,
            code: None,
            description: ByteStr::from(&title[title.len()..]),
        };
    }

    let mut rest = trim_start_whitespace(&title[date_end..]);

    // a code needs whitespace before it, so after a status mark followed by
    // `(` there is no code and the description must stay next to the mark
    let mut status = None;
    if rest.get(1) != Some(&b'(') {
        status = match rest.first() {
            Some(b'*') => Some(TransactionStatus::Cleared),
            Some(b'!') => Some(TransactionStatus::Pending),
            _ => None,
        };
        if status.is_some() {
            rest = trim_start_whitespace(&rest[1..]);
        }
    }

    // without the closing parenthesis hledger raises an error, so keep it
    // in the description
    let mut code = None;
    if rest.first() == Some(&b'(') {
        if let Some(close) = memchr::memchr(b')', rest) {
            code = Some(ByteStr::from(&rest[..=close]));
            rest = trim_start_whitespace(&rest[close + 1..]);
        }
    }

    TransactionTitle {
        date: ByteStr::from(&title[..date_end]),
        status,
        code,
        description: ByteStr::from(rest),
    }
}

#[cfg_attr(
    any(test, feature = "tracing"),
    tracing::instrument(
        level = "trace",
        skip(bytes, sink),
        fields(
            data = %{
                let transaction_title_byte_start = data.transaction_title_byte_start;
                let transaction_title_byte_end = data.transaction_title_byte_end;
                let entries_count = data.transaction_entries.len();
                format!(
                    "[transaction_title_byte_start={transaction_title_byte_start} \
                     transaction_title_byte_end={transaction_title_byte_end} \
                     entries={entries_count}]"
                )
            }
        )
    )
)]
fn save_transaction<'a, S: JournalSink<'a>>(
    data: &mut ParserTempData<'a>,
    sink: &mut S,
    bytes: &'a [u8],
) {
    let title = split_transaction_title(
        &bytes[data.transaction_title_byte_start..data.transaction_title_byte_end],
    );
    sink.transaction(
        title,
        data.transaction_title_comment.take(),
        &mut data.transaction_entries,
        data.first_entry_indent,
        core::mem::take(&mut data.entry_widths),
    );
    data.transaction_entries.clear();
    data.transaction_title_byte_start = 0;
    data.transaction_title_byte_end = 0;
    data.transaction_has_no_comment_entries = false;
    data.first_entry_indent = 0;
}

#[inline(always)]
const fn is_directive_delimiter(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// Extremely performant function to check if a line starts with a directive
/// and return the name of the directive.
///
/// Supposes that:
///
/// - line is not empty
#[inline]
unsafe fn maybe_start_with_directive(line: &[u8]) -> Option<&[u8]> {
    /*
        "account "
        "commodity "
        "decimal-mark "
        "payee " (x)
        "tag "
        "include "
        "P "
        "apply account"
        "D "
        "Y "
                                 // other Ledger directives
        "apply fixed"
        "apply tag"
        "assert "
        "capture "
        "check "
        "define "
        "bucket / A "
        "end apply fixed"
        "end apply tag"
        "end apply year"
        "end tag"
        "eval "
        "expr "
        "python "
        "value "
        "--command-line-flags"  // longest directive, 20 chars
    */
    let l = line;
    let line_length = l.len();

    if line_length < 2 {
        return None;
    }

    let first_char = *l.get_unchecked(0);

    // "P ", "D ", "Y "
    if (first_char == b'P' || first_char == b'D' || first_char == b'Y')
        && *l.get_unchecked(1) == b' '
    {
        return Some(&line[0..1]);
    }

    if line_length < 4 {
        return None;
    }

    // "tag "
    if first_char == b't'
        && *l.get_unchecked(1) == b'a'
        && *l.get_unchecked(2) == b'g'
        && *l.get_unchecked(3) == b' '
    {
        return Some(&line[0..3]);
    }

    if line_length < 5 {
        return None;
    }

    // Group by first letter: 'e' for "expr", "eval", "end..."
    if first_char == b'e' {
        // "expr " / "eval "
        if (*l.get_unchecked(1) == b'x'
            && *l.get_unchecked(2) == b'p'
            && *l.get_unchecked(3) == b'r'
            && *l.get_unchecked(4) == b' ')
            || (*l.get_unchecked(1) == b'v'
                && *l.get_unchecked(2) == b'a'
                && *l.get_unchecked(3) == b'l'
                && *l.get_unchecked(4) == b' ')
        {
            return Some(&line[0..4]);
        }

        if line_length >= 7
            && *l.get_unchecked(1) == b'n'
            && *l.get_unchecked(2) == b'd'
            && *l.get_unchecked(3) == b' '
        {
            // "end tag"
            if *l.get_unchecked(4) == b't'
                && *l.get_unchecked(5) == b'a'
                && *l.get_unchecked(6) == b'g'
            {
                return Some(&line[0..7]);
            }

            if line_length >= 13
                && *l.get_unchecked(4) == b'a'
                && *l.get_unchecked(5) == b'p'
                && *l.get_unchecked(6) == b'p'
                && *l.get_unchecked(7) == b'l'
                && *l.get_unchecked(8) == b'y'
                && is_directive_delimiter(*l.get_unchecked(9))
            {
                // "end apply tag"
                if *l.get_unchecked(10) == b't'
                    && *l.get_unchecked(11) == b'a'
                    && *l.get_unchecked(12) == b'g'
                {
                    return Some(&line[0..13]);
                }

                // "end apply year"
                if line_length >= 14
                    && *l.get_unchecked(10) == b'y'
                    && *l.get_unchecked(11) == b'e'
                    && *l.get_unchecked(12) == b'a'
                    && *l.get_unchecked(13) == b'r'
                {
                    return Some(&line[0..14]);
                }

                // "end apply fixed"
                if line_length >= 15
                    && *l.get_unchecked(10) == b'f'
                    && *l.get_unchecked(11) == b'i'
                    && *l.get_unchecked(12) == b'x'
                    && *l.get_unchecked(13) == b'e'
                    && *l.get_unchecked(14) == b'd'
                {
                    return Some(&line[0..15]);
                }
            }
        }
    }

    if line_length < 6 {
        return None;
    }

    // Group by first letter: 'p' for "payee", "python"
    if first_char == b'p' {
        // "payee "
        if *l.get_unchecked(1) == b'a'
            && *l.get_unchecked(2) == b'y'
            && *l.get_unchecked(3) == b'e'
            && *l.get_unchecked(4) == b'e'
            && is_directive_delimiter(*l.get_unchecked(5))
        {
            return Some(&line[0..5]);
        }

        // "python "
        if line_length >= 7
            && *l.get_unchecked(1) == b'y'
            && *l.get_unchecked(2) == b't'
            && *l.get_unchecked(3) == b'h'
            && *l.get_unchecked(4) == b'o'
            && *l.get_unchecked(5) == b'n'
            && is_directive_delimiter(*l.get_unchecked(6))
        {
            return Some(&line[0..6]);
        }
    }

    // "value "
    if first_char == b'v'
        && *l.get_unchecked(1) == b'a'
        && *l.get_unchecked(2) == b'l'
        && *l.get_unchecked(3) == b'u'
        && *l.get_unchecked(4) == b'e'
        && is_directive_delimiter(*l.get_unchecked(5))
    {
        return Some(&line[0..5]);
    }

    if line_length < 7 {
        return None;
    }

    // Group by first letter: 'd' for "define", "decimal-mark"
    if first_char == b'd' && *l.get_unchecked(1) == b'e' {
        // "define "
        if *l.get_unchecked(2) == b'f'
            && *l.get_unchecked(3) == b'i'
            && *l.get_unchecked(4) == b'n'
            && *l.get_unchecked(5) == b'e'
            && is_directive_delimiter(*l.get_unchecked(6))
        {
            return Some(&line[0..6]);
        }

        // "decimal-mark "
        if line_length >= 13
            && *l.get_unchecked(2) == b'c'
            && *l.get_unchecked(3) == b'i'
            && *l.get_unchecked(4) == b'm'
            && *l.get_unchecked(5) == b'a'
            && *l.get_unchecked(6) == b'l'
            && *l.get_unchecked(7) == b'-'
            && *l.get_unchecked(8) == b'm'
            && *l.get_unchecked(9) == b'a'
            && *l.get_unchecked(10) == b'r'
            && *l.get_unchecked(11) == b'k'
            && is_directive_delimiter(*l.get_unchecked(12))
        {
            return Some(&line[0..12]);
        }
    }

    if line_length < 8 {
        return None;
    }

    // Group by first letter: 'a' for "account", "assert", "apply..."
    if first_char == b'a' {
        // "account "
        if *l.get_unchecked(1) == b'c'
            && *l.get_unchecked(2) == b'c'
            && *l.get_unchecked(3) == b'o'
            && *l.get_unchecked(4) == b'u'
            && *l.get_unchecked(5) == b'n'
            && *l.get_unchecked(6) == b't'
            && is_directive_delimiter(*l.get_unchecked(7))
        {
            return Some(&line[0..7]);
        }

        // "assert "
        if *l.get_unchecked(1) == b's'
            && *l.get_unchecked(2) == b's'
            && *l.get_unchecked(3) == b'e'
            && *l.get_unchecked(4) == b'r'
            && *l.get_unchecked(5) == b't'
            && is_directive_delimiter(*l.get_unchecked(6))
        {
            return Some(&line[0..6]);
        }

        // "apply..."
        if line_length >= 9
            && *l.get_unchecked(1) == b'p'
            && *l.get_unchecked(2) == b'p'
            && *l.get_unchecked(3) == b'l'
            && *l.get_unchecked(4) == b'y'
            && is_directive_delimiter(*l.get_unchecked(5))
        {
            // "apply tag"
            if *l.get_unchecked(6) == b't'
                && *l.get_unchecked(7) == b'a'
                && *l.get_unchecked(8) == b'g'
            {
                return Some(&line[0..9]);
            }

            // "apply fixed"
            if line_length >= 11
                && *l.get_unchecked(6) == b'f'
                && *l.get_unchecked(7) == b'i'
                && *l.get_unchecked(8) == b'x'
                && *l.get_unchecked(9) == b'e'
                && *l.get_unchecked(10) == b'd'
            {
                return Some(&line[0..11]);
            }

            // "apply account"
            if line_length >= 13
                && *l.get_unchecked(6) == b'a'
                && *l.get_unchecked(7) == b'c'
                && *l.get_unchecked(8) == b'c'
                && *l.get_unchecked(9) == b'o'
                && *l.get_unchecked(10) == b'u'
                && *l.get_unchecked(11) == b'n'
                && *l.get_unchecked(12) == b't'
            {
                return Some(&line[0..13]);
            }
        }
    }

    // Group by first letter: 'c' for "capture", "commodity", "check"
    if first_char == b'c' {
        // "capture "
        if *l.get_unchecked(1) == b'a'
            && *l.get_unchecked(2) == b'p'
            && *l.get_unchecked(3) == b't'
            && *l.get_unchecked(4) == b'u'
            && *l.get_unchecked(5) == b'r'
            && *l.get_unchecked(6) == b'e'
            && is_directive_delimiter(*l.get_unchecked(7))
        {
            return Some(&line[0..7]);
        }

        // "check "
        if *l.get_unchecked(1) == b'h'
            && *l.get_unchecked(2) == b'e'
            && *l.get_unchecked(3) == b'c'
            && *l.get_unchecked(4) == b'k'
            && is_directive_delimiter(*l.get_unchecked(5))
        {
            return Some(&line[0..5]);
        }

        // "commodity "
        if line_length >= 10
            && *l.get_unchecked(1) == b'o'
            && *l.get_unchecked(2) == b'm'
            && *l.get_unchecked(3) == b'm'
            && *l.get_unchecked(4) == b'o'
            && *l.get_unchecked(5) == b'd'
            && *l.get_unchecked(6) == b'i'
            && *l.get_unchecked(7) == b't'
            && *l.get_unchecked(8) == b'y'
            && is_directive_delimiter(*l.get_unchecked(9))
        {
            return Some(&line[0..9]);
        }
    }

    // "include "
    if first_char == b'i'
        && *l.get_unchecked(1) == b'n'
        && *l.get_unchecked(2) == b'c'
        && *l.get_unchecked(3) == b'l'
        && *l.get_unchecked(4) == b'u'
        && *l.get_unchecked(5) == b'd'
        && *l.get_unchecked(6) == b'e'
        && is_directive_delimiter(*l.get_unchecked(7))
    {
        return Some(&line[0..7]);
    }

    if line_length < 11 {
        return None;
    }

    // "bucket / A "
    if first_char == b'b'
        && *l.get_unchecked(1) == b'u'
        && *l.get_unchecked(2) == b'c'
        && *l.get_unchecked(3) == b'k'
        && *l.get_unchecked(4) == b'e'
        && *l.get_unchecked(5) == b't'
        && is_directive_delimiter(*l.get_unchecked(6))
        && *l.get_unchecked(7) == b'/'
        && is_directive_delimiter(*l.get_unchecked(8))
        && *l.get_unchecked(9) == b'A'
        && is_directive_delimiter(*l.get_unchecked(10))
    {
        return Some(&line[0..10]);
    }

    if line_length < 20 {
        return None;
    }

    // "--command-line-flags"
    if first_char == b'-'
        && *l.get_unchecked(1) == b'-'
        && *l.get_unchecked(2) == b'c'
        && *l.get_unchecked(3) == b'o'
        && *l.get_unchecked(4) == b'm'
        && *l.get_unchecked(5) == b'm'
        && *l.get_unchecked(6) == b'a'
        && *l.get_unchecked(7) == b'n'
        && *l.get_unchecked(8) == b'd'
        && *l.get_unchecked(9) == b'-'
        && *l.get_unchecked(10) == b'l'
        && *l.get_unchecked(11) == b'i'
        && *l.get_unchecked(12) == b'n'
        && *l.get_unchecked(13) == b'e'
        && *l.get_unchecked(14) == b'-'
        && *l.get_unchecked(15) == b'f'
        && *l.get_unchecked(16) == b'l'
        && *l.get_unchecked(17) == b'a'
        && *l.get_unchecked(18) == b'g'
        && *l.get_unchecked(19) == b's'
    {
        return Some(&line[0..20]);
    }

    None
}

/// Parts of an entry value
///
/// A value can consist of one of the following:
///
/// - `N`  (amount)
/// - `N @ N`         (price per unit cost)
/// - `N @@ N`        (total price cost)
/// - `N sep N`       (balance assertion)
/// - `  = N`         (balance assignment)
/// - `N @ N sep N`   (price per unit cost and balance assertion)
/// - `N @@ N sep N`  (total price cost and balance assertion)
/// - `N sep N @ N`   (balance assertion and price per unit cost)
/// - `N sep N @@ N`  (balance assertion and total price cost)
///
/// Where:
///
/// - `N` is a number and optional commodity.
/// - `sep` is either `=`, `==` or `==*`.
/// - Rest of characters are literals.
///
/// In order to format the transaction entries, we must extract each part of the value
/// with their size in unit and decimal parts.
pub(crate) struct EntryValue<'a> {
    pub amounts: [EntryAmount<'a>; 3],
    pub separators: [ByteStr<'a>; 2],
}

/// Range of bytes of an entry value
#[derive(Clone, Copy, Default)]
struct Span {
    start: usize,
    end: usize,
}

impl Span {
    #[inline(always)]
    fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Extend the span until the byte at `index`, starting it there if empty
    #[inline(always)]
    fn extend_to(&mut self, index: usize) {
        if self.is_empty() {
            self.start = index;
        }
        self.end = index + 1;
    }

    /// Exclude trailing whitespace from the span
    #[inline(always)]
    fn trim_end(&mut self, value: &[u8]) {
        while self.end > self.start && value[self.end - 1].is_ascii_whitespace() {
            self.end -= 1;
        }
    }
}

/// What is being parsed of an entry value
#[derive(Clone, Copy)]
enum EntryValuePhase {
    /// Commodity, sign or anything before the number of an amount
    CommodityBefore,
    /// Number of an amount
    Number,
    /// Commodity or anything after the number of an amount
    CommodityAfter,
    /// Separator after an amount (`@`, `@@`, `=`, `==`, `==*`...)
    Separator,
}

#[inline(always)]
const fn is_number_char(c: u8) -> bool {
    c.is_ascii_digit() || c == b'.' || c == b','
}

#[inline(always)]
const fn is_separator_char(c: u8) -> bool {
    c == b'@' || c == b'*' || c == b'='
}

/// Split an entry value in up to three amounts, the separators between them,
/// and each amount in the part before its decimals and the rest.
pub(crate) fn parse_entry_value(value: &[u8]) -> EntryValue<'_> {
    use EntryValuePhase::*;

    let mut amounts = [Span::default(); 3];
    let mut separators = [Span::default(); 2];
    // index of the current amount, or of the next one in the `Separator` phase
    let mut n = 0;
    let mut phase = CommodityBefore;
    let mut quoted = false;
    let mut spaces_in_a_row = 0u32;

    for (i, &c) in value.iter().enumerate() {
        match phase {
            CommodityBefore => {
                if c.is_ascii_whitespace() {
                    spaces_in_a_row += 1;
                    if !quoted && spaces_in_a_row > 1 {
                        // two whitespaces end an amount without number
                        n += 1;
                        phase = Separator;
                    }
                } else if is_number_char(c) {
                    amounts[n].extend_to(i);
                    phase = Number;
                    quoted = false;
                } else {
                    amounts[n].extend_to(i);
                    if c == b'"' {
                        // the closing quote of a commodity starts the number
                        if quoted {
                            phase = Number;
                        }
                        quoted = true;
                    }
                }
            }
            Number => {
                if is_number_char(c) {
                    amounts[n].extend_to(i);
                } else if c.is_ascii_whitespace() {
                    phase = CommodityAfter;
                } else if is_separator_char(c) {
                    separators[n].extend_to(i);
                    n += 1;
                    phase = Separator;
                } else {
                    amounts[n].extend_to(i);
                    // only in the second amount a quote just after the
                    // number opens a quoted commodity
                    if c == b'"' && n == 1 {
                        quoted = true;
                    }
                    phase = CommodityAfter;
                }
            }
            CommodityAfter => {
                if quoted {
                    amounts[n].extend_to(i);
                    if c == b'"' {
                        n += 1;
                        phase = Separator;
                        quoted = false;
                    }
                } else if c.is_ascii_whitespace() {
                    n += 1;
                    phase = Separator;
                } else if is_separator_char(c) {
                    separators[n].extend_to(i);
                    n += 1;
                    phase = Separator;
                } else {
                    amounts[n].extend_to(i);
                    if c == b'"' {
                        quoted = true;
                    }
                }
            }
            Separator => {
                if is_separator_char(c) {
                    separators[n - 1].extend_to(i);
                } else if !c.is_ascii_whitespace() {
                    if n == 2 {
                        // the last amount takes the rest of the value, so
                        // unexpected content after it is not lost
                        amounts[2] = Span {
                            start: i,
                            end: value.len(),
                        };
                        break;
                    }
                    // the first byte of the second amount is not classified
                    amounts[n].extend_to(i);
                    phase = CommodityBefore;
                    spaces_in_a_row = 0;
                }
            }
        }
    }

    for amount in &mut amounts {
        amount.trim_end(value);
    }

    EntryValue {
        amounts: amounts.map(|span| {
            let (before_decimals, after_decimals) =
                split_value_in_before_decimals_after_decimals(&value[span.start..span.end]);
            EntryAmount {
                before_decimals: ByteStr::from(before_decimals),
                after_decimals: ByteStr::from(after_decimals),
            }
        }),
        separators: separators.map(|span| ByteStr::from(&value[span.start..span.end])),
    }
}

#[inline(always)]
fn split_value_in_before_decimals_after_decimals(value: &[u8]) -> (&[u8], &[u8]) {
    // Use memchr2 for faster decimal point search (rightmost position)
    if let Some(pos) = memchr::memrchr2(b'.', b',', value) {
        let after = &value[pos + 1..];
        // Fast path: check for thousands separator (3 digits after decimal)
        // Use unsafe for faster bounds-checked access since we know the length
        if after.len() == 3
            && unsafe {
                after.get_unchecked(0).is_ascii_digit()
                    && after.get_unchecked(1).is_ascii_digit()
                    && after.get_unchecked(2).is_ascii_digit()
            }
        {
            return (value, &[]);
        }
        let before = &value[..pos];
        let after = &value[pos..];
        return (before, after);
    }

    // Find the first non-numeric character using iterator
    let idx = value
        .iter()
        .position(|&c| !(c.is_ascii_digit() || c == b',' || c == b'.' || c == b'-' || c == b'+'))
        .unwrap_or(value.len());

    let (before, after) = value.split_at(idx);
    if before.is_empty() && !after.is_empty() {
        // SAFETY: We just checked that after is not empty
        if unsafe { *after.get_unchecked(after.len() - 1) }.is_ascii_digit() {
            // case $-1
            (after, before)
        } else {
            // case $453534€
            let trailing_non_digits = after
                .iter()
                .rev()
                .position(|&c| c.is_ascii_digit())
                .unwrap_or(after.len());
            let (before, after) = value.split_at(value.len() - trailing_non_digits);
            (before, after)
        }
    } else {
        (before, after)
    }
}

#[cfg(test)]
mod test {
    use super::{parse_entry_value, split_value_in_before_decimals_after_decimals};

    #[test]
    fn test_split_value_in_before_decimals_after_decimals() {
        let (before, after) = split_value_in_before_decimals_after_decimals("1000.50€".as_bytes());
        assert_eq!(before, b"1000");
        assert_eq!(after, ".50€".as_bytes());

        let (before, after) = split_value_in_before_decimals_after_decimals(b"2000,75 USD");
        assert_eq!(before, b"2000");
        assert_eq!(after, b",75 USD");

        let (before, after) = split_value_in_before_decimals_after_decimals(b"3000 JPY");
        assert_eq!(before, b"3000");
        assert_eq!(after, b" JPY");

        let (before, after) = split_value_in_before_decimals_after_decimals(b"4000");
        assert_eq!(before, b"4000");
        assert_eq!(after, b"");

        let (before, after) = split_value_in_before_decimals_after_decimals(b"4000.");
        assert_eq!(before, b"4000");
        assert_eq!(after, b".");

        let (before, after) = split_value_in_before_decimals_after_decimals(b"5,000");
        assert_eq!(before, b"5,000");
        assert_eq!(after, b"");

        let (before, after) = split_value_in_before_decimals_after_decimals("$-1".as_bytes());
        assert_eq!(before, "$-1".as_bytes());
        assert_eq!(after, b"");

        let (before, after) =
            split_value_in_before_decimals_after_decimals("$-100000000000,000000000".as_bytes());
        assert_eq!(before, "$-100000000000".as_bytes());
        assert_eq!(after, b",000000000");

        let (before, after) = split_value_in_before_decimals_after_decimals("100€".as_bytes());
        assert_eq!(before, b"100");
        assert_eq!(after, "€".as_bytes());

        let (before, after) = split_value_in_before_decimals_after_decimals(b"0 gold");
        assert_eq!(before, b"0");
        assert_eq!(after, b" gold");

        let (before, after) =
            split_value_in_before_decimals_after_decimals(b"0 \"Chocolate Frogs\"");
        assert_eq!(before, b"0");
        assert_eq!(after, b" \"Chocolate Frogs\"");

        let (before, after) =
            split_value_in_before_decimals_after_decimals("$56424324€".as_bytes());
        assert_eq!(before, "$56424324".as_bytes());
        assert_eq!(after, "€".as_bytes());

        let (before, after) = split_value_in_before_decimals_after_decimals(b"-10 gold");
        assert_eq!(before, b"-10");
        assert_eq!(after, b" gold");

        let (before, after) = split_value_in_before_decimals_after_decimals(b"2.0 AAAA");
        assert_eq!(before, b"2");
        assert_eq!(after, b".0 AAAA");

        let (before, after) = split_value_in_before_decimals_after_decimals("$1.50".as_bytes());
        assert_eq!(before, "$1".as_bytes());
        assert_eq!(after, b".50");
    }

    #[test]
    fn test_entry_value_parser_stock_lot() {
        let p = parse_entry_value("0.0 AAAA  =  2.0 AAAA  @   $1.50".as_bytes());

        assert_eq!(p.amounts[0].before_decimals, "0".as_bytes().into());
        assert_eq!(p.amounts[0].after_decimals, ".0 AAAA".as_bytes().into());
        assert_eq!(p.separators[0], "=".as_bytes().into());
        assert_eq!(p.amounts[1].before_decimals, "2".as_bytes().into());
        assert_eq!(p.amounts[1].after_decimals, ".0 AAAA".as_bytes().into());
        assert_eq!(p.separators[1], "@".as_bytes().into());
        assert_eq!(p.amounts[2].before_decimals, "$1".as_bytes().into());
        assert_eq!(p.amounts[2].after_decimals, ".50".as_bytes().into());
    }

    #[test]
    fn test_entry_value_parser_chocolate_balance() {
        let p = parse_entry_value(br#"0 "Chocolate Frogs"  =       3 "Chocolate Frogs""#);

        assert_eq!(p.amounts[0].before_decimals, "0".as_bytes().into());
        assert_eq!(
            p.amounts[0].after_decimals,
            " \"Chocolate Frogs\"".as_bytes().into()
        );
        assert_eq!(p.separators[0], "=".as_bytes().into());
        assert_eq!(p.amounts[1].before_decimals, "3".as_bytes().into());
        assert_eq!(
            p.amounts[1].after_decimals,
            " \"Chocolate Frogs\"".as_bytes().into()
        );
        assert_eq!(p.separators[1], "".as_bytes().into());
        assert_eq!(p.amounts[2].before_decimals, "".as_bytes().into());
        assert_eq!(p.amounts[2].after_decimals, "".as_bytes().into());
    }

    #[test]
    fn test_entry_value_parser_third_part_with_extra_spaces() {
        let p = parse_entry_value(b"1 USD  @   $1.50   ");

        assert_eq!(p.amounts[0].before_decimals, "1".as_bytes().into());
        assert_eq!(p.amounts[0].after_decimals, " USD".as_bytes().into());
        assert_eq!(p.separators[0], "@".as_bytes().into());
        assert_eq!(p.amounts[1].before_decimals, "$1".as_bytes().into());
        assert_eq!(p.amounts[1].after_decimals, ".50".as_bytes().into());
        assert_eq!(p.separators[1], "".as_bytes().into());
        assert_eq!(p.amounts[2].before_decimals, "".as_bytes().into());
        assert_eq!(p.amounts[2].after_decimals, "".as_bytes().into());
    }
}
