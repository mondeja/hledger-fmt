//! Amounts of the values of transaction entries, split by their decimal marks
//! to align them, which are known like hledger knows them: by the
//! directives that declare them or by the numbers themselves.

use crate::{Cow, Vec};

/// Decimal marks declared by directives, which hledger uses to know if the
/// separators of the numbers of the amounts that follow them are decimal
/// marks or digit group marks
///
/// Like hledger 2.0 does, the mark of the last `decimal-mark` directive is
/// the decimal mark of all the numbers. Otherwise, numbers with one period or
/// comma, like `1,000` or `0.5`, have it as decimal mark unless the decimal
/// mark declared for their commodity, by `commodity` directives, or by the
/// last `D` directive, is the other one. Numbers with more separators,
/// including spaces between digits, have the last one as decimal mark if it
/// is a period or a comma that is not repeated.
#[derive(Default)]
pub(crate) struct DecimalMarks<'a> {
    /// Decimal mark of the last `decimal-mark` directive
    all: Option<u8>,
    /// Decimal marks of the commodities, from the sample amounts of their
    /// last `commodity` directive or `format` subdirective, which can be in
    /// included files
    commodities: Vec<(Cow<'a, [u8]>, u8)>,
    /// Commodity and decimal mark of the last `D` directive, which are the
    /// commodity of amounts without it and the decimal mark of the rest
    default: Option<(&'a [u8], Option<u8>)>,
}

impl<'a> DecimalMarks<'a> {
    /// Read the content of a directive, if it declares decimal marks
    pub(super) fn read_directive(&mut self, name: &[u8], content: &'a [u8]) {
        match name {
            b"decimal-mark" => {
                if let [mark @ (b'.' | b',')] = content {
                    self.all = Some(*mark);
                }
            }
            b"commodity" => self.read_sample_amount(content),
            b"D" => {
                if let Some(amount) = parse_amount(content) {
                    let mark = inferred_decimal_mark(&content[amount.number]);
                    self.default = Some((amount.commodity, mark));
                }
            }
            _ => {}
        }
    }

    /// Read the content of a subdirective of a `commodity` directive
    pub(super) fn read_format_subdirective(&mut self, content: &'a [u8]) {
        let Some(format) = content.strip_prefix(b"format") else {
            return;
        };
        if !format.first().is_some_and(u8::is_ascii_whitespace) {
            return;
        }
        // without comment
        let format = match memchr::memchr(b';', format) {
            Some(comment) => &format[..comment],
            None => format,
        };
        let start = format
            .iter()
            .position(|byte| !byte.is_ascii_whitespace())
            .unwrap_or(format.len());
        let end = format
            .iter()
            .rposition(|byte| !byte.is_ascii_whitespace())
            .map_or(start, |last| last + 1);
        self.read_sample_amount(&format[start..end]);
    }

    /// Declare the decimal marks declared by the `commodity` directives of
    /// an included journal, as hledger declares them in the journal that
    /// includes it
    #[cfg(feature = "cli")]
    pub(super) fn declare_included(&mut self, included: &DecimalMarks) {
        for (commodity, mark) in &included.commodities {
            self.declare(Cow::Owned(commodity.to_vec()), *mark);
        }
    }

    /// Read the decimal mark of a sample amount of a commodity
    fn read_sample_amount(&mut self, sample: &'a [u8]) {
        if let Some(amount) = parse_amount(sample) {
            if let Some(mark) = inferred_decimal_mark(&sample[amount.number]) {
                self.declare(Cow::Borrowed(amount.commodity), mark);
            }
        }
    }

    /// Declare the decimal mark of a commodity, replacing the one declared
    /// before
    fn declare(&mut self, commodity: Cow<'a, [u8]>, mark: u8) {
        match self
            .commodities
            .iter_mut()
            .find(|(declared, _)| *declared == commodity)
        {
            Some(declared) => declared.1 = mark,
            None => self.commodities.push((commodity, mark)),
        }
    }

    /// Decimal mark of the number of an amount, if it has one
    fn of(&self, amount: &Amount, number: &[u8]) -> Option<u8> {
        if self.all.is_some() {
            return self.all;
        }
        let (separator, _) = amount.last_separator?;
        if amount.separators > 1 || separator == b' ' {
            return inferred_decimal_mark(number);
        }
        // a period or a comma once, so the declared decimal mark decides
        if self.commodities.is_empty() && self.default.is_none() {
            return Some(separator);
        }
        let commodity = match self.default {
            Some((default_commodity, _)) if amount.commodity.is_empty() => default_commodity,
            _ => amount.commodity,
        };
        let declared = self
            .commodities
            .iter()
            .find(|(declared, _)| **declared == *commodity)
            .map(|(_, mark)| *mark)
            .or_else(|| self.default.and_then(|(_, mark)| mark));
        match declared {
            Some(mark) if mark != separator => None,
            _ => Some(separator),
        }
    }
}

/// Commodity and number of an amount
struct Amount<'v> {
    /// Commodity symbol, without quotes, empty if the amount has none
    commodity: &'v [u8],
    /// Range of the number in the amount
    number: core::ops::Range<usize>,
    /// Number of separators of the number, including spaces between digits
    separators: usize,
    /// Last separator of the number and its index in the amount
    last_separator: Option<(u8, usize)>,
}

/// Bytes that can't be part of a commodity symbol without quotes
const ENDS_COMMODITY: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0;
    while byte < 256 {
        let b = byte as u8;
        table[byte] = b.is_ascii_digit()
            || b.is_ascii_whitespace()
            || matches!(
                b,
                b'-' | b'+'
                    | b'.'
                    | b','
                    | b'@'
                    | b'*'
                    | b';'
                    | b'"'
                    | b'{'
                    | b'}'
                    | b'='
                    | b'('
                    | b')'
            );
        byte += 1;
    }
    table
};

/// Commodity symbol at the start of a text and the index after it, quoted or
/// not, empty if there is none
fn commodity_at(text: &[u8], start: usize) -> Option<(&[u8], usize)> {
    if text.get(start) == Some(&b'"') {
        let close = start + 1 + memchr::memchr(b'"', &text[start + 1..])?;
        return Some((&text[start + 1..close], close + 1));
    }
    let end = text[start..]
        .iter()
        .position(|&byte| ENDS_COMMODITY[byte as usize])
        .map_or(text.len(), |length| start + length);
    Some((&text[start..end], end))
}

#[inline]
/// Parse an amount like hledger writes them: an optional sign, a commodity
/// before or after the number, optionally separated by spaces, and the number,
/// with its decimal mark and digit group marks, which can be spaces between
/// digits. None for other amounts, like expressions.
fn parse_amount(amount: &[u8]) -> Option<Amount<'_>> {
    let skip_spaces = |mut i: usize| {
        while amount.get(i) == Some(&b' ') {
            i += 1;
        }
        i
    };
    let skip_sign = |i: usize| i + usize::from(matches!(amount.get(i), Some(b'-' | b'+')));

    let (mut commodity, mut i) = commodity_at(amount, skip_sign(0))?;
    if !commodity.is_empty() {
        i = skip_spaces(i);
    }
    i = skip_sign(i);

    let number_start = i;
    let mut has_digits = false;
    let mut separators = 0;
    let mut last_separator = None;
    while let Some(&byte) = amount.get(i) {
        if byte.is_ascii_digit() {
            has_digits = true;
        } else if byte == b'.'
            || byte == b','
            || (byte == b' '
                && i > number_start
                && amount[i - 1].is_ascii_digit()
                && amount.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            separators += 1;
            last_separator = Some((byte, i));
        } else {
            break;
        }
        i += 1;
    }
    if !has_digits {
        return None;
    }
    let number = number_start..i;

    if commodity.is_empty() {
        (commodity, i) = commodity_at(amount, skip_spaces(i))?;
    }
    (skip_spaces(i) == amount.len()).then_some(Amount {
        commodity,
        number,
        separators,
        last_separator,
    })
}

/// If a byte separates the digits of a number, as decimal mark or digit
/// group mark
#[inline(always)]
const fn is_number_separator(byte: u8) -> bool {
    matches!(byte, b'.' | b',' | b' ')
}

/// Decimal mark of a number without declared decimal marks, like hledger
/// infers it: its last separator if it is a period or a comma that is not
/// repeated, like digit group marks are, even if three digits follow it,
/// like in `1,000`
fn inferred_decimal_mark(number: &[u8]) -> Option<u8> {
    let last = *number
        .iter()
        .rev()
        .find(|&&byte| is_number_separator(byte))?;
    let once = number.iter().filter(|&&byte| byte == last).count() == 1;
    (last != b' ' && once).then_some(last)
}

/// Split an amount in the part before its decimal mark and the rest, to
/// align them by the decimal mark, whose position depends on the decimal
/// marks declared, like for hledger
pub(super) fn split_amount_by_decimal_mark<'v>(
    value: &'v [u8],
    decimal_marks: &DecimalMarks,
) -> (&'v [u8], &'v [u8]) {
    if value.is_empty() {
        return (value, value);
    }
    let Some(amount) = parse_amount(value) else {
        return split_value_in_before_decimals_after_decimals(value);
    };
    let number = &value[amount.number.clone()];
    // without decimal mark the number is integer, and the rest goes after
    let split = match (decimal_marks.of(&amount, number), amount.last_separator) {
        (None, _) => amount.number.end,
        (Some(mark), Some((separator, index))) if mark == separator => index,
        (Some(mark), _) => match memchr::memrchr(mark, number) {
            Some(position) => amount.number.start + position,
            None => amount.number.end,
        },
    };
    value.split_at(split)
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
mod tests {
    use super::{
        split_amount_by_decimal_mark, split_value_in_before_decimals_after_decimals, DecimalMarks,
    };

    /// Amounts split by their decimal marks, declared by directives or not,
    /// like hledger 2.0 reads them, checked with its JSON output
    #[test]
    fn split_amounts_by_decimal_marks_like_hledger() {
        let cases = [
            ("", "9,999 JPY", "9", ",999 JPY"),
            ("", "JPY 9,999", "JPY 9", ",999"),
            ("", "-9,999 JPY", "-9", ",999 JPY"),
            ("", "JPY -9,999", "JPY -9", ",999"),
            ("", "9,999", "9", ",999"),
            ("", "1,000.00 JPY", "1,000", ".00 JPY"),
            ("", "1.000,00 EUR", "1.000", ",00 EUR"),
            ("", "1,999,999 JPY", "1,999,999", " JPY"),
            ("", "$1,234", "$1", ",234"),
            ("", "$1,234.5", "$1,234", ".5"),
            ("", "9.999 EUR", "9", ".999 EUR"),
            ("", "EUR 1.234", "EUR 1", ".234"),
            ("", "\"A B\" 1,000", "\"A B\" 1", ",000"),
            ("", "0.5 USD", "0", ".5 USD"),
            ("", "1 000,00 EUR", "1 000", ",00 EUR"),
            ("", "0,5 JPY", "0", ",5 JPY"),
            ("", "0,5555 JPY", "0", ",5555 JPY"),
            ("", "1 000 JPY", "1 000", " JPY"),
            ("", "1 000.5 JPY", "1 000", ".5 JPY"),
            ("", "0.5 EUR", "0", ".5 EUR"),
            ("", "1,000.00 EUR", "1,000", ".00 EUR"),
            ("", "1,999,999 EUR", "1,999,999", " EUR"),
            ("", "1.000,00 JPY", "1.000", ",00 JPY"),
            ("commodity 1,000. JPY", "9,999 JPY", "9,999", " JPY"),
            ("commodity 1,000. JPY", "JPY 9,999", "JPY 9,999", ""),
            ("commodity 1,000. JPY", "-9,999 JPY", "-9,999", " JPY"),
            ("commodity 1,000. JPY", "JPY -9,999", "JPY -9,999", ""),
            ("commodity 1,000. JPY", "9,999", "9", ",999"),
            ("commodity 1,000. JPY", "1,000.00 JPY", "1,000", ".00 JPY"),
            ("commodity 1,000. JPY", "1.000,00 EUR", "1.000", ",00 EUR"),
            ("commodity 1,000. JPY", "1,999,999 JPY", "1,999,999", " JPY"),
            ("commodity 1,000. JPY", "$1,234", "$1", ",234"),
            ("commodity 1,000. JPY", "$1,234.5", "$1,234", ".5"),
            ("commodity 1,000. JPY", "9.999 EUR", "9", ".999 EUR"),
            ("commodity 1,000. JPY", "EUR 1.234", "EUR 1", ".234"),
            ("commodity 1,000. JPY", "\"A B\" 1,000", "\"A B\" 1", ",000"),
            ("commodity 1,000. JPY", "0.5 USD", "0", ".5 USD"),
            ("commodity 1,000. JPY", "1 000,00 EUR", "1 000", ",00 EUR"),
            ("commodity 1,000. JPY", "0,5 JPY", "0,5", " JPY"),
            ("commodity 1,000. JPY", "0,5555 JPY", "0,5555", " JPY"),
            ("commodity 1,000. JPY", "1 000 JPY", "1 000", " JPY"),
            ("commodity 1,000. JPY", "1 000.5 JPY", "1 000", ".5 JPY"),
            ("commodity 1,000. JPY", "0.5 EUR", "0", ".5 EUR"),
            ("commodity 1,000. JPY", "1,000.00 EUR", "1,000", ".00 EUR"),
            ("commodity 1,000. JPY", "1,999,999 EUR", "1,999,999", " EUR"),
            ("commodity 1,000. JPY", "1.000,00 JPY", "1.000", ",00 JPY"),
            (
                "commodity JPY\n  format 1,000. JPY",
                "9,999 JPY",
                "9,999",
                " JPY",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "JPY 9,999",
                "JPY 9,999",
                "",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "-9,999 JPY",
                "-9,999",
                " JPY",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "JPY -9,999",
                "JPY -9,999",
                "",
            ),
            ("commodity JPY\n  format 1,000. JPY", "9,999", "9", ",999"),
            (
                "commodity JPY\n  format 1,000. JPY",
                "1,000.00 JPY",
                "1,000",
                ".00 JPY",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "1.000,00 EUR",
                "1.000",
                ",00 EUR",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "1,999,999 JPY",
                "1,999,999",
                " JPY",
            ),
            ("commodity JPY\n  format 1,000. JPY", "$1,234", "$1", ",234"),
            (
                "commodity JPY\n  format 1,000. JPY",
                "$1,234.5",
                "$1,234",
                ".5",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "9.999 EUR",
                "9",
                ".999 EUR",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "EUR 1.234",
                "EUR 1",
                ".234",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "\"A B\" 1,000",
                "\"A B\" 1",
                ",000",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "0.5 USD",
                "0",
                ".5 USD",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "1 000,00 EUR",
                "1 000",
                ",00 EUR",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "0,5 JPY",
                "0,5",
                " JPY",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "0,5555 JPY",
                "0,5555",
                " JPY",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "1 000 JPY",
                "1 000",
                " JPY",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "1 000.5 JPY",
                "1 000",
                ".5 JPY",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "0.5 EUR",
                "0",
                ".5 EUR",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "1,000.00 EUR",
                "1,000",
                ".00 EUR",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "1,999,999 EUR",
                "1,999,999",
                " EUR",
            ),
            (
                "commodity JPY\n  format 1,000. JPY",
                "1.000,00 JPY",
                "1.000",
                ",00 JPY",
            ),
            ("decimal-mark .", "9,999 JPY", "9,999", " JPY"),
            ("decimal-mark .", "JPY 9,999", "JPY 9,999", ""),
            ("decimal-mark .", "-9,999 JPY", "-9,999", " JPY"),
            ("decimal-mark .", "JPY -9,999", "JPY -9,999", ""),
            ("decimal-mark .", "9,999", "9,999", ""),
            ("decimal-mark .", "1,000.00 JPY", "1,000", ".00 JPY"),
            ("decimal-mark .", "1,999,999 JPY", "1,999,999", " JPY"),
            ("decimal-mark .", "$1,234", "$1,234", ""),
            ("decimal-mark .", "$1,234.5", "$1,234", ".5"),
            ("decimal-mark .", "9.999 EUR", "9", ".999 EUR"),
            ("decimal-mark .", "EUR 1.234", "EUR 1", ".234"),
            ("decimal-mark .", "\"A B\" 1,000", "\"A B\" 1,000", ""),
            ("decimal-mark .", "0.5 USD", "0", ".5 USD"),
            ("decimal-mark .", "0,5 JPY", "0,5", " JPY"),
            ("decimal-mark .", "0,5555 JPY", "0,5555", " JPY"),
            ("decimal-mark .", "1 000 JPY", "1 000", " JPY"),
            ("decimal-mark .", "1 000.5 JPY", "1 000", ".5 JPY"),
            ("decimal-mark .", "0.5 EUR", "0", ".5 EUR"),
            ("decimal-mark .", "1,000.00 EUR", "1,000", ".00 EUR"),
            ("decimal-mark .", "1,999,999 EUR", "1,999,999", " EUR"),
            ("decimal-mark ,", "9,999 JPY", "9", ",999 JPY"),
            ("decimal-mark ,", "JPY 9,999", "JPY 9", ",999"),
            ("decimal-mark ,", "-9,999 JPY", "-9", ",999 JPY"),
            ("decimal-mark ,", "JPY -9,999", "JPY -9", ",999"),
            ("decimal-mark ,", "9,999", "9", ",999"),
            ("decimal-mark ,", "1.000,00 EUR", "1.000", ",00 EUR"),
            ("decimal-mark ,", "$1,234", "$1", ",234"),
            ("decimal-mark ,", "9.999 EUR", "9.999", " EUR"),
            ("decimal-mark ,", "EUR 1.234", "EUR 1.234", ""),
            ("decimal-mark ,", "\"A B\" 1,000", "\"A B\" 1", ",000"),
            ("decimal-mark ,", "0.5 USD", "0.5", " USD"),
            ("decimal-mark ,", "1 000,00 EUR", "1 000", ",00 EUR"),
            ("decimal-mark ,", "0,5 JPY", "0", ",5 JPY"),
            ("decimal-mark ,", "0,5555 JPY", "0", ",5555 JPY"),
            ("decimal-mark ,", "1 000 JPY", "1 000", " JPY"),
            ("decimal-mark ,", "0.5 EUR", "0.5", " EUR"),
            ("decimal-mark ,", "1.000,00 JPY", "1.000", ",00 JPY"),
            ("commodity 1.000,00 EUR", "9,999 JPY", "9", ",999 JPY"),
            ("commodity 1.000,00 EUR", "JPY 9,999", "JPY 9", ",999"),
            ("commodity 1.000,00 EUR", "-9,999 JPY", "-9", ",999 JPY"),
            ("commodity 1.000,00 EUR", "JPY -9,999", "JPY -9", ",999"),
            ("commodity 1.000,00 EUR", "9,999", "9", ",999"),
            ("commodity 1.000,00 EUR", "1,000.00 JPY", "1,000", ".00 JPY"),
            ("commodity 1.000,00 EUR", "1.000,00 EUR", "1.000", ",00 EUR"),
            (
                "commodity 1.000,00 EUR",
                "1,999,999 JPY",
                "1,999,999",
                " JPY",
            ),
            ("commodity 1.000,00 EUR", "$1,234", "$1", ",234"),
            ("commodity 1.000,00 EUR", "$1,234.5", "$1,234", ".5"),
            ("commodity 1.000,00 EUR", "9.999 EUR", "9.999", " EUR"),
            ("commodity 1.000,00 EUR", "EUR 1.234", "EUR 1.234", ""),
            (
                "commodity 1.000,00 EUR",
                "\"A B\" 1,000",
                "\"A B\" 1",
                ",000",
            ),
            ("commodity 1.000,00 EUR", "0.5 USD", "0", ".5 USD"),
            ("commodity 1.000,00 EUR", "1 000,00 EUR", "1 000", ",00 EUR"),
            ("commodity 1.000,00 EUR", "0,5 JPY", "0", ",5 JPY"),
            ("commodity 1.000,00 EUR", "0,5555 JPY", "0", ",5555 JPY"),
            ("commodity 1.000,00 EUR", "1 000 JPY", "1 000", " JPY"),
            ("commodity 1.000,00 EUR", "1 000.5 JPY", "1 000", ".5 JPY"),
            ("commodity 1.000,00 EUR", "0.5 EUR", "0.5", " EUR"),
            ("commodity 1.000,00 EUR", "1,000.00 EUR", "1,000", ".00 EUR"),
            (
                "commodity 1.000,00 EUR",
                "1,999,999 EUR",
                "1,999,999",
                " EUR",
            ),
            ("commodity 1.000,00 EUR", "1.000,00 JPY", "1.000", ",00 JPY"),
            ("commodity $1,000.00", "9,999 JPY", "9", ",999 JPY"),
            ("commodity $1,000.00", "JPY 9,999", "JPY 9", ",999"),
            ("commodity $1,000.00", "-9,999 JPY", "-9", ",999 JPY"),
            ("commodity $1,000.00", "JPY -9,999", "JPY -9", ",999"),
            ("commodity $1,000.00", "9,999", "9", ",999"),
            ("commodity $1,000.00", "1,000.00 JPY", "1,000", ".00 JPY"),
            ("commodity $1,000.00", "1.000,00 EUR", "1.000", ",00 EUR"),
            ("commodity $1,000.00", "1,999,999 JPY", "1,999,999", " JPY"),
            ("commodity $1,000.00", "$1,234", "$1,234", ""),
            ("commodity $1,000.00", "$1,234.5", "$1,234", ".5"),
            ("commodity $1,000.00", "9.999 EUR", "9", ".999 EUR"),
            ("commodity $1,000.00", "EUR 1.234", "EUR 1", ".234"),
            ("commodity $1,000.00", "\"A B\" 1,000", "\"A B\" 1", ",000"),
            ("commodity $1,000.00", "0.5 USD", "0", ".5 USD"),
            ("commodity $1,000.00", "1 000,00 EUR", "1 000", ",00 EUR"),
            ("commodity $1,000.00", "0,5 JPY", "0", ",5 JPY"),
            ("commodity $1,000.00", "0,5555 JPY", "0", ",5555 JPY"),
            ("commodity $1,000.00", "1 000 JPY", "1 000", " JPY"),
            ("commodity $1,000.00", "1 000.5 JPY", "1 000", ".5 JPY"),
            ("commodity $1,000.00", "0.5 EUR", "0", ".5 EUR"),
            ("commodity $1,000.00", "1,000.00 EUR", "1,000", ".00 EUR"),
            ("commodity $1,000.00", "1,999,999 EUR", "1,999,999", " EUR"),
            ("commodity $1,000.00", "1.000,00 JPY", "1.000", ",00 JPY"),
            ("D 1,000.00 USD", "9,999 JPY", "9,999", " JPY"),
            ("D 1,000.00 USD", "JPY 9,999", "JPY 9,999", ""),
            ("D 1,000.00 USD", "-9,999 JPY", "-9,999", " JPY"),
            ("D 1,000.00 USD", "JPY -9,999", "JPY -9,999", ""),
            ("D 1,000.00 USD", "9,999", "9,999", ""),
            ("D 1,000.00 USD", "1,000.00 JPY", "1,000", ".00 JPY"),
            ("D 1,000.00 USD", "1.000,00 EUR", "1.000", ",00 EUR"),
            ("D 1,000.00 USD", "1,999,999 JPY", "1,999,999", " JPY"),
            ("D 1,000.00 USD", "$1,234", "$1,234", ""),
            ("D 1,000.00 USD", "$1,234.5", "$1,234", ".5"),
            ("D 1,000.00 USD", "9.999 EUR", "9", ".999 EUR"),
            ("D 1,000.00 USD", "EUR 1.234", "EUR 1", ".234"),
            ("D 1,000.00 USD", "\"A B\" 1,000", "\"A B\" 1,000", ""),
            ("D 1,000.00 USD", "0.5 USD", "0", ".5 USD"),
            ("D 1,000.00 USD", "1 000,00 EUR", "1 000", ",00 EUR"),
            ("D 1,000.00 USD", "0,5 JPY", "0,5", " JPY"),
            ("D 1,000.00 USD", "0,5555 JPY", "0,5555", " JPY"),
            ("D 1,000.00 USD", "1 000 JPY", "1 000", " JPY"),
            ("D 1,000.00 USD", "1 000.5 JPY", "1 000", ".5 JPY"),
            ("D 1,000.00 USD", "0.5 EUR", "0", ".5 EUR"),
            ("D 1,000.00 USD", "1,000.00 EUR", "1,000", ".00 EUR"),
            ("D 1,000.00 USD", "1,999,999 EUR", "1,999,999", " EUR"),
            ("D 1,000.00 USD", "1.000,00 JPY", "1.000", ",00 JPY"),
            ("commodity 1.000,00", "9,999 JPY", "9", ",999 JPY"),
            ("commodity 1.000,00", "JPY 9,999", "JPY 9", ",999"),
            ("commodity 1.000,00", "-9,999 JPY", "-9", ",999 JPY"),
            ("commodity 1.000,00", "JPY -9,999", "JPY -9", ",999"),
            ("commodity 1.000,00", "9,999", "9", ",999"),
            ("commodity 1.000,00", "1,000.00 JPY", "1,000", ".00 JPY"),
            ("commodity 1.000,00", "1.000,00 EUR", "1.000", ",00 EUR"),
            ("commodity 1.000,00", "1,999,999 JPY", "1,999,999", " JPY"),
            ("commodity 1.000,00", "$1,234", "$1", ",234"),
            ("commodity 1.000,00", "$1,234.5", "$1,234", ".5"),
            ("commodity 1.000,00", "9.999 EUR", "9", ".999 EUR"),
            ("commodity 1.000,00", "EUR 1.234", "EUR 1", ".234"),
            ("commodity 1.000,00", "\"A B\" 1,000", "\"A B\" 1", ",000"),
            ("commodity 1.000,00", "0.5 USD", "0", ".5 USD"),
            ("commodity 1.000,00", "1 000,00 EUR", "1 000", ",00 EUR"),
            ("commodity 1.000,00", "0,5 JPY", "0", ",5 JPY"),
            ("commodity 1.000,00", "0,5555 JPY", "0", ",5555 JPY"),
            ("commodity 1.000,00", "1 000 JPY", "1 000", " JPY"),
            ("commodity 1.000,00", "1 000.5 JPY", "1 000", ".5 JPY"),
            ("commodity 1.000,00", "0.5 EUR", "0", ".5 EUR"),
            ("commodity 1.000,00", "1,000.00 EUR", "1,000", ".00 EUR"),
            ("commodity 1.000,00", "1,999,999 EUR", "1,999,999", " EUR"),
            ("commodity 1.000,00", "1.000,00 JPY", "1.000", ",00 JPY"),
            ("D 1.000,00 EUR", "9,999 JPY", "9", ",999 JPY"),
            ("D 1.000,00 EUR", "JPY 9,999", "JPY 9", ",999"),
            ("D 1.000,00 EUR", "-9,999 JPY", "-9", ",999 JPY"),
            ("D 1.000,00 EUR", "JPY -9,999", "JPY -9", ",999"),
            ("D 1.000,00 EUR", "9,999", "9", ",999"),
            ("D 1.000,00 EUR", "1,000.00 JPY", "1,000", ".00 JPY"),
            ("D 1.000,00 EUR", "1.000,00 EUR", "1.000", ",00 EUR"),
            ("D 1.000,00 EUR", "1,999,999 JPY", "1,999,999", " JPY"),
            ("D 1.000,00 EUR", "$1,234", "$1", ",234"),
            ("D 1.000,00 EUR", "$1,234.5", "$1,234", ".5"),
            ("D 1.000,00 EUR", "9.999 EUR", "9.999", " EUR"),
            ("D 1.000,00 EUR", "EUR 1.234", "EUR 1.234", ""),
            ("D 1.000,00 EUR", "\"A B\" 1,000", "\"A B\" 1", ",000"),
            ("D 1.000,00 EUR", "0.5 USD", "0.5", " USD"),
            ("D 1.000,00 EUR", "1 000,00 EUR", "1 000", ",00 EUR"),
            ("D 1.000,00 EUR", "0,5 JPY", "0", ",5 JPY"),
            ("D 1.000,00 EUR", "0,5555 JPY", "0", ",5555 JPY"),
            ("D 1.000,00 EUR", "1 000 JPY", "1 000", " JPY"),
            ("D 1.000,00 EUR", "1 000.5 JPY", "1 000", ".5 JPY"),
            ("D 1.000,00 EUR", "0.5 EUR", "0.5", " EUR"),
            ("D 1.000,00 EUR", "1,000.00 EUR", "1,000", ".00 EUR"),
            ("D 1.000,00 EUR", "1,999,999 EUR", "1,999,999", " EUR"),
            ("D 1.000,00 EUR", "1.000,00 JPY", "1.000", ",00 JPY"),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "9,999 JPY",
                "9,999",
                " JPY",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "JPY 9,999",
                "JPY 9,999",
                "",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "-9,999 JPY",
                "-9,999",
                " JPY",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "JPY -9,999",
                "JPY -9,999",
                "",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "9,999",
                "9,999",
                "",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "1,000.00 JPY",
                "1,000",
                ".00 JPY",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "1.000,00 EUR",
                "1.000",
                ",00 EUR",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "1,999,999 JPY",
                "1,999,999",
                " JPY",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "$1,234",
                "$1,234",
                "",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "$1,234.5",
                "$1,234",
                ".5",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "9.999 EUR",
                "9.999",
                " EUR",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "EUR 1.234",
                "EUR 1.234",
                "",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "\"A B\" 1,000",
                "\"A B\" 1,000",
                "",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "0.5 USD",
                "0",
                ".5 USD",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "1 000,00 EUR",
                "1 000",
                ",00 EUR",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "0,5 JPY",
                "0,5",
                " JPY",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "0,5555 JPY",
                "0,5555",
                " JPY",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "1 000 JPY",
                "1 000",
                " JPY",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "1 000.5 JPY",
                "1 000",
                ".5 JPY",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "0.5 EUR",
                "0.5",
                " EUR",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "1,000.00 EUR",
                "1,000",
                ".00 EUR",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "1,999,999 EUR",
                "1,999,999",
                " EUR",
            ),
            (
                "commodity 1.000,00 EUR\nD 1,000.00 USD",
                "1.000,00 JPY",
                "1.000",
                ",00 JPY",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "9,999 JPY",
                "9,999",
                " JPY",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "JPY 9,999",
                "JPY 9,999",
                "",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "-9,999 JPY",
                "-9,999",
                " JPY",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "JPY -9,999",
                "JPY -9,999",
                "",
            ),
            ("D 1.000,00 EUR\nD 1,000.00 USD", "9,999", "9,999", ""),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "1,000.00 JPY",
                "1,000",
                ".00 JPY",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "1.000,00 EUR",
                "1.000",
                ",00 EUR",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "1,999,999 JPY",
                "1,999,999",
                " JPY",
            ),
            ("D 1.000,00 EUR\nD 1,000.00 USD", "$1,234", "$1,234", ""),
            ("D 1.000,00 EUR\nD 1,000.00 USD", "$1,234.5", "$1,234", ".5"),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "9.999 EUR",
                "9",
                ".999 EUR",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "EUR 1.234",
                "EUR 1",
                ".234",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "\"A B\" 1,000",
                "\"A B\" 1,000",
                "",
            ),
            ("D 1.000,00 EUR\nD 1,000.00 USD", "0.5 USD", "0", ".5 USD"),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "1 000,00 EUR",
                "1 000",
                ",00 EUR",
            ),
            ("D 1.000,00 EUR\nD 1,000.00 USD", "0,5 JPY", "0,5", " JPY"),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "0,5555 JPY",
                "0,5555",
                " JPY",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "1 000 JPY",
                "1 000",
                " JPY",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "1 000.5 JPY",
                "1 000",
                ".5 JPY",
            ),
            ("D 1.000,00 EUR\nD 1,000.00 USD", "0.5 EUR", "0", ".5 EUR"),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "1,000.00 EUR",
                "1,000",
                ".00 EUR",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "1,999,999 EUR",
                "1,999,999",
                " EUR",
            ),
            (
                "D 1.000,00 EUR\nD 1,000.00 USD",
                "1.000,00 JPY",
                "1.000",
                ",00 JPY",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "9,999 JPY",
                "9",
                ",999 JPY",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "JPY 9,999",
                "JPY 9",
                ",999",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "-9,999 JPY",
                "-9",
                ",999 JPY",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "JPY -9,999",
                "JPY -9",
                ",999",
            ),
            ("D 1,000.00 USD\nD 1.000,00 EUR", "9,999", "9", ",999"),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "1,000.00 JPY",
                "1,000",
                ".00 JPY",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "1.000,00 EUR",
                "1.000",
                ",00 EUR",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "1,999,999 JPY",
                "1,999,999",
                " JPY",
            ),
            ("D 1,000.00 USD\nD 1.000,00 EUR", "$1,234", "$1", ",234"),
            ("D 1,000.00 USD\nD 1.000,00 EUR", "$1,234.5", "$1,234", ".5"),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "9.999 EUR",
                "9.999",
                " EUR",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "EUR 1.234",
                "EUR 1.234",
                "",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "\"A B\" 1,000",
                "\"A B\" 1",
                ",000",
            ),
            ("D 1,000.00 USD\nD 1.000,00 EUR", "0.5 USD", "0.5", " USD"),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "1 000,00 EUR",
                "1 000",
                ",00 EUR",
            ),
            ("D 1,000.00 USD\nD 1.000,00 EUR", "0,5 JPY", "0", ",5 JPY"),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "0,5555 JPY",
                "0",
                ",5555 JPY",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "1 000 JPY",
                "1 000",
                " JPY",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "1 000.5 JPY",
                "1 000",
                ".5 JPY",
            ),
            ("D 1,000.00 USD\nD 1.000,00 EUR", "0.5 EUR", "0.5", " EUR"),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "1,000.00 EUR",
                "1,000",
                ".00 EUR",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "1,999,999 EUR",
                "1,999,999",
                " EUR",
            ),
            (
                "D 1,000.00 USD\nD 1.000,00 EUR",
                "1.000,00 JPY",
                "1.000",
                ",00 JPY",
            ),
        ];
        for (directives, amount, before, after) in cases {
            let mut decimal_marks = DecimalMarks::default();
            for line in directives.lines() {
                match line.trim_start().strip_prefix("format ") {
                    Some(_) if line.starts_with(' ') => {
                        decimal_marks.read_format_subdirective(line.trim_start().as_bytes())
                    }
                    _ => {
                        let (name, content) = line.split_once(' ').unwrap_or((line, ""));
                        decimal_marks.read_directive(name.as_bytes(), content.as_bytes());
                    }
                }
            }
            assert_eq!(
                split_amount_by_decimal_mark(amount.as_bytes(), &decimal_marks),
                (before.as_bytes(), after.as_bytes()),
                "directives {directives:?}, amount {amount:?}"
            );
        }
    }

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
}
