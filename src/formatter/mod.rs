#[cfg(test)]
mod tests;
use crate::Vec;

use crate::parser::{
    Directive, DirectiveNode, EntryWidths, IndentedComment, JournalCstNode, JournalFile,
    TransactionEntry, TransactionNode,
};

pub struct FormatJournalOptions {
    estimated_length: usize,
    entry_spacing: usize,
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
}

#[cfg(test)]
fn format_content(nodes: &JournalFile) -> Vec<u8> {
    format_content_with_options(nodes, &FormatJournalOptions::default())
}

pub(crate) fn format_content_with_options(
    nodes: &JournalFile,
    opts: &FormatJournalOptions,
) -> Vec<u8> {
    let mut buffer = Vec::with_capacity(opts.estimated_length);
    format_nodes(nodes, &mut buffer, opts.entry_spacing);
    buffer
}

fn format_nodes(nodes: &JournalFile, buffer: &mut Vec<u8>, entry_spacing: usize) {
    #[cfg(any(test, feature = "tracing"))]
    {
        let span = tracing::span!(tracing::Level::TRACE, "format_nodes");
        let _enter = span.enter();
        tracing::trace!("nodes={:#?}", nodes);
    }

    for node in nodes {
        match node {
            JournalCstNode::SingleLineComment(IndentedComment {
                content,
                prefix,
                indent,
                ..
            }) => {
                push_spaces(buffer, *indent as usize);
                buffer.push(*prefix as u8);
                buffer.extend_from_slice(content);
                buffer.push(b'\n');
            }
            JournalCstNode::EmptyLine => {
                buffer.push(b'\n');
            }
            JournalCstNode::MultilineComment { content, ended } => {
                buffer.extend_from_slice(b"comment\n");
                buffer.extend_from_slice(content);
                if !content.is_empty() && !content.ends_with(b"\n") {
                    // not ended comment at the end of content without newline
                    buffer.push(b'\n');
                }
                if *ended {
                    buffer.extend_from_slice(b"end comment\n");
                }
            }
            JournalCstNode::DirectivesGroup {
                nodes,
                max_name_content_len,
                ..
            } => {
                for node in nodes {
                    match node {
                        DirectiveNode::Directive(Directive {
                            name,
                            content,
                            comment,
                            name_chars_count,
                            content_chars_count,
                            ..
                        }) => {
                            buffer.extend_from_slice(name);
                            buffer.push(b' ');
                            buffer.extend_from_slice(content);

                            if let Some(comment) = comment {
                                push_spaces(
                                    buffer,
                                    2 + *max_name_content_len as usize
                                        - *name_chars_count as usize
                                        - *content_chars_count as usize,
                                );
                                buffer.push(comment.prefix as u8);
                                buffer.extend_from_slice(&comment.content);
                            }
                            buffer.push(b'\n');
                        }
                        DirectiveNode::Subdirective(content) => {
                            push_spaces(buffer, 2);
                            buffer.extend_from_slice(content);
                            buffer.push(b'\n');
                        }
                        DirectiveNode::SingleLineComment(IndentedComment {
                            content,
                            prefix,
                            ..
                        }) => {
                            push_spaces(buffer, *max_name_content_len as usize + 3);
                            buffer.push(*prefix as u8);
                            buffer.extend_from_slice(content);
                            buffer.push(b'\n');
                        }
                    }
                }
            }
            JournalCstNode::Transaction {
                title,
                title_comment,
                entries,
                first_entry_indent,
                widths,
            } => {
                buffer.extend_from_slice(title);
                if let Some(comment) = title_comment {
                    push_spaces(buffer, 2);
                    buffer.push(comment.prefix as u8);
                    buffer.extend_from_slice(&comment.content);
                }
                buffer.push(b'\n');

                // Cache title_chars_count outside the loop since title doesn't change
                let title_chars_count = title.chars_count();

                for entry in entries {
                    match entry {
                        TransactionNode::TransactionEntry(e) => {
                            let line_start = buffer.len();
                            extend_entry(buffer, e, *first_entry_indent, widths, entry_spacing);

                            if let Some(ref comment) = e.comment {
                                // align the comment after the widest rest of the last amount
                                let last = if !e.separators[1].is_empty() {
                                    2
                                } else if !e.separators[0].is_empty() {
                                    1
                                } else {
                                    0
                                };
                                let comment_separation = entry_spacing
                                    + widths.amounts[last].1 as usize
                                    - e.amounts_chars_counts[last].1 as usize;

                                let entry_line_chars_count =
                                    crate::byte_str::utf8_chars_count(&buffer[line_start..]);
                                let n_spaces = if title_chars_count + 2 > entry_line_chars_count + 2
                                {
                                    title_chars_count + 2 - entry_line_chars_count
                                } else {
                                    comment_separation
                                };
                                push_spaces(buffer, n_spaces);
                                buffer.push(comment.prefix as u8);
                                buffer.extend_from_slice(&comment.content);
                            }
                            buffer.push(b'\n');
                        }
                        TransactionNode::SingleLineComment(IndentedComment {
                            content,
                            prefix,
                            ..
                        }) => {
                            push_spaces(buffer, *first_entry_indent as usize);
                            buffer.push(*prefix as u8);
                            buffer.extend_from_slice(content);
                            buffer.push(b'\n');
                        }
                    }
                }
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
