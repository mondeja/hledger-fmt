//! Rules of the `.gitignore` files of git repositories, to skip the files
//! and directories that they ignore when walking directories.
//!
//! The rules follow the ones of git, described in gitignore(5): the patterns
//! of the `.gitignore` files of a directory and its parent directories, up to
//! the root of the repository, and of `info/exclude`, are only applied inside
//! repositories, with the deepest `.gitignore` file taking precedence and,
//! inside a file, the last matching pattern. Matching is case insensitive if
//! `core.ignoreCase` is enabled in the configuration of the repository, and
//! global excludes files (`core.excludesFile`) are not read.

use std::{ffi::OsStr, path::Path};

/// If the files and directories ignored by `.gitignore` files are skipped,
/// configured by the `HLEDGER_FMT_GITIGNORE` environment variable
pub(super) fn follow_gitignore() -> bool {
    let compile_time_value = option_env!("HLEDGER_FMT_GITIGNORE")
        .and_then(|s| s.parse().ok())
        .unwrap_or(true);

    #[cfg(feature = "env")]
    {
        std::env::var("HLEDGER_FMT_GITIGNORE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(compile_time_value)
    }

    #[cfg(not(feature = "env"))]
    {
        compile_time_value
    }
}

/// Rules of the repositories that contain the directories being walked
pub(super) struct GitIgnore {
    /// One frame for each directory being walked, from the root of the walk
    /// or the root of its repository to the current directory
    frames: Vec<Frame>,
    /// Path relative to the root of its repository of the last entry
    /// checked, which is the next directory entered
    entry_path: Vec<u8>,
}

/// Rules of a directory being walked
struct Frame {
    /// Path of the directory relative to the root of its repository, with
    /// `/` separators, empty for the root
    base: Vec<u8>,
    /// Patterns of the `.gitignore` file of the directory
    patterns: Vec<Pattern>,
    /// Rules of the repository if the directory is its root
    repository: Option<Repository>,
}

/// Rules of a repository that are not in its `.gitignore` files
struct Repository {
    /// Patterns of `info/exclude`
    exclude: Vec<Pattern>,
    /// If `core.ignoreCase` is enabled in its configuration
    ignore_case: bool,
}

impl GitIgnore {
    /// Rules to walk the directory `root`
    ///
    /// The `.gitignore` files of the directories above `root` apply to it
    /// too, from the root of its repository. `root` itself is walked even if
    /// they ignore it.
    pub(super) fn for_root(root: &Path) -> Self {
        let mut gitignore = Self {
            frames: Vec::new(),
            entry_path: Vec::new(),
        };
        if let Ok(absolute_root) = root.canonicalize() {
            let parents: Vec<&Path> = absolute_root.ancestors().skip(1).collect();
            if let Some(repository_index) = parents.iter().position(|dir| has_git(dir)) {
                for (i, dir) in parents[..=repository_index].iter().rev().enumerate() {
                    if i > 0 {
                        gitignore.set_entry_path(dir.file_name().unwrap_or_default());
                    }
                    let gitignore_file = dir.join(".gitignore").is_file();
                    gitignore.enter(dir, i == 0, gitignore_file);
                }
                gitignore.set_entry_path(absolute_root.file_name().unwrap_or_default());
            }
        }
        gitignore
    }

    /// Enter a directory of the walk, the last entry checked, reading its
    /// rules from its `.gitignore` file and, if it has `.git`, as the root
    /// of a repository, from `info/exclude`
    pub(super) fn enter(&mut self, dir: &Path, git: bool, gitignore_file: bool) {
        let path = if git {
            Vec::new()
        } else {
            core::mem::take(&mut self.entry_path)
        };
        let repository = git.then(|| {
            let common_dir = git_common_dir(dir);
            Repository {
                exclude: read_patterns(&common_dir.join("info").join("exclude")),
                ignore_case: read_ignore_case(&common_dir.join("config")),
            }
        });
        // outside repositories `.gitignore` files are not followed
        let in_repository = git || self.frames.iter().any(|frame| frame.repository.is_some());
        let patterns = if gitignore_file && in_repository {
            read_patterns(&dir.join(".gitignore"))
        } else {
            Vec::new()
        };
        self.frames.push(Frame {
            base: path,
            patterns,
            repository,
        });
    }

    /// Set the path of an entry of the last directory entered
    fn set_entry_path(&mut self, name: &OsStr) {
        self.entry_path.clear();
        if let Some(frame) = self.frames.last() {
            self.entry_path.extend_from_slice(&frame.base);
        }
        if !self.entry_path.is_empty() {
            self.entry_path.push(b'/');
        }
        self.entry_path.extend_from_slice(name.as_encoded_bytes());
    }

    /// Leave the last directory entered
    pub(super) fn leave(&mut self) {
        self.frames.pop();
    }

    /// If an entry of the last directory entered is ignored, as `.git` is
    pub(super) fn is_ignored(&mut self, name: &OsStr, is_dir: bool) -> bool {
        if name == ".git" {
            return true;
        }
        self.set_entry_path(name);
        self.matches(&self.entry_path, is_dir)
    }

    /// If the rules ignore a path relative to the root of its repository
    fn matches(&self, path: &[u8], is_dir: bool) -> bool {
        // only the rules of the innermost repository apply, from its root
        let Some(root) = self
            .frames
            .iter()
            .rposition(|frame| frame.repository.is_some())
        else {
            return false;
        };
        let frames = &self.frames[root..];
        let Some(repository) = &frames[0].repository else {
            return false;
        };
        let name = match memchr::memrchr(b'/', path) {
            Some(slash) => &path[slash + 1..],
            None => path,
        };
        for frame in frames.iter().rev() {
            // the path relative to the directory of the frame
            let relative_path = if frame.base.is_empty() {
                path
            } else {
                &path[frame.base.len() + 1..]
            };
            let entry = Entry {
                path: relative_path,
                name,
                is_dir,
            };
            if let Some(pattern) =
                last_matching_pattern(&frame.patterns, &entry, repository.ignore_case)
            {
                return !pattern.negated;
            }
        }
        let entry = Entry { path, name, is_dir };
        last_matching_pattern(&repository.exclude, &entry, repository.ignore_case)
            .is_some_and(|pattern| !pattern.negated)
    }
}

/// If a directory is the root of a repository, as it has `.git`
fn has_git(dir: &Path) -> bool {
    dir.join(".git").exists()
}

/// Directory with the files shared by the worktrees of the repository whose
/// root is `dir`, like `info/exclude` and `config`
///
/// In worktrees and submodules `.git` is a file with the path of the git
/// directory, which can have a `commondir` file with the path of the
/// directory shared by the worktrees of a repository.
fn git_common_dir(dir: &Path) -> std::path::PathBuf {
    let dot_git = dir.join(".git");
    match std::fs::read_to_string(&dot_git) {
        Ok(content) => match content.trim_end().strip_prefix("gitdir:") {
            Some(git_dir) => {
                let git_dir = dir.join(git_dir.trim());
                match std::fs::read_to_string(git_dir.join("commondir")) {
                    Ok(common_dir) => git_dir.join(common_dir.trim_end()),
                    Err(_) => git_dir,
                }
            }
            None => dot_git,
        },
        Err(_) => dot_git,
    }
}

/// If `core.ignoreCase` is enabled in a git configuration file, which git
/// enables in repositories created in file systems that are not case
/// sensitive, like the default ones of macOS and Windows.
///
/// Like git, sections and keys are case insensitive, a key without value is
/// true, and the last value of the key is the one used. Included files are
/// not read.
fn read_ignore_case(config_path: &Path) -> bool {
    let Ok(config) = std::fs::read_to_string(config_path) else {
        return false;
    };
    let mut in_core = false;
    let mut ignore_case = false;
    for line in config.lines() {
        let line = line.trim();
        if let Some(section) = line.strip_prefix('[') {
            let name = section.split(']').next().unwrap_or_default().trim();
            in_core = name.eq_ignore_ascii_case("core");
            continue;
        }
        if !in_core {
            continue;
        }
        let (key, value) = match line.split_once('=') {
            Some((key, value)) => (key.trim(), Some(value)),
            None => (line, None),
        };
        if !key.eq_ignore_ascii_case("ignorecase") {
            continue;
        }
        ignore_case = match value {
            None => true,
            Some(value) => {
                // without comments nor quotes
                let value = value.split(['#', ';']).next().unwrap_or_default();
                let value = value.trim().trim_matches('"').trim();
                ["true", "yes", "on", "1"]
                    .iter()
                    .any(|true_value| value.eq_ignore_ascii_case(true_value))
            }
        };
    }
    ignore_case
}

/// An entry of a directory, to match it with patterns
struct Entry<'p> {
    /// Path relative to the directory of the patterns
    path: &'p [u8],
    name: &'p [u8],
    is_dir: bool,
}

/// A pattern of a `.gitignore` file
///
/// Like git does, the start of the pattern without wildcards is compared
/// with the start of the path before matching the rest of the pattern, as a
/// pattern on its own, with the rest of the path. So in `a**/b` the `**` is
/// at the start of a pattern and matches any number of directories, like in
/// `**/b`, while by gitignore(5) it would be like `*` as there is no slash
/// before it.
struct Pattern {
    /// Start of the pattern without wildcards nor backslashes
    prefix: Vec<u8>,
    /// Parts between slashes of the rest of the pattern
    segments: Vec<Segment>,
    /// If it starts with `!`, re-including what previous patterns exclude
    negated: bool,
    /// If it ends with `/`, matching only directories
    dir_only: bool,
    /// If it has no slash, matching the name of the entries at any level
    /// instead of their paths relative to the directory of the pattern
    basename: bool,
}

/// A part of a pattern between slashes
enum Segment {
    /// `**`, matching any number of directories, at least one if it is
    /// followed by an escaped slash
    AnyDirectories { at_least_one: bool },
    /// Glob matching the name of a directory or a file
    Glob(Vec<Token>),
}

/// A part of a glob, matching one byte except `*`
enum Token {
    Byte(u8),
    /// `?`
    AnyByte,
    /// `*`, matching any number of bytes
    AnyBytes,
    /// Bracket expression, like `[a-z]` or `[!a]`
    Set {
        negated: bool,
        items: Vec<SetItem>,
    },
}

/// A member of a bracket expression
enum SetItem {
    Byte(u8),
    Range(u8, u8),
    /// Character class, like `[:alpha:]`
    Class(CharacterClass),
}

/// Character class of the C locale
#[derive(Clone, Copy)]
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
    /// Class by its name, none if it is unknown
    fn from_name(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"alnum" => Self::Alnum,
            b"alpha" => Self::Alpha,
            b"blank" => Self::Blank,
            b"cntrl" => Self::Cntrl,
            b"digit" => Self::Digit,
            b"graph" => Self::Graph,
            b"lower" => Self::Lower,
            b"print" => Self::Print,
            b"punct" => Self::Punct,
            b"space" => Self::Space,
            b"upper" => Self::Upper,
            b"xdigit" => Self::Xdigit,
            _ => return None,
        })
    }

    /// If the class has a byte, in lower case if ignoring case, when
    /// `upper` has all the letters
    fn contains(self, byte: u8, ignore_case: bool) -> bool {
        match self {
            Self::Alnum => byte.is_ascii_alphanumeric(),
            Self::Alpha => byte.is_ascii_alphabetic(),
            Self::Blank => matches!(byte, b' ' | b'\t'),
            Self::Cntrl => byte.is_ascii_control(),
            Self::Digit => byte.is_ascii_digit(),
            Self::Graph => byte.is_ascii_graphic(),
            Self::Lower => byte.is_ascii_lowercase(),
            Self::Print => byte == b' ' || byte.is_ascii_graphic(),
            Self::Punct => byte.is_ascii_punctuation(),
            Self::Space => matches!(byte, b' ' | b'\t' | b'\n' | b'\r'),
            Self::Upper => byte.is_ascii_uppercase() || (ignore_case && byte.is_ascii_lowercase()),
            Self::Xdigit => byte.is_ascii_hexdigit(),
        }
    }
}

impl Pattern {
    /// Parse a line of a `.gitignore` file, which is not empty nor a comment
    /// and has no trailing spaces, none if it can't match anything
    fn parse(line: &[u8]) -> Option<Self> {
        let (negated, glob) = match line.strip_prefix(b"!") {
            Some(glob) => (true, glob),
            None => (false, line),
        };
        let (dir_only, glob) = match glob.strip_suffix(b"/") {
            Some(glob) => (true, glob),
            None => (false, glob),
        };
        // a slash at the start or in the middle anchors the pattern to its
        // directory, otherwise it can match at any level
        let basename = !glob.contains(&b'/');
        let glob = if basename {
            glob
        } else {
            glob.strip_prefix(b"/").unwrap_or(glob)
        };
        let prefix_length = glob
            .iter()
            .position(|byte| matches!(byte, b'*' | b'?' | b'[' | b'\\'))
            .unwrap_or(glob.len());
        Some(Self {
            prefix: glob[..prefix_length].to_vec(),
            segments: if prefix_length == glob.len() {
                Vec::new()
            } else {
                parse_segments(&glob[prefix_length..])?
            },
            negated,
            dir_only,
            basename,
        })
    }

    /// If the pattern matches an entry, ignoring case or not
    fn matches(&self, entry: &Entry, ignore_case: bool) -> bool {
        if self.dir_only && !entry.is_dir {
            return false;
        }
        let text = if self.basename {
            entry.name
        } else {
            entry.path
        };
        let prefix = &self.prefix[..];
        let starts_with_prefix = text.len() >= prefix.len()
            && if ignore_case {
                text[..prefix.len()].eq_ignore_ascii_case(prefix)
            } else {
                text[..prefix.len()] == *prefix
            };
        if !starts_with_prefix {
            return false;
        }
        let rest = &text[prefix.len()..];
        if self.segments.is_empty() {
            rest.is_empty()
        } else {
            matches_segments(&self.segments, Some(rest), ignore_case)
        }
    }
}

/// Parse the segments of a glob, none if it can't match anything, because
/// it has a bracket expression without `]` or with an unknown character
/// class, or it ends with a backslash
fn parse_segments(glob: &[u8]) -> Option<Vec<Segment>> {
    let mut segments = Vec::new();
    let mut tokens = Vec::new();
    let mut stars = 0;
    let mut i = 0;
    loop {
        // a slash ends the segment, also escaped
        let separator = match glob.get(i) {
            None => Some(false),
            Some(b'/') => Some(false),
            Some(b'\\') if glob.get(i + 1) == Some(&b'/') => Some(true),
            _ => None,
        };
        if let Some(escaped) = separator {
            // a segment of only two or more `*` matches any number of
            // directories, other `**` are like `*`
            let segment = if stars >= 2 && matches!(tokens[..], [Token::AnyBytes]) {
                Segment::AnyDirectories {
                    at_least_one: escaped,
                }
            } else {
                Segment::Glob(core::mem::take(&mut tokens))
            };
            segments.push(segment);
            tokens.clear();
            stars = 0;
            if i >= glob.len() {
                return Some(segments);
            }
            i += if escaped { 2 } else { 1 };
            continue;
        }

        match glob[i] {
            b'\\' => {
                tokens.push(Token::Byte(*glob.get(i + 1)?));
                i += 2;
            }
            b'?' => {
                tokens.push(Token::AnyByte);
                i += 1;
            }
            b'*' => {
                stars += 1;
                // consecutive `*` match the same as one
                if !matches!(tokens.last(), Some(Token::AnyBytes)) {
                    tokens.push(Token::AnyBytes);
                }
                i += 1;
            }
            b'[' => {
                let (set, end) = parse_set(glob, i)?;
                tokens.push(set);
                i = end;
            }
            byte => {
                tokens.push(Token::Byte(byte));
                i += 1;
            }
        }
    }
}

/// Parse the bracket expression that starts at `glob[start]`, returning it
/// and the index after its closing `]`, none if it can't match anything
///
/// Like in fnmatch(3), a `]` just after the opening `[`, or after `!` or `^`
/// to negate it, is a member of the set, and so is a `-` that can't make a
/// range. A backslash escapes the next character.
fn parse_set(glob: &[u8], start: usize) -> Option<(Token, usize)> {
    let mut i = start + 1;
    let negated = matches!(glob.get(i), Some(b'!' | b'^'));
    if negated {
        i += 1;
    }
    let mut items = Vec::new();
    // the last single byte, which can start a range
    let mut range_start = None;
    let mut first = true;
    loop {
        let byte = *glob.get(i)?;
        if byte == b']' && !first {
            return Some((Token::Set { negated, items }, i + 1));
        }
        first = false;
        match byte {
            b'\\' => {
                let escaped = *glob.get(i + 1)?;
                items.push(SetItem::Byte(escaped));
                range_start = Some(escaped);
                i += 2;
            }
            b'-' if range_start.is_some() && !matches!(glob.get(i + 1), None | Some(b']')) => {
                let (end, next) = match glob[i + 1] {
                    b'\\' => (*glob.get(i + 2)?, i + 3),
                    end => (end, i + 2),
                };
                if let Some(range_start) = range_start.take() {
                    items.push(SetItem::Range(range_start, end));
                }
                i = next;
            }
            b'[' if glob.get(i + 1) == Some(&b':') => {
                let name_start = i + 2;
                let close = name_start + memchr::memchr(b']', &glob[name_start..])?;
                if close > name_start && glob[close - 1] == b':' {
                    items.push(SetItem::Class(CharacterClass::from_name(
                        &glob[name_start..close - 1],
                    )?));
                    range_start = None;
                    i = close + 1;
                } else {
                    // not a class, so the `[` is a member of the set
                    items.push(SetItem::Byte(b'['));
                    range_start = Some(b'[');
                    i += 1;
                }
            }
            byte => {
                items.push(SetItem::Byte(byte));
                range_start = Some(byte);
                i += 1;
            }
        }
    }
}

/// If the segments of a pattern match the components of a path, separated
/// by slashes, none when there are no more components
fn matches_segments(segments: &[Segment], path: Option<&[u8]>, ignore_case: bool) -> bool {
    match segments.split_first() {
        None => path.is_none(),
        Some((Segment::AnyDirectories { at_least_one }, rest)) => {
            if rest.is_empty() {
                // at the end, everything inside
                return path.is_some();
            }
            let mut path = path;
            let mut skipped = 0;
            loop {
                if skipped >= usize::from(*at_least_one)
                    && matches_segments(rest, path, ignore_case)
                {
                    return true;
                }
                match path {
                    Some(components) => path = next_components(components).1,
                    None => return false,
                }
                skipped += 1;
            }
        }
        Some((Segment::Glob(tokens), rest)) => match path {
            Some(components) => {
                let (component, next) = next_components(components);
                matches_glob(tokens, component, ignore_case)
                    && matches_segments(rest, next, ignore_case)
            }
            None => false,
        },
    }
}

/// First component of a path and the rest of its components, if any
fn next_components(path: &[u8]) -> (&[u8], Option<&[u8]>) {
    match memchr::memchr(b'/', path) {
        Some(slash) => (&path[..slash], Some(&path[slash + 1..])),
        None => (path, None),
    }
}

/// If the tokens of a glob match a name, going back to the last `*` to make
/// it match one more byte when the rest doesn't match
fn matches_glob(tokens: &[Token], name: &[u8], ignore_case: bool) -> bool {
    let mut t = 0;
    let mut n = 0;
    // position after the last `*` and position of the name it matches until
    let mut backtrack = None;
    while n < name.len() {
        match tokens.get(t) {
            Some(Token::AnyBytes) => {
                t += 1;
                backtrack = Some((t, n));
                continue;
            }
            Some(token) if token_matches(token, name[n], ignore_case) => {
                t += 1;
                n += 1;
                continue;
            }
            _ => {}
        }
        match backtrack {
            Some((after_star, star_end)) => {
                t = after_star;
                n = star_end + 1;
                backtrack = Some((after_star, n));
            }
            None => return false,
        }
    }
    tokens[t..]
        .iter()
        .all(|token| matches!(token, Token::AnyBytes))
}

/// If a token other than `*` matches a byte
///
/// Ignoring case, like git, the byte is compared in lower case, the bytes of
/// a bracket expression are compared as they are, so the upper case ones
/// never match, and ranges match the byte in lower and upper case.
fn token_matches(token: &Token, byte: u8, ignore_case: bool) -> bool {
    let byte = if ignore_case {
        byte.to_ascii_lowercase()
    } else {
        byte
    };
    match token {
        Token::Byte(expected) if ignore_case => expected.to_ascii_lowercase() == byte,
        Token::Byte(expected) => *expected == byte,
        Token::AnyByte => true,
        Token::AnyBytes => false,
        Token::Set { negated, items } => {
            items.iter().any(|item| match item {
                SetItem::Byte(expected) => *expected == byte,
                SetItem::Range(start, end) => {
                    (*start..=*end).contains(&byte)
                        || (ignore_case && (*start..=*end).contains(&byte.to_ascii_uppercase()))
                }
                SetItem::Class(class) => class.contains(byte, ignore_case),
            }) != *negated
        }
    }
}

/// Read the patterns of a `.gitignore` or `info/exclude` file, if it exists
fn read_patterns(path: &Path) -> Vec<Pattern> {
    std::fs::read(path)
        .map(|content| parse_patterns(&content))
        .unwrap_or_default()
}

/// Parse the patterns of the content of a `.gitignore` file, skipping its
/// UTF-8 BOM, empty lines, comments and patterns that can't match anything,
/// and removing the carriage returns before newlines and the spaces at the
/// end of the lines
fn parse_patterns(content: &[u8]) -> Vec<Pattern> {
    let content = content.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(content);
    content
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty() && line[0] != b'#')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .map(trim_trailing_spaces)
        .filter(|line| !line.is_empty())
        .filter_map(Pattern::parse)
        .collect()
}

/// Remove the spaces at the end of a line, except the ones escaped with a
/// backslash
fn trim_trailing_spaces(line: &[u8]) -> &[u8] {
    let mut end = line.len();
    while end > 0 && line[end - 1] == b' ' {
        // a space is escaped if an odd number of backslashes precede it
        let backslashes = line[..end - 1]
            .iter()
            .rev()
            .take_while(|&&byte| byte == b'\\')
            .count();
        if backslashes % 2 == 1 {
            break;
        }
        end -= 1;
    }
    &line[..end]
}

/// Last pattern of a list that matches an entry, ignoring case or not
fn last_matching_pattern<'p>(
    patterns: &'p [Pattern],
    entry: &Entry,
    ignore_case: bool,
) -> Option<&'p Pattern> {
    patterns
        .iter()
        .rev()
        .find(|pattern| pattern.matches(entry, ignore_case))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If a `.gitignore` file with a pattern ignores an entry
    fn ignores(pattern: &str, path: &str, is_dir: bool) -> bool {
        ignores_with_case(pattern, path, is_dir, false)
    }

    fn ignores_with_case(pattern: &str, path: &str, is_dir: bool, ignore_case: bool) -> bool {
        let patterns = parse_patterns(pattern.as_bytes());
        let entry = Entry {
            path: path.as_bytes(),
            name: path.rsplit('/').next().unwrap().as_bytes(),
            is_dir,
        };
        last_matching_pattern(&patterns, &entry, ignore_case)
            .is_some_and(|pattern| !pattern.negated)
    }

    /// Patterns, paths, if the paths are directories and if the patterns
    /// ignore them, checked with `git check-ignore`
    #[test]
    fn ignores_like_git() {
        let cases = [
            // names at any level
            ("a.journal", "a.journal", false, true),
            ("a.journal", "x/a.journal", false, true),
            ("a.journal", "a.journal.bak", false, false),
            ("*.journal", "x/y/b.journal", false, true),
            ("*.journal", "b.hledger", false, false),
            ("?.j", "a.j", false, true),
            ("?.j", "ab.j", false, false),
            ("**", "a.journal", false, true),
            ("a**", "abc", false, true),
            ("a**c", "abc", false, true),
            // bracket expressions
            ("[ab].j", "b.j", false, true),
            ("[ab].j", "c.j", false, false),
            ("[!ab].j", "c.j", false, true),
            ("[^ab].j", "a.j", false, false),
            ("[a-c].j", "b.j", false, true),
            ("[a-c].j", "d.j", false, false),
            ("[c-a].j", "c.j", false, true),
            ("[c-a].j", "b.j", false, false),
            ("[a-c-e].j", "-.j", false, true),
            ("[a-c-e].j", "d.j", false, false),
            ("[a-c-e].j", "e.j", false, true),
            ("[a-].j", "-.j", false, true),
            ("[[:digit:]].j", "1.j", false, true),
            ("[[:digit:]].j", "a.j", false, false),
            ("[[:alpha:][:digit:]].j", "1.j", false, true),
            ("[]].j", "].j", false, true),
            ("[!]].j", "a.j", false, true),
            ("[!]].j", "].j", false, false),
            // without `:]` it is not a class, so `[` and `:` are members
            ("[[:a]", "a", false, true),
            ("[[:a]", ":", false, true),
            ("[[:a]", "b", false, false),
            // escaped characters
            ("\\*.j", "*.j", false, true),
            ("\\*.j", "a.j", false, false),
            ("\\#a", "#a", false, true),
            ("\\!a", "!a", false, true),
            ("a\\ ", "a ", false, true),
            // paths relative to the directory of the pattern
            ("/a.journal", "a.journal", false, true),
            ("/a.journal", "x/a.journal", false, false),
            ("x/a.journal", "x/a.journal", false, true),
            ("x/a.journal", "y/x/a.journal", false, false),
            ("x/*.journal", "x/a.journal", false, true),
            ("x/*.journal", "x/y/a.journal", false, false),
            ("x*/a.journal", "xy/a.journal", false, true),
            ("x*/a.journal", "x/y/a.journal", false, false),
            // any number of directories
            ("**/a.journal", "a.journal", false, true),
            ("**/a.journal", "x/y/a.journal", false, true),
            ("x/**", "x/a.journal", false, true),
            ("x/**", "x/y/a.journal", false, true),
            ("x/**", "x", true, false),
            ("x/**/a.journal", "x/a.journal", false, true),
            ("x/**/a.journal", "x/y/z/a.journal", false, true),
            ("x/**/a.journal", "y/a.journal", false, false),
            // after the start without wildcards, `**` is at the start
            ("a**/b.journal", "a/b.journal", false, true),
            ("a**/b.journal", "ax/b.journal", false, true),
            ("a**/b.journal", "ab.journal", false, true),
            // directories only
            ("x/", "x", true, true),
            ("x/", "x", false, false),
            ("x/y/", "x/y", true, true),
            // patterns that can't match anything
            ("[a", "a", false, false),
            ("[[:foo:]]", "a", false, false),
            ("a\\", "a", false, false),
        ];
        for (pattern, path, is_dir, expected) in cases {
            assert_eq!(
                ignores(pattern, path, is_dir),
                expected,
                "pattern {pattern:?}, path {path:?}, directory {is_dir}"
            );
        }
    }

    /// Like `ignores_like_git`, with `core.ignoreCase` enabled
    #[test]
    fn ignores_case_like_git() {
        let cases = [
            ("A.j", "a.j", false, true),
            ("A.j", "A.j", false, true),
            ("*.JOURNAL", "x.journal", false, true),
            ("?.J", "b.j", false, true),
            ("/DIR/x.j", "dir/x.j", false, true),
            ("D*/x.j", "dir/x.j", false, true),
            ("DIR/", "dir", true, true),
            // the upper case bytes of bracket expressions never match
            ("[A].j", "a.j", false, false),
            ("[A].j", "A.j", false, false),
            ("[!A].j", "A.j", false, true),
            ("[a].j", "A.j", false, true),
            // ranges match in lower and upper case
            ("[A-C].j", "b.j", false, true),
            ("[a-c].j", "B.j", false, true),
            // `upper` and `lower` classes have all the letters
            ("[[:upper:]].j", "a.j", false, true),
            ("[[:lower:]].j", "A.j", false, true),
        ];
        for (pattern, path, is_dir, expected) in cases {
            assert_eq!(
                ignores_with_case(pattern, path, is_dir, true),
                expected,
                "pattern {pattern:?}, path {path:?}, directory {is_dir}"
            );
        }
        // case sensitive by default
        assert!(!ignores("A.j", "a.j", false));
    }

    #[test]
    fn read_ignore_case_from_config() {
        let cases = [
            ("[core]\n\tignorecase = true\n", true),
            ("[core]\n\tignoreCase = yes ; comment\n", true),
            ("[CORE]\n\tIGNORECASE\n", true),
            ("[core]\n\tignorecase = \"on\"\n", true),
            ("[core]\n\tignorecase = 1\n", true),
            ("[core]\n\tignorecase = true\n\tignorecase = false\n", false),
            ("[core]\n\tignorecase = 0\n", false),
            ("[user]\n\tignorecase = true\n", false),
            ("[core \"sub\"]\n\tignorecase = true\n", false),
            ("", false),
        ];
        for (config, expected) in cases {
            let file = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(file.path(), config).unwrap();
            assert_eq!(read_ignore_case(file.path()), expected, "{config:?}");
        }
        assert!(!read_ignore_case(Path::new("nonexistent/config")));
    }

    #[test]
    fn negated_patterns_reinclude() {
        assert!(!ignores("*.journal\n!a.journal", "a.journal", false));
        assert!(ignores("*.journal\n!a.journal", "b.journal", false));
        // the last matching pattern decides
        assert!(ignores("!a.journal\n*.journal", "a.journal", false));
    }

    #[test]
    fn parse_lines() {
        let patterns =
            parse_patterns(b"\xEF\xBB\xBF# comment\n\n!/a/b/\r\nc   \nd\\ \n e\n\\#f\n[g\n");
        let summary: Vec<_> = patterns
            .iter()
            .map(|pattern| {
                (
                    String::from_utf8_lossy(&pattern.prefix).into_owned(),
                    pattern.negated,
                    pattern.dir_only,
                    pattern.basename,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("a/b".to_string(), true, true, false),
                ("c".to_string(), false, false, true),
                ("d".to_string(), false, false, true),
                (" e".to_string(), false, false, true),
                ("".to_string(), false, false, true),
            ]
        );
    }

    #[test]
    fn trim_trailing_spaces_unless_escaped() {
        let cases: [(&[u8], &[u8]); 6] = [
            (b"a", b"a"),
            (b"a   ", b"a"),
            (b"a\\ ", b"a\\ "),
            (b"a\\  ", b"a\\ "),
            (b"a\\\\ ", b"a\\\\"),
            (b"a\t ", b"a\t"),
        ];
        for (line, expected) in cases {
            assert_eq!(trim_trailing_spaces(line), expected, "{line:?}");
        }
    }
}
