#![no_main]

use libfuzzer_sys::fuzz_target;

/// Bytes of the content that are not whitespace
fn non_whitespace(content: &[u8]) -> Vec<u8> {
    content
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect()
}

fuzz_target!(|data: &[u8]| {
    // Test the formatter invariants:
    //
    // 1. Formatting is idempotent.
    // 2. Formatting only changes whitespace.
    let Ok(first) = hledger_fmt::format_journal_bytes(data) else {
        return;
    };
    let second = hledger_fmt::format_journal_bytes(&first)
        .expect("formatted output must be parseable");
    assert!(first == second, "formatting is not idempotent");

    assert!(
        non_whitespace(data) == non_whitespace(&first),
        "formatting changes more than whitespace"
    );
});
