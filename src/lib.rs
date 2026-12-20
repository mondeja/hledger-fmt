#![cfg_attr(not(any(feature = "std", test)), no_std)]
// Performance-focused clippy lints to catch common performance issues
#![warn(clippy::perf)]
#![warn(clippy::missing_inline_in_public_items)]
#![warn(clippy::large_types_passed_by_value)]
#![warn(clippy::inefficient_to_string)]
#![warn(clippy::clone_on_ref_ptr)]

#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(not(feature = "std"))]
pub(crate) use alloc::{borrow::Cow, format, string::String, vec::Vec};

#[cfg(feature = "std")]
pub(crate) use std::{borrow::Cow, format, string::String, vec::Vec};

/// Value of a configuration environment variable, read at compile time and,
/// with the `env` feature, at run time, which takes precedence, or a default
/// value. Values that can't be parsed are ignored.
macro_rules! env_config {
    ($name:literal, $default:expr) => {{
        let compile_time_value = option_env!($name)
            .and_then(|value| value.parse().ok())
            .unwrap_or($default);

        #[cfg(feature = "env")]
        let value = ::std::env::var($name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(compile_time_value);

        #[cfg(not(feature = "env"))]
        let value = compile_time_value;

        value
    }};
}

mod byte_str;
#[doc(hidden)]
#[cfg(feature = "cli")]
pub mod cli;
#[cfg(any(test, all(feature = "cli", feature = "env")))]
mod config;
#[cfg(any(test, all(feature = "cli", feature = "diff")))]
mod diff;
#[cfg(feature = "cli")]
pub mod file_path;
mod formatter;
mod parser;
#[cfg(any(test, feature = "tracing"))]
mod tracing;

pub use formatter::{EndOfLine, FormatJournalOptions};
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

/// Parse an hledger journal file content without formatting it, to
/// benchmark the parser.
#[cfg(feature = "bench")]
#[inline]
pub fn parse_journal_bytes(content: &[u8]) -> Result<(), SyntaxError> {
    parser::parse_into(content, &mut parser::DiscardSink)
}
