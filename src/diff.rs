//! Diffs between journals and their formatted contents.
//!
//! Formatting only changes whitespace and keeps the lines with other
//! characters in the same order, so the lines of both are aligned in one
//! pass, instead of searching for the shortest diff between any texts, and
//! grouped in the hunks of unified diffs.

use crate::Vec;
use core::ops::Range;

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

/// Consecutive changed lines: the deleted lines of the original content and
/// the inserted lines of the formatted content, as their ranges of bytes
struct Changes {
    deleted: Range<usize>,
    inserted: Range<usize>,
}

/// Step of the walk through the lines of a journal and its formatted content
enum Step<'a> {
    /// Line that is equal in both
    Equal(&'a [u8]),
    /// Consecutive changes, with their numbers of deleted and inserted lines
    Changes {
        changes: Changes,
        deleted_lines: usize,
        inserted_lines: usize,
    },
}

/// Walk through the lines of a journal and its formatted content, in order.
///
/// The lines that are not blank are paired in order, like the blank lines
/// between them, and the paired lines that differ and the blank lines that
/// one of them has in excess are changes. The diff is right even if the
/// lines that are not blank don't correspond, but then it is not the
/// shortest.
fn walk<'a, E>(
    original: &'a [u8],
    formatted: &'a [u8],
    mut step: impl FnMut(Step<'a>) -> Result<(), E>,
) -> Result<(), E> {
    let mut deleted = Lines {
        text: original,
        position: 0,
    };
    let mut inserted = Lines {
        text: formatted,
        position: 0,
    };
    // starts of the changes not walked yet, and their lines
    let mut changes_start = (0, 0);
    let mut changed_lines = (0, 0);
    loop {
        match (deleted.peek(), inserted.peek()) {
            (None, None) => break,
            (Some(a), Some(b)) if is_blank(a) == is_blank(b) => {
                if a == b {
                    walk_changes(&deleted, &inserted, changes_start, changed_lines, &mut step)?;
                    step(Step::Equal(a))?;
                    changes_start = (deleted.position + a.len(), inserted.position + b.len());
                    changed_lines = (0, 0);
                } else {
                    changed_lines.0 += 1;
                    changed_lines.1 += 1;
                }
                deleted.position += a.len();
                inserted.position += b.len();
            }
            // the lines after the end of the other one, or a blank line in
            // excess in one of them
            (Some(a), None) => {
                deleted.position += a.len();
                changed_lines.0 += 1;
            }
            (Some(a), Some(_)) if is_blank(a) => {
                deleted.position += a.len();
                changed_lines.0 += 1;
            }
            (_, Some(b)) => {
                inserted.position += b.len();
                changed_lines.1 += 1;
            }
        }
    }
    walk_changes(&deleted, &inserted, changes_start, changed_lines, &mut step)
}

/// Walk the changes from their starts until the current lines, if there are
#[inline]
fn walk_changes<'a, E>(
    deleted: &Lines<'a>,
    inserted: &Lines<'a>,
    (deleted_start, inserted_start): (usize, usize),
    (deleted_lines, inserted_lines): (usize, usize),
    step: &mut impl FnMut(Step<'a>) -> Result<(), E>,
) -> Result<(), E> {
    if deleted_lines == 0 && inserted_lines == 0 {
        return Ok(());
    }
    step(Step::Changes {
        changes: Changes {
            deleted: deleted_start..deleted.position,
            inserted: inserted_start..inserted.position,
        },
        deleted_lines,
        inserted_lines,
    })
}

/// Visit the lines of a text, with the same change
fn visit_lines<'a, E>(
    text: &'a [u8],
    change: Change,
    visit: &mut impl FnMut(Change, &'a [u8]) -> Result<(), E>,
) -> Result<(), E> {
    let mut lines = Lines { text, position: 0 };
    while let Some(line) = lines.peek() {
        visit(change, line)?;
        lines.position += line.len();
    }
    Ok(())
}

/// Visit the lines of the diff between a journal and its formatted content,
/// in order, each one with its newline if it has one. Consecutive changes are
/// visited as all their deleted lines before all their inserted lines, like
/// diffs show them.
#[cfg(test)]
pub(crate) fn diff_lines<'a, E>(
    original: &'a [u8],
    formatted: &'a [u8],
    mut visit: impl FnMut(Change, &'a [u8]) -> Result<(), E>,
) -> Result<(), E> {
    walk(original, formatted, |step| match step {
        Step::Equal(line) => visit(Change::Equal, line),
        Step::Changes { changes, .. } => {
            visit_lines(&original[changes.deleted], Change::Delete, &mut visit)?;
            visit_lines(&formatted[changes.inserted], Change::Insert, &mut visit)
        }
    })
}

/// Hunk of a unified diff: consecutive changes and equal lines around them
pub(crate) struct Hunk<'a, 'c> {
    original: &'a [u8],
    formatted: &'a [u8],
    start: Position,
    end: Position,
    /// Consecutive changes of the hunk, separated by equal lines
    changes: &'c [Changes],
}

impl<'a> Hunk<'a, '_> {
    /// Visit the lines of the hunk, in order, each one with its newline if
    /// it has one, and the consecutive changes as their deleted lines before
    /// their inserted lines
    pub(crate) fn lines<E>(
        &self,
        mut visit: impl FnMut(Change, &'a [u8]) -> Result<(), E>,
    ) -> Result<(), E> {
        // the lines between the changes are equal in both contents
        let mut equal_start = self.start.original;
        for changes in self.changes {
            let equal = &self.original[equal_start..changes.deleted.start];
            visit_lines(equal, Change::Equal, &mut visit)?;
            let deleted = &self.original[changes.deleted.clone()];
            visit_lines(deleted, Change::Delete, &mut visit)?;
            let inserted = &self.formatted[changes.inserted.clone()];
            visit_lines(inserted, Change::Insert, &mut visit)?;
            equal_start = changes.deleted.end;
        }
        let equal = &self.original[equal_start..self.end.original];
        visit_lines(equal, Change::Equal, &mut visit)
    }
}

/// Header of the hunk, like `@@ -1,4 +1,3 @@`
impl core::fmt::Display for Hunk<'_, '_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let (start, end) = (self.start, self.end);
        f.write_str("@@ -")?;
        write_range(
            f,
            start.original_lines,
            end.original_lines - start.original_lines,
        )?;
        f.write_str(" +")?;
        write_range(
            f,
            start.formatted_lines,
            end.formatted_lines - start.formatted_lines,
        )?;
        f.write_str(" @@")
    }
}

/// Write the lines of a hunk like unified diffs: its first line and its
/// number of lines, only the first line if it has one, and the line before
/// it if it has none
fn write_range(f: &mut core::fmt::Formatter<'_>, start: usize, lines: usize) -> core::fmt::Result {
    match lines {
        0 => write!(f, "{start},0"),
        1 => write!(f, "{}", start + 1),
        _ => write!(f, "{},{lines}", start + 1),
    }
}

/// Bytes and lines of the original and the formatted contents before a line
#[derive(Clone, Copy, Default)]
struct Position {
    original: usize,
    formatted: usize,
    original_lines: usize,
    formatted_lines: usize,
}

impl Position {
    /// Position some lines before, which are equal in both contents
    fn before_equal_lines(self, original: &[u8], lines: usize) -> Self {
        let mut start = self.original;
        for _ in 0..lines {
            // the line before ends with a newline
            start = memchr::memrchr(b'\n', &original[..start - 1]).map_or(0, |newline| newline + 1);
        }
        let bytes = self.original - start;
        Self {
            original: start,
            formatted: self.formatted - bytes,
            original_lines: self.original_lines - lines,
            formatted_lines: self.formatted_lines - lines,
        }
    }
}

/// Visit the hunks of the unified diff between a journal and its formatted
/// content, each one with its changes and up to `context` equal lines
/// before and after them. The changes separated by up to two times
/// `context` equal lines are in the same hunk.
pub(crate) fn diff_hunks<'a, E>(
    original: &'a [u8],
    formatted: &'a [u8],
    context: usize,
    mut visit: impl FnMut(Hunk<'a, '_>) -> Result<(), E>,
) -> Result<(), E> {
    // position after the lines walked
    let mut position = Position::default();
    // start and end of the hunk not visited yet, and its changes
    let mut hunk: Option<(Position, Position)> = None;
    let mut hunk_changes = Vec::new();
    // equal lines since the last changes, or since the start
    let mut equal_lines = 0;
    walk(original, formatted, |step| {
        match step {
            Step::Equal(line) => {
                position.original += line.len();
                position.formatted += line.len();
                position.original_lines += 1;
                position.formatted_lines += 1;
                equal_lines += 1;
                if let Some((start, end)) = hunk {
                    if equal_lines <= context {
                        hunk = Some((start, position));
                    } else if equal_lines > 2 * context {
                        hunk = None;
                        visit(Hunk {
                            original,
                            formatted,
                            start,
                            end,
                            changes: &hunk_changes,
                        })?;
                        hunk_changes.clear();
                    }
                }
            }
            Step::Changes {
                changes,
                deleted_lines,
                inserted_lines,
            } => {
                let start = match hunk {
                    Some((start, _)) => start,
                    None => position.before_equal_lines(original, equal_lines.min(context)),
                };
                equal_lines = 0;
                position.original = changes.deleted.end;
                position.formatted = changes.inserted.end;
                position.original_lines += deleted_lines;
                position.formatted_lines += inserted_lines;
                hunk_changes.push(changes);
                hunk = Some((start, position));
            }
        }
        Ok(())
    })?;
    match hunk {
        Some((start, end)) => visit(Hunk {
            original,
            formatted,
            start,
            end,
            changes: &hunk_changes,
        }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Hunks of a diff, each one with its header and its lines
    fn hunks(original: &str, formatted: &str, context: usize) -> Vec<String> {
        let mut hunks = Vec::new();
        diff_hunks::<()>(original.as_bytes(), formatted.as_bytes(), context, |hunk| {
            let mut text = format!("{hunk}\n");
            hunk.lines(|change, line| {
                text.push(change.sign() as char);
                text.push_str(core::str::from_utf8(line).unwrap());
                Ok(())
            })?;
            hunks.push(text);
            Ok(())
        })
        .unwrap();
        hunks
    }

    #[test]
    fn hunks_with_context_around_changes() {
        let original = "1\n2 \n3\n4\n5\n6\n7\n8\n9 \n10\n";
        let formatted = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
        // fewer lines of context at the start and at the end
        assert_eq!(
            hunks(original, formatted, 2),
            [
                "@@ -1,4 +1,4 @@\n 1\n-2 \n+2\n 3\n 4\n",
                "@@ -7,4 +7,4 @@\n 7\n 8\n-9 \n+9\n 10\n",
            ]
        );
        // the changes separated by up to two times the context are in the
        // same hunk
        assert_eq!(
            hunks(original, formatted, 3),
            [concat!(
                "@@ -1,10 +1,10 @@\n",
                " 1\n-2 \n+2\n 3\n 4\n 5\n 6\n 7\n 8\n-9 \n+9\n 10\n"
            )]
        );
        assert_eq!(
            hunks(original, formatted, 0),
            ["@@ -2 +2 @@\n-2 \n+2\n", "@@ -9 +9 @@\n-9 \n+9\n"]
        );
        assert_eq!(hunks(formatted, formatted, 3), Vec::<String>::new());
    }

    #[test]
    fn hunks_without_lines_start_at_the_line_before() {
        assert_eq!(hunks("a\n", "a\n\n", 0), ["@@ -1,0 +2 @@\n+\n"]);
        assert_eq!(hunks("a\n\n", "a\n", 0), ["@@ -2 +1,0 @@\n-\n"]);
        assert_eq!(hunks("", "\n", 3), ["@@ -0,0 +1 @@\n+\n"]);
        assert_eq!(hunks("\n", "", 3), ["@@ -1 +0,0 @@\n-\n"]);
    }

    #[test]
    fn hunks_of_formatted_corpus_rebuild_the_formatted_contents() {
        let mut directories = vec![std::path::PathBuf::from("fuzz/corpus")];
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    directories.push(path);
                    continue;
                }
                let original = std::fs::read(&path).unwrap();
                let Ok(formatted) = crate::format_journal_bytes(&original) else {
                    continue;
                };
                let original_lines: Vec<&[u8]> =
                    original.split_inclusive(|&byte| byte == b'\n').collect();
                for context in [0, 1, 3] {
                    // apply the hunks to the original content, like patches
                    let mut patched = Vec::new();
                    let mut patched_lines = 0;
                    let mut next_line = 0;
                    diff_hunks::<()>(&original, &formatted, context, |hunk| {
                        let (start, end) = (hunk.start, hunk.end);
                        assert!(next_line == 0 || start.original_lines > next_line);
                        for line in &original_lines[next_line..start.original_lines] {
                            patched.extend_from_slice(line);
                            patched_lines += 1;
                        }
                        assert_eq!(start.formatted_lines, patched_lines, "{path:?}");
                        let (mut deleted, mut inserted) = (0, 0);
                        hunk.lines(|change, line| {
                            if change != Change::Insert {
                                assert!(line == original_lines[start.original_lines + deleted]);
                                deleted += 1;
                            }
                            if change != Change::Delete {
                                patched.extend_from_slice(line);
                                inserted += 1;
                            }
                            Ok(())
                        })?;
                        assert_eq!(
                            (deleted, inserted),
                            (
                                end.original_lines - start.original_lines,
                                end.formatted_lines - start.formatted_lines
                            ),
                            "{path:?}"
                        );
                        patched_lines += inserted;
                        next_line = end.original_lines;
                        Ok(())
                    })
                    .unwrap();
                    for line in &original_lines[next_line..] {
                        patched.extend_from_slice(line);
                    }
                    assert!(patched == formatted, "{path:?}, context {context}");
                }
            }
        }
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
