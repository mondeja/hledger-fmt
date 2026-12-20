//! Diffs between journals and their formatted contents.
//!
//! Formatting only changes whitespace and keeps the lines with other
//! characters in the same order, so the lines of both are aligned in one
//! pass, instead of searching for the shortest diff between any texts.

/// Change of a line of a diff
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Equal,
    Delete,
    Insert,
}

impl Change {
    /// Sign that precedes the lines with the change
    #[inline]
    pub(crate) const fn sign(self) -> u8 {
        match self {
            Change::Equal => b' ',
            Change::Delete => b'-',
            Change::Insert => b'+',
        }
    }
}

/// Lines of a text, each one with its newline if it has one
struct Lines<'a> {
    text: &'a [u8],
    /// Start of the next line
    position: usize,
}

impl<'a> Lines<'a> {
    #[inline]
    fn peek(&self) -> Option<&'a [u8]> {
        let rest = &self.text[self.position..];
        if rest.is_empty() {
            return None;
        }
        let end = memchr::memchr(b'\n', rest).map_or(rest.len(), |newline| newline + 1);
        Some(&rest[..end])
    }
}

/// If a line only has whitespace, including its newline
#[inline]
fn is_blank(line: &[u8]) -> bool {
    line.iter().all(u8::is_ascii_whitespace)
}

/// Visit the lines of the diff between a journal and its formatted content,
/// in order, each one with its newline if it has one.
///
/// The lines that are not blank are paired in order, like the blank lines
/// between them, and the paired lines that differ and the blank lines that
/// one of them has in excess are changes. Consecutive changes are visited as
/// all their deleted lines before all their inserted lines, like diffs show
/// them. The diff is right even if the lines that are not blank don't
/// correspond, but then it is not the shortest.
pub(crate) fn diff_lines<'a, E>(
    original: &'a [u8],
    formatted: &'a [u8],
    mut visit: impl FnMut(Change, &'a [u8]) -> Result<(), E>,
) -> Result<(), E> {
    let mut deleted = Lines {
        text: original,
        position: 0,
    };
    let mut inserted = Lines {
        text: formatted,
        position: 0,
    };
    // starts of the changes not visited yet
    let mut changes_start = (0, 0);
    loop {
        match (deleted.peek(), inserted.peek()) {
            (None, None) => break,
            (Some(a), Some(b)) if is_blank(a) == is_blank(b) => {
                if a == b {
                    visit_changes(&deleted, &inserted, changes_start, &mut visit)?;
                    visit(Change::Equal, a)?;
                    changes_start = (deleted.position + a.len(), inserted.position + b.len());
                }
                deleted.position += a.len();
                inserted.position += b.len();
            }
            // the lines after the end of the other one, or a blank line in
            // excess in one of them
            (Some(a), None) => deleted.position += a.len(),
            (Some(a), Some(_)) if is_blank(a) => deleted.position += a.len(),
            (_, Some(b)) => inserted.position += b.len(),
        }
    }
    visit_changes(&deleted, &inserted, changes_start, &mut visit)
}

/// Visit the changes from their starts until the current lines, the deleted
/// lines before the inserted ones
fn visit_changes<'a, E>(
    deleted: &Lines<'a>,
    inserted: &Lines<'a>,
    (deleted_start, inserted_start): (usize, usize),
    visit: &mut impl FnMut(Change, &'a [u8]) -> Result<(), E>,
) -> Result<(), E> {
    for (lines, start, change) in [
        (deleted, deleted_start, Change::Delete),
        (inserted, inserted_start, Change::Insert),
    ] {
        let mut changed = Lines {
            text: &lines.text[..lines.position],
            position: start,
        };
        while let Some(line) = changed.peek() {
            visit(change, line)?;
            changed.position += line.len();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Vec;

    fn diff(original: &str, formatted: &str) -> Vec<(char, String)> {
        let mut lines = Vec::new();
        diff_lines::<()>(original.as_bytes(), formatted.as_bytes(), |change, line| {
            let line = String::from_utf8(line.to_vec()).unwrap();
            lines.push((change.sign() as char, line));
            Ok(())
        })
        .unwrap();
        lines
    }

    fn lines(lines: &[(char, &str)]) -> Vec<(char, String)> {
        lines
            .iter()
            .map(|&(sign, line)| (sign, line.to_string()))
            .collect()
    }

    #[test]
    fn same_texts() {
        assert_eq!(
            diff("a\n  b\n", "a\n  b\n"),
            lines(&[(' ', "a\n"), (' ', "  b\n")])
        );
        assert_eq!(diff("", ""), lines(&[]));
    }

    #[test]
    fn consecutive_changes_deleted_before_inserted() {
        assert_eq!(
            diff("x\n  a    1\n  b    2\ny\n", "x\n  a  1\n  b  2\ny\n"),
            lines(&[
                (' ', "x\n"),
                ('-', "  a    1\n"),
                ('-', "  b    2\n"),
                ('+', "  a  1\n"),
                ('+', "  b  2\n"),
                (' ', "y\n"),
            ])
        );
    }

    #[test]
    fn blank_lines_inserted_deleted_and_changed() {
        assert_eq!(
            diff("a\nb\n\n\nc\n  \nd\n", "a\n\nb\n\nc\n\nd\n"),
            lines(&[
                (' ', "a\n"),
                ('+', "\n"),
                (' ', "b\n"),
                (' ', "\n"),
                ('-', "\n"),
                (' ', "c\n"),
                ('-', "  \n"),
                ('+', "\n"),
                (' ', "d\n"),
            ])
        );
    }

    #[test]
    fn newline_at_the_end() {
        assert_eq!(
            diff("a\nb", "a\nb\n"),
            lines(&[(' ', "a\n"), ('-', "b"), ('+', "b\n")])
        );
        assert_eq!(diff("a\r\n", "a\n"), lines(&[('-', "a\r\n"), ('+', "a\n")]));
    }

    #[test]
    fn lines_that_dont_correspond() {
        // the diff is right, although it is not the shortest
        assert_eq!(
            diff("a\nb\nc\n", "b\nc\n"),
            lines(&[
                ('-', "a\n"),
                ('-', "b\n"),
                ('-', "c\n"),
                ('+', "b\n"),
                ('+', "c\n"),
            ])
        );
        assert_eq!(diff("a\n", ""), lines(&[('-', "a\n")]));
        assert_eq!(diff("", "\n"), lines(&[('+', "\n")]));
    }

    #[test]
    fn blank_lines_at_the_start_and_the_end() {
        assert_eq!(
            diff("\n\na\n\n", "a\n"),
            lines(&[('-', "\n"), ('-', "\n"), (' ', "a\n"), ('-', "\n")])
        );
        assert_eq!(
            diff("a\n", "\na\n\n"),
            lines(&[('+', "\n"), (' ', "a\n"), ('+', "\n")])
        );
    }

    #[test]
    fn every_line_changed() {
        assert_eq!(
            diff("  a\n  b\n", "a\nb\n"),
            lines(&[('-', "  a\n"), ('-', "  b\n"), ('+', "a\n"), ('+', "b\n")])
        );
    }

    #[test]
    fn changes_separated_by_equal_blank_lines() {
        assert_eq!(
            diff("a  1\n\nb  1\n", "a 1\n\nb 1\n"),
            lines(&[
                ('-', "a  1\n"),
                ('+', "a 1\n"),
                (' ', "\n"),
                ('-', "b  1\n"),
                ('+', "b 1\n"),
            ])
        );
    }

    #[test]
    fn blank_last_line_without_newline() {
        assert_eq!(
            diff("a\n  ", "a\n\n"),
            lines(&[(' ', "a\n"), ('-', "  "), ('+', "\n")])
        );
        assert_eq!(diff("\n", ""), lines(&[('-', "\n")]));
    }

    #[test]
    fn carriage_returns_only_before_newlines_end_lines() {
        assert_eq!(diff("\r\r", "\n"), lines(&[('-', "\r\r"), ('+', "\n")]));
        assert_eq!(
            diff("a\rb\r\nc\n", "a\rb\nc\n"),
            lines(&[('-', "a\rb\r\n"), ('+', "a\rb\n"), (' ', "c\n")])
        );
    }

    #[test]
    fn diffs_of_formatted_corpus_rebuild_both_contents() {
        for entry in std::fs::read_dir("fuzz/corpus").unwrap() {
            let path = entry.unwrap().path();
            if !path.is_file() {
                continue;
            }
            let original = std::fs::read(&path).unwrap();
            let formatted = crate::format_journal_bytes(&original).unwrap();
            let (mut rebuilt_original, mut rebuilt_formatted) = (Vec::new(), Vec::new());
            // lines that are not blank, without whitespace
            let (mut deleted, mut inserted) = (Vec::new(), Vec::new());
            diff_lines::<()>(&original, &formatted, |change, line| {
                if change != Change::Insert {
                    rebuilt_original.extend_from_slice(line);
                }
                if change != Change::Delete {
                    rebuilt_formatted.extend_from_slice(line);
                }
                let content: Vec<u8> = line
                    .iter()
                    .copied()
                    .filter(|byte| !byte.is_ascii_whitespace())
                    .collect();
                match change {
                    Change::Delete if !content.is_empty() => deleted.push(content),
                    Change::Insert if !content.is_empty() => inserted.push(content),
                    _ => {}
                }
                Ok(())
            })
            .unwrap();
            assert!(rebuilt_original == original, "{path:?}");
            assert!(rebuilt_formatted == formatted, "{path:?}");
            // each changed line is deleted and inserted with other whitespace
            assert!(deleted == inserted, "{path:?}");
        }
    }
}
