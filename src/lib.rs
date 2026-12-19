#![cfg_attr(not(feature = "std"), no_std)]
// Performance-focused clippy lints to catch common performance issues
#![warn(clippy::perf)]
#![warn(clippy::missing_inline_in_public_items)]
#![warn(clippy::large_types_passed_by_value)]
#![warn(clippy::inefficient_to_string)]
#![warn(clippy::clone_on_ref_ptr)]

#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(not(feature = "std"))]
pub(crate) use alloc::{boxed::Box, format, string::String, vec::Vec};

#[cfg(feature = "std")]
pub(crate) use std::{boxed::Box, format, string::String, vec::Vec};

mod byte_str;
#[doc(hidden)]
#[cfg(feature = "cli")]
pub mod cli;
#[cfg(feature = "cli")]
pub mod file_path;
mod formatter;
mod parser;
#[cfg(any(test, feature = "tracing"))]
mod tracing;

pub use formatter::FormatJournalOptions;
pub use parser::errors::SyntaxError;

/// Format an hledger journal string file content as a String.
#[inline]
pub fn format_journal(content: &str) -> Result<String, SyntaxError> {
    let buffer = format_journal_bytes(content.as_bytes())?;
    Ok(formatted_bytes_into_string(buffer))
}

/// Format an hledger journal string file content as a String with specified options.
#[inline]
pub fn format_journal_with_options(
    content: &str,
    options: formatter::FormatJournalOptions,
) -> Result<String, SyntaxError> {
    let merged_options = options.with_estimated_length(content.len());
    let formatted_bytes = formatter::format_bytes(content.as_bytes(), &merged_options)?;
    Ok(formatted_bytes_into_string(formatted_bytes))
}

/// Convert the output of formatting valid UTF-8 content into a string,
/// without validating it again in release builds.
#[inline]
fn formatted_bytes_into_string(formatted: Vec<u8>) -> String {
    debug_assert!(
        core::str::from_utf8(&formatted).is_ok(),
        "formatter should only produce valid UTF-8"
    );
    // SAFETY: the formatted content is valid UTF-8 when the input is, as the
    // formatter only writes:
    // 1. Slices of the input, which the parser only cuts next to ASCII bytes
    //    (newlines, whitespaces, comment prefixes, digits, separators...), at
    //    the start or at the end of the input. ASCII bytes are never part of
    //    multibyte characters, so these cuts are at character boundaries.
    // 2. ASCII bytes (spaces, newlines, comment prefixes, `comment` and
    //    `end comment` keywords).
    unsafe { String::from_utf8_unchecked(formatted) }
}

/// Format an hledger journal file content as bytes.
#[inline]
pub fn format_journal_bytes(content: &[u8]) -> Result<Vec<u8>, SyntaxError> {
    let opts = formatter::FormatJournalOptions::new().with_estimated_length(content.len());
    formatter::format_bytes(content, &opts)
}

/// Format an hledger journal file content as bytes with specified options.
#[inline]
pub fn format_journal_bytes_with_options(
    content: &[u8],
    options: formatter::FormatJournalOptions,
) -> Result<Vec<u8>, SyntaxError> {
    let merged_options = options.with_estimated_length(content.len());
    formatter::format_bytes(content, &merged_options)
}

#[cfg(feature = "bench")]
#[inline]
pub fn format_parsed_journal(parsed: &parser::JournalFile) -> Result<Vec<u8>, SyntaxError> {
    let format_opts = formatter::FormatJournalOptions::new();
    let formatted = formatter::format_content_with_options(parsed, &format_opts);
    Ok(formatted)
}

#[cfg(feature = "bench")]
pub use parser::parse_content;
