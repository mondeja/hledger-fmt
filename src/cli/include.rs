//! Files included by the `include` directives of the formatted journals,
//! which are found and read like hledger 2.0 does, to know the decimal marks
//! that their `commodity` directives declare and the ones that they inherit
//! from the journals that include them.

use crate::file_path::FilePathOrStdin;
use crate::parser::{declare_included_decimal_marks, DecimalMarks, IncludedFiles};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Decimal marks of the files read for the journals formatted by a run of
/// the CLI, by their canonical paths
#[derive(Default)]
pub(super) struct Journals {
    /// Decimal marks that the files inherit from the first journal that
    /// includes them, which hledger declares before reading them
    inherited: HashMap<PathBuf, DecimalMarks<'static>>,
    /// Decimal marks declared by the `commodity` directives of the included
    /// files and of the files that they include, which don't depend on the
    /// journal that includes them, so each file is read once
    declared: HashMap<PathBuf, DecimalMarks<'static>>,
}

impl Journals {
    /// Read the journals to format that include others and aren't included
    /// by others, if there are more journals to format, to know the decimal
    /// marks that these ones inherit from them
    pub(super) fn read(journals: &[(FilePathOrStdin, Vec<u8>)]) -> Self {
        let mut read = Self::default();
        if journals.len() < 2 {
            return read;
        }
        let including: Vec<(&FilePathOrStdin, &[u8])> = journals
            .iter()
            .filter(|(journal, content)| {
                matches!(journal, FilePathOrStdin::FilePath(_)) && has_include_directive(content)
            })
            .map(|(journal, content)| (journal, &content[..]))
            .collect();
        for (journal, content) in roots(including) {
            let mut includes = Includes::new(journal, &mut read);
            declare_included_decimal_marks(content, &mut includes, &mut DecimalMarks::default());
        }
        read
    }

    /// Decimal marks that a journal to format inherits from the journals
    /// that include it
    pub(super) fn inherited(&mut self, journal: &FilePathOrStdin) -> DecimalMarks<'static> {
        if self.inherited.is_empty() {
            return DecimalMarks::default();
        }
        let FilePathOrStdin::FilePath(path) = journal else {
            return DecimalMarks::default();
        };
        path.canonicalize()
            .ok()
            .and_then(|canonical| self.inherited.remove(&canonical))
            .unwrap_or_default()
    }
}

/// If a journal has `include` directives, maybe inside comments
fn has_include_directive(content: &[u8]) -> bool {
    memchr::memmem::find_iter(content, b"include").any(|start| {
        (start == 0 || content[start - 1] == b'\n')
            && matches!(content.get(start + 7), Some(b' ' | b'\t'))
    })
}

/// The journals that include others that are not included by the others,
/// or all of them if each one is included by another, in a cycle
fn roots<'j>(
    including: Vec<(&'j FilePathOrStdin, &'j [u8])>,
) -> Vec<(&'j FilePathOrStdin, &'j [u8])> {
    if including.len() < 2 {
        return including;
    }
    let canonical_paths: Vec<Option<PathBuf>> = including
        .iter()
        .map(|(journal, _)| journal.file().and_then(|path| path.canonicalize().ok()))
        .collect();
    let mut included = Vec::new();
    for ((_, content), canonical) in including.iter().zip(&canonical_paths) {
        let Some(canonical) = canonical else {
            continue;
        };
        let mut paths = IncludedPaths {
            dir: parent_dir(canonical),
            paths: Vec::new(),
        };
        declare_included_decimal_marks(content, &mut paths, &mut DecimalMarks::default());
        // a journal can match its own include directives
        included.extend(paths.paths.into_iter().filter(|path| path != canonical));
    }
    let roots: Vec<_> = including
        .iter()
        .zip(&canonical_paths)
        .filter(|(_, canonical)| canonical.as_ref().map_or(true, |c| !included.contains(c)))
        .map(|(journal, _)| *journal)
        .collect();
    if roots.is_empty() {
        including
    } else {
        roots
    }
}

/// Canonical paths of the files included by the `include` directives of a
/// journal, without reading them
struct IncludedPaths {
    /// Directory of the journal
    dir: PathBuf,
    paths: Vec<PathBuf>,
}

impl IncludedFiles for IncludedPaths {
    fn include(&mut self, files: &[u8], _decimal_marks: &mut DecimalMarks<'_>) {
        self.paths.extend(
            matched_files(&self.dir, files)
                .into_iter()
                .filter_map(|path| path.canonicalize().ok()),
        );
    }
}

/// Files included by a journal, read when its `include` directives are
/// parsed
pub(super) struct Includes<'j> {
    /// Included journal
    journal: &'j FilePathOrStdin,
    /// Decimal marks of the files read
    journals: &'j mut Journals,
    /// Directory of the file being parsed, to which the paths of its `include`
    /// directives are relative, known when the first one is read
    dir: Option<PathBuf>,
    /// Canonical paths of the journal and the files being read, each one
    /// included by the previous one, to skip the files that would include
    /// themselves and to know when a file includes one that includes it,
    /// which is a cycle
    including: Vec<PathBuf>,
    /// Decimal marks inherited by the files being read
    inherited: Vec<DecimalMarks<'static>>,
    /// If a cycle was found, after which included files are not read, as
    /// hledger fails with it, instead of reading the files that the files of
    /// the cycle include in all their orders
    cycle: bool,
}

impl<'j> Includes<'j> {
    #[inline]
    pub(super) fn new(journal: &'j FilePathOrStdin, journals: &'j mut Journals) -> Self {
        Self {
            journal,
            journals,
            dir: None,
            including: Vec::new(),
            inherited: Vec::new(),
            cycle: false,
        }
    }

    /// Directory of the journal, which is the current directory for STDIN
    /// without the path of its journal, adding the journal to the including
    /// files
    #[cold]
    fn journal_dir(&mut self) -> PathBuf {
        match self.journal {
            FilePathOrStdin::FilePath(path) | FilePathOrStdin::Stdin(Some(path)) => {
                match path.canonicalize() {
                    Ok(canonical) => {
                        let dir = parent_dir(&canonical);
                        self.including.push(canonical);
                        dir
                    }
                    Err(_) => parent_dir(path),
                }
            }
            FilePathOrStdin::Stdin(None) => std::env::current_dir().unwrap_or_default(),
        }
    }
}

impl IncludedFiles for Includes<'_> {
    fn include(&mut self, files: &[u8], decimal_marks: &mut DecimalMarks<'_>) {
        let dir = match &self.dir {
            Some(dir) => dir.clone(),
            None => {
                let dir = self.journal_dir();
                self.dir = Some(dir.clone());
                dir
            }
        };
        // hledger fails when files can't be read, but formatting doesn't
        // need them, so their decimal marks are only unknown
        for path in matched_files(&dir, files) {
            if self.cycle {
                return;
            }
            let Ok(canonical) = path.canonicalize() else {
                continue;
            };
            if let Some(position) = self.including.iter().position(|file| *file == canonical) {
                // like hledger, a file can match its own include directives
                if position + 1 < self.including.len() {
                    self.cycle = true;
                }
                continue;
            }
            if let Some(declared) = self.journals.declared.get(&canonical) {
                decimal_marks.declare_included(declared);
                continue;
            }
            let Ok(content) = std::fs::read(&path) else {
                continue;
            };

            // the file inherits the decimal marks declared before, which are
            // the ones declared in the file being read and the ones that it
            // inherits
            let inherited = match self.inherited.last() {
                Some(inherited) => inherited.overlaid(decimal_marks),
                None => decimal_marks.to_static(),
            };
            if !self.journals.inherited.contains_key(&canonical) {
                self.journals
                    .inherited
                    .insert(canonical.clone(), inherited.to_static());
            }
            let mut declared = DecimalMarks::default();
            self.dir = Some(parent_dir(&canonical));
            self.including.push(canonical);
            self.inherited.push(inherited);
            declare_included_decimal_marks(&content, self, &mut declared);
            self.inherited.pop();
            let canonical = self.including.pop().unwrap_or_default();
            self.dir = Some(dir.clone());
            decimal_marks.declare_included(&declared);
            self.journals.declared.insert(canonical, declared);
        }
    }
}

/// Directory of a file
fn parent_dir(file: &Path) -> PathBuf {
    file.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// Journal files matched by the path or glob pattern of an `include`
/// directive, relative to the directory of the file that includes them,
/// sorted like hledger sorts them
fn matched_files(dir: &Path, files: &[u8]) -> Vec<PathBuf> {
    let Ok(files) = core::str::from_utf8(files) else {
        return Vec::new();
    };
    let (prefix, pattern) = split_format_prefix(files);
    if prefix.is_some_and(|format| format != "journal") {
        return Vec::new();
    }
    let Some(pattern) = expand_home(pattern) else {
        return Vec::new();
    };
    if pattern.is_empty() || pattern.contains("***") {
        return Vec::new();
    }
    let pattern = expand_double_stars(&pattern);
    let Some(mut matched) = glob(dir, &pattern) else {
        return Vec::new();
    };
    matched.retain(|path| path.is_file() && (prefix.is_some() || is_journal(path)));
    // without `.` components, like the absolute paths that hledger sorts
    let mut matched: Vec<PathBuf> = matched
        .into_iter()
        .map(|path| path.components().collect())
        .collect();
    matched.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));
    matched.dedup();
    matched
}

/// Split the format prefix of a path, like `journal:` in
/// `journal:2025.dat`, if it has one
fn split_format_prefix(path: &str) -> (Option<&str>, &str) {
    for format in ["journal", "timeclock", "timedot", "csv", "ssv", "tsv"] {
        if let Some(rest) = path.strip_prefix(format) {
            if let Some(rest) = rest.strip_prefix(':') {
                return (Some(format), rest);
            }
        }
    }
    (None, path)
}

/// If hledger reads a file as a journal by its extension, which are all
/// the files without the extensions of other formats
fn is_journal(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
        return true;
    };
    !["timeclock", "timedot", "csv", "ssv", "tsv", "rules"]
        .iter()
        .any(|other| extension.eq_ignore_ascii_case(other))
}

/// Expand a tilde at the start of a path to the home directory, none for
/// `~USERNAME`, which hledger doesn't support
fn expand_home(path: &str) -> Option<String> {
    let Some(rest) = path.strip_prefix('~') else {
        return Some(path.to_string());
    };
    let rest = match rest.chars().next() {
        None => "",
        Some('/' | '\\') => &rest[1..],
        Some(_) => return None,
    };
    #[allow(deprecated)]
    let home = std::env::home_dir()?;
    Some(home.join(rest).to_string_lossy().into_owned())
}

/// Make `**` followed by something other than a path separator match zero
/// or more directories and the start of file names, like zsh's
/// GLOB_STAR_SHORT, rewriting it as `**/*`, as hledger does
fn expand_double_stars(pattern: &str) -> String {
    let mut expanded = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(index) = rest.find("**") {
        let after = &rest[index + 2..];
        expanded.push_str(&rest[..index + 2]);
        if after.starts_with(|c| c != '/' && c != '\\') {
            expanded.push_str("/*");
        }
        rest = after;
    }
    expanded.push_str(rest);
    expanded
}

/// Component of a glob pattern, between path separators
#[cfg_attr(test, derive(Debug, PartialEq))]
enum Component<'p> {
    /// Name without wildcards
    Literal(&'p str),
    /// `**` followed by a path separator, which matches zero or more
    /// directories
    AnyDirectories,
    /// Name with wildcards
    Pattern(Vec<Token>),
}

/// Part of a component of a glob pattern
#[cfg_attr(test, derive(Debug, PartialEq))]
enum Token {
    Char(char),
    /// `?`
    AnyChar,
    /// `*`
    AnyChars,
    /// `[...]`, or `[!...]` and `[^...]` when negated
    Set {
        negated: bool,
        items: Vec<SetItem>,
    },
    /// `<m-n>`, which matches numbers from `m` to `n`, both optional
    NumberRange(Option<u64>, Option<u64>),
}

#[cfg_attr(test, derive(Debug, PartialEq))]
enum SetItem {
    Char(char),
    /// `a-z`
    Range(char, char),
    /// `[:alpha:]`...
    Class(CharacterClass),
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
enum CharacterClass {
    Alnum,
    Alpha,
    Blank,
    Cntrl,
    Digit,
    Graph,
    Lower,
    Print,
    Punct,
    Space,
    Upper,
    Xdigit,
}

impl CharacterClass {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "alnum" => Self::Alnum,
            "alpha" => Self::Alpha,
            "blank" => Self::Blank,
            "cntrl" => Self::Cntrl,
            "digit" => Self::Digit,
            "graph" => Self::Graph,
            "lower" => Self::Lower,
            "print" => Self::Print,
            "punct" => Self::Punct,
            "space" => Self::Space,
            "upper" => Self::Upper,
            "xdigit" => Self::Xdigit,
            _ => return None,
        })
    }

    fn contains(self, c: char) -> bool {
        match self {
            Self::Alnum => c.is_alphanumeric(),
            Self::Alpha => c.is_alphabetic(),
            Self::Blank => c == ' ' || c == '\t',
            Self::Cntrl => c.is_control(),
            Self::Digit => c.is_ascii_digit(),
            Self::Graph => !c.is_control() && !c.is_whitespace(),
            Self::Lower => c.is_lowercase(),
            Self::Print => !c.is_control(),
            Self::Punct => c.is_ascii_punctuation(),
            Self::Space => c.is_whitespace(),
            Self::Upper => c.is_uppercase(),
            Self::Xdigit => c.is_ascii_hexdigit(),
        }
    }
}

/// Paths matched by a glob pattern like the ones of the Glob library that
/// hledger uses, relative to a directory unless the pattern is absolute,
/// none if the pattern is invalid
fn glob(dir: &Path, pattern: &str) -> Option<Vec<PathBuf>> {
    // the start without wildcards is a path, which can be absolute
    let mut components = Vec::new();
    let mut literal_end = None;
    let mut start = 0;
    let mut names = pattern.split(std::path::is_separator).peekable();
    while let Some(name) = names.next() {
        let component = if name == "**" && names.peek().is_some() {
            Component::AnyDirectories
        } else {
            let tokens = parse_pattern(name)?;
            if tokens.iter().all(|token| matches!(token, Token::Char(_))) {
                Component::Literal(name)
            } else {
                Component::Pattern(tokens)
            }
        };
        if literal_end.is_none() && !matches!(component, Component::Literal(_)) {
            literal_end = Some(start);
        }
        if literal_end.is_some() {
            components.push(component);
        }
        start += name.len() + 1;
    }
    let Some(literal_end) = literal_end else {
        // not reading the directories, as hledger does for paths
        return Some(vec![dir.join(pattern)]);
    };
    let mut matched = Vec::new();
    walk(
        dir.join(&pattern[..literal_end]),
        &components,
        false,
        &mut matched,
    );
    Some(matched)
}

/// Parse the tokens of a component of a glob pattern, none if it is invalid
fn parse_pattern(name: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = name.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        i += 1;
        tokens.push(match c {
            '?' => Token::AnyChar,
            '*' => Token::AnyChars,
            '[' => {
                let (set, end) = parse_set(&chars, i)?;
                i = end;
                set
            }
            '<' => {
                let end = i + chars[i..].iter().position(|&c| c == '>')?;
                let range: String = chars[i..end].iter().collect();
                let (from, to) = range.split_once('-')?;
                let number = |digits: &str| -> Option<Option<u64>> {
                    if digits.is_empty() {
                        Some(None)
                    } else {
                        digits.parse().ok().map(Some)
                    }
                };
                i = end + 1;
                Token::NumberRange(number(from)?, number(to)?)
            }
            c => Token::Char(c),
        });
    }
    Some(tokens)
}

/// Parse a set of characters starting after its `[`, returning the index
/// after its `]`, none if it is not closed
fn parse_set(chars: &[char], start: usize) -> Option<(Token, usize)> {
    let mut i = start;
    let negated = matches!(chars.get(i), Some('!' | '^'));
    if negated {
        i += 1;
    }
    let mut items = Vec::new();
    // a `]` at the start is a character of the set
    if chars.get(i) == Some(&']') {
        items.push(SetItem::Char(']'));
        i += 1;
    }
    loop {
        match *chars.get(i)? {
            ']' => return Some((Token::Set { negated, items }, i + 1)),
            '[' if chars.get(i + 1) == Some(&':') => {
                let name_start = i + 2;
                let name_end = name_start
                    + chars[name_start..]
                        .windows(2)
                        .position(|w| w == [':', ']'])?;
                let name: String = chars[name_start..name_end].iter().collect();
                items.push(SetItem::Class(CharacterClass::from_name(&name)?));
                i = name_end + 2;
            }
            c if chars.get(i + 1) == Some(&'-') && chars.get(i + 2).is_some_and(|&e| e != ']') => {
                items.push(SetItem::Range(c, chars[i + 2]));
                i += 3;
            }
            c => {
                items.push(SetItem::Char(c));
                i += 1;
            }
        }
    }
}

/// Add to the matched paths the ones under a path matched by the components
/// of a glob pattern, which don't match names that start with a period in
/// the path if hidden
fn walk(path: PathBuf, components: &[Component], hidden: bool, matched: &mut Vec<PathBuf>) {
    let Some((component, rest)) = components.split_first() else {
        matched.push(path);
        return;
    };
    match component {
        Component::Literal(name) => {
            if !(hidden && name.starts_with('.')) {
                walk(path.join(name), rest, false, matched);
            }
        }
        Component::Pattern(tokens) => {
            let mut entries = entries(&path);
            // like the current and the parent directories for the library
            // of hledger, which wildcards don't match at the start of names
            if matches!(tokens.first(), Some(Token::Char('.'))) && !hidden {
                for name in [".", ".."] {
                    entries.push((name.to_string(), path.join(name)));
                }
            }
            for (name, entry) in entries {
                if matches_name(tokens, &name) && !(hidden && name.starts_with('.')) {
                    walk(entry, rest, false, matched);
                }
            }
        }
        Component::AnyDirectories => walk_any_directories(path, rest, true, matched),
    }
}

/// Add to the matched paths the ones matched by the components of a glob
/// pattern in a directory and its subdirectories, except the paths under
/// the names that start with a period directly inside the first one, which
/// the library of hledger doesn't search
fn walk_any_directories(
    path: PathBuf,
    components: &[Component],
    top: bool,
    matched: &mut Vec<PathBuf>,
) {
    walk(path.clone(), components, top, matched);
    let Ok(entries) = std::fs::read_dir(&path) else {
        return;
    };
    for entry in entries.flatten() {
        // symbolic links to directories are not followed, to avoid cycles
        if !entry.file_type().is_ok_and(|file_type| file_type.is_dir()) {
            continue;
        }
        if top && entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        walk_any_directories(entry.path(), components, false, matched);
    }
}

/// Names and paths of the entries of a directory, skipping the ones whose
/// names are not valid UTF-8
fn entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .collect()
}

/// If a file name is matched by the tokens of a component of a glob pattern,
/// where wildcards don't match a period at the start of the name
fn matches_name(tokens: &[Token], name: &str) -> bool {
    if name.starts_with('.') && !matches!(tokens.first(), Some(Token::Char('.'))) {
        return false;
    }
    let chars: Vec<char> = name.chars().collect();
    matches_tokens(tokens, &chars)
}

fn matches_tokens(tokens: &[Token], name: &[char]) -> bool {
    let Some((token, rest)) = tokens.split_first() else {
        return name.is_empty();
    };
    match token {
        Token::AnyChars => (0..=name.len()).any(|start| matches_tokens(rest, &name[start..])),
        Token::NumberRange(from, to) => {
            let digits = name.iter().take_while(|c| c.is_ascii_digit()).count();
            (1..=digits).any(|end| {
                let number: String = name[..end].iter().collect();
                number.parse::<u64>().is_ok_and(|number| {
                    from.map_or(true, |from| number >= from) && to.map_or(true, |to| number <= to)
                }) && matches_tokens(rest, &name[end..])
            })
        }
        _ => {
            let Some((&c, name)) = name.split_first() else {
                return false;
            };
            let matched = match token {
                Token::Char(expected) => c == *expected,
                Token::AnyChar => true,
                Token::Set { negated, items } => {
                    *negated
                        != items.iter().any(|item| match *item {
                            SetItem::Char(expected) => c == expected,
                            SetItem::Range(from, to) => (from..=to).contains(&c),
                            SetItem::Class(class) => class.contains(c),
                        })
                }
                Token::AnyChars | Token::NumberRange(..) => unreachable!(),
            };
            matched && matches_tokens(rest, name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Files of the directory where the patterns are matched
    const FILES: &[&str] = &[
        "main.journal",
        "a.journal",
        "b.j",
        "h.csv",
        "1.journal",
        ".g.journal",
        "[a.journal",
        "sub/c.journal",
        "sub/.g.journal",
        "sub/deep/d.journal",
        "sub/.x/y.journal",
        "sub/a/.x/y.journal",
        ".top/e.journal",
        "a-b/x.journal",
        "a/y.journal",
        "n/x1.journal",
        "n/x5.journal",
        "n/x12.journal",
    ];

    /// Path relative to a directory, with `/` as separator and without `..`
    fn relative(root: &Path, path: &Path) -> String {
        let mut names = Vec::new();
        for component in path.strip_prefix(root).unwrap().components() {
            match component {
                std::path::Component::ParentDir => {
                    names.pop();
                }
                std::path::Component::CurDir => {}
                name => names.push(name.as_os_str().to_string_lossy().into_owned()),
            }
        }
        names.join("/")
    }

    #[test]
    fn matches_files_like_hledger() {
        let root = tempfile::TempDir::new().unwrap();
        for file in FILES {
            let path = root.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        std::fs::create_dir(root.path().join("dir.journal")).unwrap();

        // directory of the including file, path or glob pattern of its
        // `include` directive and the files that hledger 2.0 reads, sorted
        // like it reads them, except the including file, which it skips, and
        // the files of other formats. None for invalid patterns.
        let cases: &[(&str, &str, &[&str])] = &[
            ("", "*.journal", &["1.journal", "[a.journal", "a.journal"]),
            (
                "",
                "**.journal",
                &[
                    "1.journal",
                    "[a.journal",
                    "a-b/x.journal",
                    "a.journal",
                    "a/y.journal",
                    "n/x1.journal",
                    "n/x12.journal",
                    "n/x5.journal",
                    "sub/.x/y.journal",
                    "sub/a/.x/y.journal",
                    "sub/c.journal",
                    "sub/deep/d.journal",
                ],
            ),
            (
                "",
                "**/*.journal",
                &[
                    "1.journal",
                    "[a.journal",
                    "a-b/x.journal",
                    "a.journal",
                    "a/y.journal",
                    "n/x1.journal",
                    "n/x12.journal",
                    "n/x5.journal",
                    "sub/.x/y.journal",
                    "sub/a/.x/y.journal",
                    "sub/c.journal",
                    "sub/deep/d.journal",
                ],
            ),
            ("", "sub/**", &["sub/c.journal"]),
            (
                "",
                "sub/**/*.journal",
                &["sub/a/.x/y.journal", "sub/c.journal", "sub/deep/d.journal"],
            ),
            (
                "",
                "sub/**.journal",
                &["sub/a/.x/y.journal", "sub/c.journal", "sub/deep/d.journal"],
            ),
            ("", "**/d.journal", &["sub/deep/d.journal"]),
            ("", "sub/*", &["sub/c.journal"]),
            ("", "?.journal", &["1.journal", "a.journal"]),
            ("", "[a-b].*", &["a.journal", "b.j"]),
            ("", "[!a].journal", &["1.journal"]),
            ("", "[^1m].journal", &["a.journal"]),
            ("", "n/x<1-5>.journal", &["n/x1.journal", "n/x5.journal"]),
            (
                "",
                "n/x<->.journal",
                &["n/x1.journal", "n/x12.journal", "n/x5.journal"],
            ),
            ("", "n/x<5->.journal", &["n/x12.journal", "n/x5.journal"]),
            ("", "n/x<-4>.journal", &["n/x1.journal"]),
            ("", "[[:digit:]].journal", &["1.journal"]),
            ("", "sub/.*", &["sub/.g.journal"]),
            ("", "a*/*.journal", &["a-b/x.journal", "a/y.journal"]),
            ("", "*/y.journal", &["a/y.journal"]),
            ("", "n/x[0-9].journal", &["n/x1.journal", "n/x5.journal"]),
            ("", "n/*1*", &["n/x1.journal", "n/x12.journal"]),
            ("", "sub/../a.journal", &["a.journal"]),
            ("", "./a.journal", &["a.journal"]),
            ("", "a.journal", &["a.journal"]),
            ("", "missing.journal", &[]),
            ("", "dir.journal", &[]),
            ("", "journal:b.j", &["b.j"]),
            ("", "[]a].journal", &["a.journal"]),
            ("", "[!]].journal", &["1.journal", "a.journal"]),
            ("", "sub/**/.x/*.journal", &["sub/a/.x/y.journal"]),
            ("", "*.j", &["b.j"]),
            ("", "**/.g.journal", &["sub/.g.journal"]),
            (
                "",
                "**/.x/y.journal",
                &["sub/.x/y.journal", "sub/a/.x/y.journal"],
            ),
            (
                "",
                "sub/**/**/*.journal",
                &["sub/a/.x/y.journal", "sub/c.journal", "sub/deep/d.journal"],
            ),
            ("", "sub/.*/y.journal", &["sub/.x/y.journal"]),
            ("", "[a.journal", &[]),
            ("", "x<a>.journal", &[]),
            ("", "***.journal", &[]),
            ("", "h.csv", &[]),
            ("", "csv:a.journal", &[]),
            ("", "timedot:a.journal", &[]),
            ("", "~user/a.journal", &[]),
            (
                "",
                "sub/.?/*.journal",
                &["1.journal", "[a.journal", "a.journal", "sub/.x/y.journal"],
            ),
            (
                "sub",
                ".*/*.journal",
                &[
                    "1.journal",
                    "[a.journal",
                    "a.journal",
                    "main.journal",
                    "sub/.x/y.journal",
                    "sub/c.journal",
                ],
            ),
            (
                "sub",
                "../*.journal",
                &["1.journal", "[a.journal", "a.journal", "main.journal"],
            ),
            ("sub", "../**/c.journal", &["sub/c.journal"]),
        ];
        for (dir, pattern, expected) in cases {
            let matched: Vec<String> = matched_files(&root.path().join(dir), pattern.as_bytes())
                .iter()
                .map(|path| relative(root.path(), path))
                .filter(|path| !dir.is_empty() || path != "main.journal")
                .collect();
            assert_eq!(matched, *expected, "pattern {pattern:?} in {dir:?}");
        }
    }

    #[test]
    fn finds_include_directives() {
        assert!(has_include_directive(b"include a.journal\n"));
        assert!(has_include_directive(b"; x\ninclude\ta.journal"));
        assert!(!has_include_directive(b"; include a.journal\n"));
        assert!(!has_include_directive(b"  include a.journal\n"));
        assert!(!has_include_directive(b"includes a.journal\n"));
        assert!(!has_include_directive(b"include"));
    }

    #[test]
    fn expands_double_stars_like_hledger() {
        assert_eq!(expand_double_stars("**.journal"), "**/*.journal");
        assert_eq!(expand_double_stars("a/**.j"), "a/**/*.j");
        assert_eq!(expand_double_stars("**/*.journal"), "**/*.journal");
        assert_eq!(expand_double_stars("a/**"), "a/**");
        assert_eq!(expand_double_stars("**x/**y"), "**/*x/**/*y");
    }

    #[test]
    fn splits_format_prefixes() {
        assert_eq!(
            split_format_prefix("journal:a.dat"),
            (Some("journal"), "a.dat")
        );
        assert_eq!(
            split_format_prefix("timedot:a.md"),
            (Some("timedot"), "a.md")
        );
        assert_eq!(
            split_format_prefix("rules:a.rules"),
            (None, "rules:a.rules")
        );
        assert_eq!(
            split_format_prefix("C:\\a.journal"),
            (None, "C:\\a.journal")
        );
    }
}
