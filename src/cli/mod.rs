#[doc(hidden)]
pub mod builder;
#[cfg(feature = "gitignore")]
mod gitignore;
mod include;
#[cfg(test)]
mod tests;

use crate::file_path::FilePathOrStdin;
use std::io::Read;

#[inline]
#[doc(hidden)]
/// Run the hledger-fmt CLI and return the exit code.
pub fn run(cmd: clap::Command) -> i32 {
    let args = match cmd.try_get_matches() {
        Ok(args) => args,
        Err(e) => {
            // instead of the code 2 of clap, which means that journals were
            // not formatted
            _ = e.print();
            return if e.exit_code() == 0 {
                0
            } else {
                exit_code::USAGE
            };
        }
    };

    // the environment variables that the options don't replace
    #[cfg(feature = "env")]
    for (name, option) in crate::config::CONFIGURATION_VARIABLES {
        if args.contains_id(option) {
            continue;
        }
        if let Some(message) = std::env::var(name)
            .ok()
            .and_then(|value| crate::config::invalid_configuration(name, &value))
        {
            eprintln!("{message}");
            return exit_code::USAGE;
        }
    }

    // initialize tracing if the feature is enabled and the flag is passed
    #[cfg(feature = "tracing")]
    {
        if let Some(trace_file_path) = args.get_one::<String>("trace-file") {
            let path = std::path::Path::new(trace_file_path);
            crate::tracing::init_file_tracing(path);
        }
    }

    match read_journals(&args) {
        Ok(journals) => format_journals(&journals, &Options::new(&args)),
        Err(exitcode) => exitcode,
    }
}

/// Exit codes. The ones of the issues found formatting the journals are bits,
/// added when there are several, and the ones of the errors that stop before
/// formatting are like the ones of sysexits.
mod exit_code {
    /// Some journals have syntax errors
    pub(super) const SYNTAX_ERRORS: i32 = 1;
    /// Some journals were not formatted
    pub(super) const NOT_FORMATTED: i32 = 2;
    /// Some journals can't be written with `--fix`
    pub(super) const NOT_WRITTEN: i32 = 4;
    /// The arguments or the values of the environment variables are wrong,
    /// like `EX_USAGE`
    pub(super) const USAGE: i32 = 64;
    /// The paths passed can't be read, or no journals are found, like
    /// `EX_NOINPUT`
    pub(super) const NO_INPUT: i32 = 66;
}

/// Journal to format, with its content
type Journal = (FilePathOrStdin, Vec<u8>);

/// What the CLI does with the formatted journals
struct Options {
    output: Output,
    /// Exit with code 0 even if journals are formatted
    exit_zero_on_changes: bool,
    /// Spaces passed with `--entry-spacing`, which take precedence over the
    /// ones of the formatting options
    entry_spacing: Option<usize>,
    /// Line endings passed with `--end-of-line`, which take precedence over
    /// the ones of the formatting options
    end_of_line: Option<crate::EndOfLine>,
}

/// Where the formatted journals go
#[derive(Clone, Copy)]
enum Output {
    /// Written to their files, with `--fix`
    Fix,
    /// Printed to STDOUT, even if they were formatted already, to replace
    /// the content that editors pass to STDIN
    Formatted,
    /// Their diffs printed to STDERR
    #[cfg(feature = "diff")]
    Diff,
}

impl Options {
    fn new(args: &clap::ArgMatches) -> Self {
        #[cfg(feature = "diff")]
        let print = if args.get_flag("no-diff") {
            Output::Formatted
        } else {
            Output::Diff
        };
        #[cfg(not(feature = "diff"))]
        let print = Output::Formatted;

        Self {
            output: if args.get_flag("fix") {
                Output::Fix
            } else {
                print
            },
            exit_zero_on_changes: args.get_flag("exit-zero-on-changes"),
            entry_spacing: args
                .get_one::<u16>("entry-spacing")
                .map(|spaces| usize::from(*spaces)),
            end_of_line: args
                .get_one::<String>("end-of-line")
                .and_then(|end_of_line| end_of_line.parse().ok()),
        }
    }
}

/// Format the journals and return the exit code, with the bits of the issues
/// found
fn format_journals(journals: &[Journal], options: &Options) -> i32 {
    let mut exitcode = 0;
    let mut messages = Messages::default();
    // decimal marks inherited from the journals that include them
    let mut included = include::Journals::read(journals);

    for (journal, content) in journals {
        #[cfg(any(test, feature = "tracing"))]
        let _span =
            tracing::span!(tracing::Level::TRACE, "format_journal", journal = %journal).entered();

        let mut opts =
            crate::formatter::FormatJournalOptions::new().with_estimated_length(content.len());
        if let Some(entry_spacing) = options.entry_spacing {
            opts = opts.with_entry_spacing(entry_spacing);
        }
        if let Some(end_of_line) = options.end_of_line {
            opts = opts.with_end_of_line(end_of_line);
        }
        // the journals that include it and the files that it includes
        // declare decimal marks too
        let inherited = included.inherited(journal);
        let mut includes = include::Includes::new(journal, &mut included);
        let formatted = match crate::formatter::format_bytes_if_changed(
            content,
            &opts,
            Some(&mut includes),
            inherited,
        ) {
            Ok(formatted) => formatted,
            Err(e) => {
                messages.separate();
                eprintln!(
                    "{}",
                    crate::parser::errors::build_error_context(&e, content, journal)
                );
                exitcode |= exit_code::SYNTAX_ERRORS;
                continue;
            }
        };

        if formatted.is_some() && !options.exit_zero_on_changes {
            exitcode |= exit_code::NOT_FORMATTED;
        }

        match (options.output, journal.file(), formatted) {
            (Output::Fix, Some(file), Some(formatted)) => {
                if let Err(e) = std::fs::write(file, formatted) {
                    messages.separate();
                    eprintln!("Error writing file {journal}: {e}");
                    exitcode |= exit_code::NOT_WRITTEN;
                }
            }
            // STDIN has no file to write
            (Output::Formatted, _, formatted) | (Output::Fix, None, formatted) => {
                if journals.len() > 1 {
                    messages.header(journal);
                }
                write_stdout(formatted.as_deref().unwrap_or(content));
            }
            #[cfg(feature = "diff")]
            (Output::Diff, _, Some(formatted)) => {
                messages.separate();
                print_diff(journal, content, &formatted);
            }
            _ => {}
        }
    }

    exitcode
}

/// Prints the messages about the journals to STDERR, separated by blank
/// lines
#[derive(Default)]
struct Messages {
    printed: bool,
}

impl Messages {
    /// Separate the next message from the previous one
    fn separate(&mut self) {
        if self.printed {
            eprintln!();
        }
        self.printed = true;
    }

    /// Print the name of a journal before its formatted content
    fn header(&mut self, journal: &FilePathOrStdin) {
        self.separate();
        let separator = "=".repeat(journal.to_string_lossy().chars().count());
        eprintln!("{separator}\n{journal}\n{separator}");
    }
}

/// Write the formatted content to STDOUT as is, without converting it to
/// a string first
fn write_stdout(content: &[u8]) {
    use std::io::Write;

    let mut stdout = std::io::stdout().lock();
    if let Err(e) = stdout.write_all(content).and_then(|()| stdout.flush()) {
        // same behaviour as `print!`
        panic!("failed printing to stdout: {e}");
    }
}

/// Lines around the changes of diffs
#[cfg(feature = "diff")]
const DIFF_CONTEXT: usize = 3;

/// Print the unified diff between a journal and its formatted content,
/// colored when STDERR supports it
#[cfg(feature = "diff")]
#[cold]
#[inline(never)]
fn print_diff(journal: &FilePathOrStdin, original: &[u8], formatted: &[u8]) {
    use std::io::BufWriter;

    // lock STDERR once and buffer the lines, instead of writing each one
    #[cfg(feature = "color")]
    let result = {
        let stderr = anstream::stderr();
        if stderr.current_choice() == anstream::ColorChoice::Never {
            // write the lines without colors, instead of letting the stream
            // remove them byte by byte, which also removes the control
            // characters of the content
            write_diff(
                journal,
                original,
                formatted,
                BufWriter::new(std::io::stderr().lock()),
            )
        } else {
            write_colored_diff(journal, original, formatted, BufWriter::new(stderr.lock()))
        }
    };
    #[cfg(not(feature = "color"))]
    let result = write_diff(
        journal,
        original,
        formatted,
        BufWriter::new(std::io::stderr().lock()),
    );

    if let Err(e) = result {
        // same behaviour as `anstream::eprint!`
        if e.kind() != std::io::ErrorKind::BrokenPipe {
            panic!("failed printing to stderr: {e}");
        }
    }
}

/// Write the unified diff between a journal and its formatted content
#[cfg(feature = "diff")]
fn write_diff(
    journal: &FilePathOrStdin,
    original: &[u8],
    formatted: &[u8],
    mut out: impl std::io::Write,
) -> std::io::Result<()> {
    let path = diff_path(journal);
    writeln!(out, "--- a/{path}\n+++ b/{path}")?;
    crate::diff::diff_hunks(original, formatted, DIFF_CONTEXT, |hunk| {
        writeln!(out, "{hunk}")?;
        hunk.lines(|change, line| {
            out.write_all(&[change.sign()])?;
            write_diff_line(&mut out, line)
        })
    })?;
    out.flush()
}

/// Write the unified diff between a journal and its formatted content, with
/// its lines colored by their changes
#[cfg(all(feature = "diff", feature = "color"))]
fn write_colored_diff(
    journal: &FilePathOrStdin,
    original: &[u8],
    formatted: &[u8],
    mut out: impl std::io::Write,
) -> std::io::Result<()> {
    use crate::diff::Change;

    let bold = anstyle::Style::new().bold();
    let cyan = anstyle::Style::new().fg_color(Some(anstyle::AnsiColor::Cyan.into()));
    let bright_red = anstyle::Style::new().fg_color(Some(anstyle::AnsiColor::BrightRed.into()));
    let bright_green = anstyle::Style::new().fg_color(Some(anstyle::AnsiColor::BrightGreen.into()));
    let dimmed = anstyle::Style::new().dimmed();

    let path = diff_path(journal);
    writeln!(
        out,
        "{bold}--- a/{path}{bold:#}\n{bold}+++ b/{path}{bold:#}"
    )?;
    crate::diff::diff_hunks(original, formatted, DIFF_CONTEXT, |hunk| {
        writeln!(out, "{cyan}{hunk}{cyan:#}")?;
        hunk.lines(|change, line| {
            let style = match change {
                Change::Delete => bright_red,
                Change::Insert => bright_green,
                Change::Equal => dimmed,
            };
            write!(out, "{style}")?;
            out.write_all(&[change.sign()])?;
            write_diff_line(&mut out, line)?;
            write!(out, "{style:#}")
        })
    })?;
    out.flush()
}

/// Path of a journal in the headers of its diff, after the prefixes `a/`
/// and `b/`, like git writes it: without the current directory at the start,
/// which `git apply` rejects, and followed by a tab if it has spaces, as GNU
/// patch reads it until a tab
#[cfg(feature = "diff")]
fn diff_path(journal: &FilePathOrStdin) -> String {
    let mut path = match journal {
        FilePathOrStdin::FilePath(path) | FilePathOrStdin::Stdin(Some(path)) => {
            relative_to_current_dir(path).to_string_lossy().into_owned()
        }
        FilePathOrStdin::Stdin(None) => journal.to_string(),
    };
    #[cfg(windows)]
    {
        path = path.replace('\\', "/");
    }
    if path.contains(' ') {
        path.push('\t');
    }
    path
}

/// Path relative to the current directory, if it is inside it, like git
/// writes the paths relative to the root of the repository
#[cfg(feature = "diff")]
fn relative_to_current_dir(path: &std::path::Path) -> std::borrow::Cow<'_, std::path::Path> {
    use std::borrow::Cow;

    if !path.is_absolute() {
        return Cow::Borrowed(path.strip_prefix(".").unwrap_or(path));
    }
    let Ok(current_dir) = std::env::current_dir() else {
        return Cow::Borrowed(path);
    };
    if let Ok(relative) = path.strip_prefix(&current_dir) {
        return Cow::Borrowed(relative);
    }
    // with their symbolic links resolved, like `/var` in macOS, and their
    // short names expanded, like in Windows
    let (Ok(canonical), Ok(current_dir)) = (path.canonicalize(), current_dir.canonicalize()) else {
        return Cow::Borrowed(path);
    };
    match canonical.strip_prefix(current_dir) {
        Ok(relative) => Cow::Owned(relative.to_path_buf()),
        Err(_) => Cow::Borrowed(path),
    }
}

/// Write a line of a diff and, if it doesn't end with a newline, like the
/// last line of a file can, a newline and the mark of unified diffs for it
#[cfg(feature = "diff")]
fn write_diff_line(out: &mut impl std::io::Write, line: &[u8]) -> std::io::Result<()> {
    out.write_all(line)?;
    if line.last() == Some(&b'\n') {
        Ok(())
    } else {
        out.write_all(b"\n\\ No newline at end of file\n")
    }
}

/// Read the journals to format: STDIN, if `-` or `--stdin-filename` is
/// passed, or the hledger files passed and the ones in the directories
/// passed, or in the current directory if no files are passed. Prints the
/// errors found, and returns their exit code.
fn read_journals(args: &clap::ArgMatches) -> Result<Vec<Journal>, i32> {
    let stdin_filename = args.get_one::<String>("stdin-filename");
    let mut paths = Vec::new();
    let mut stdin = stdin_filename.is_some();
    for path in args.get_many::<String>("files").into_iter().flatten() {
        if path == "-" {
            stdin = true;
        } else {
            paths.push(std::path::PathBuf::from(path));
        }
    }

    if stdin {
        if !paths.is_empty() {
            eprintln!("Cannot read from STDIN and pass files at the same time.");
            return Err(exit_code::USAGE);
        }
        // editors can pass an empty path for new files
        let path = stdin_filename
            .filter(|path| !path.is_empty())
            .map(std::path::PathBuf::from);
        return read_stdin()
            .map(|content| vec![(FilePathOrStdin::Stdin(path), content)])
            .map_err(|()| exit_code::NO_INPUT);
    }

    let search_options = SearchOptions {
        #[cfg(feature = "gitignore")]
        gitignore: !args.get_flag("no-gitignore"),
    };
    let mut journals = Vec::new();
    let mut error = false;
    if paths.is_empty() {
        error = gather_files_from_directory_and_subdirectories(
            std::path::Path::new("."),
            &mut journals,
            search_options,
        )
        .is_err();
    }
    for path in &paths {
        error |= read_path(path, &mut journals, search_options).is_err();
    }
    if error {
        return Err(exit_code::NO_INPUT);
    }

    if journals.is_empty() {
        if paths.is_empty() {
            eprintln!(
                "No hledger journal files found in the current directory nor its subdirectories.\n\
                 Ensure that they have extensions '.hledger', '.journal' or '.j'."
            );
        } else {
            let paths: Vec<std::borrow::Cow<'_, str>> =
                paths.iter().map(|path| path.to_string_lossy()).collect();
            eprintln!(
                "No hledger journal files found looking for next files and/or directories: {paths:#?}.\n\
                 Ensure that they have extensions '.hledger', '.journal' or '.j'.",
            );
        }
        return Err(exit_code::NO_INPUT);
    }
    Ok(journals)
}

/// Read a file passed, or the hledger files of a directory passed and its
/// subdirectories
fn read_path(
    path: &std::path::Path,
    journals: &mut Vec<Journal>,
    search_options: SearchOptions,
) -> Result<(), ()> {
    if path.is_dir() {
        gather_files_from_directory_and_subdirectories(path, journals, search_options)
    } else if path.is_file() {
        let content = read_file(path)?;
        journals.push((FilePathOrStdin::from(path.to_path_buf()), content));
        Ok(())
    } else if !path.exists() {
        eprintln!("Path {:?} does not exist.", path.display());
        Err(())
    } else if path.is_symlink() {
        eprintln!(
            "Path {:?} is a symlink. Symbolic links are not supported.",
            path.display()
        );
        Err(())
    } else {
        Ok(())
    }
}

/// Options to search for hledger files in directories
#[derive(Clone, Copy)]
struct SearchOptions {
    /// If the files and directories ignored by `.gitignore` files are skipped
    #[cfg(feature = "gitignore")]
    gitignore: bool,
}

/// Search for hledger files in the passed directory and its subdirectories
#[cold]
fn gather_files_from_directory_and_subdirectories(
    root: &std::path::Path,
    files: &mut Vec<Journal>,
    #[cfg_attr(not(feature = "gitignore"), allow(unused_variables))] options: SearchOptions,
) -> Result<(), ()> {
    let mut walker = DirectoryWalker {
        files,
        error: false,
        #[cfg(feature = "gitignore")]
        gitignore: options
            .gitignore
            .then(|| gitignore::GitIgnore::for_root(root)),
    };
    walker.walk(root);

    if walker.error {
        Err(())
    } else {
        Ok(())
    }
}

/// Reads the hledger files of a directory and its subdirectories
struct DirectoryWalker<'f> {
    files: &'f mut Vec<Journal>,
    /// If a directory or a file could not be read
    error: bool,
    /// Rules of the `.gitignore` files of the directories walked, if they
    /// are followed
    #[cfg(feature = "gitignore")]
    gitignore: Option<gitignore::GitIgnore>,
}

impl DirectoryWalker<'_> {
    /// Walk a directory
    fn walk(&mut self, dir: &std::path::Path) {
        let read_dir = match std::fs::read_dir(dir) {
            Ok(read_dir) => read_dir,
            Err(e) => {
                eprintln!("Error reading directory {}: {e}", dir.display());
                self.error = true;
                return;
            }
        };

        #[cfg(feature = "gitignore")]
        if self.gitignore.is_some() {
            self.walk_following_gitignore(dir, read_dir);
            return;
        }

        for maybe_entry in read_dir {
            match maybe_entry {
                Ok(entry) => self.visit(entry.path(), entry.file_type()),
                Err(e) => {
                    eprintln!("Error reading directory {}: {e}", dir.display());
                    self.error = true;
                }
            }
        }
    }

    /// Walk a directory, skipping the entries that `.gitignore` files ignore
    #[cfg(feature = "gitignore")]
    fn walk_following_gitignore(&mut self, dir: &std::path::Path, read_dir: std::fs::ReadDir) {
        // the entries are read first to know if the directory is the root of
        // a repository or has a `.gitignore` file
        let mut entries = Vec::new();
        for maybe_entry in read_dir {
            match maybe_entry {
                Ok(entry) => entries.push((entry.path(), entry.file_type())),
                Err(e) => {
                    eprintln!("Error reading directory {}: {e}", dir.display());
                    self.error = true;
                }
            }
        }
        let has_entry = |name: &str| {
            entries
                .iter()
                .any(|(path, _)| path.file_name() == Some(name.as_ref()))
        };
        let (git, gitignore_file) = (has_entry(".git"), has_entry(".gitignore"));
        if let Some(gitignore) = &mut self.gitignore {
            gitignore.enter(dir, git, gitignore_file);
        }

        for (path, file_type) in entries {
            // like for git, symbolic links to directories are not directories
            let is_dir = matches!(&file_type, Ok(file_type) if file_type.is_dir());
            let name = path.file_name().unwrap_or_default();
            if let Some(gitignore) = &mut self.gitignore {
                if gitignore.is_ignored(name, is_dir) {
                    continue;
                }
            }
            self.visit(path, file_type);
        }

        if let Some(gitignore) = &mut self.gitignore {
            gitignore.leave();
        }
    }

    /// Walk a directory or read a hledger file
    fn visit(&mut self, path: std::path::PathBuf, file_type: std::io::Result<std::fs::FileType>) {
        let (is_dir, is_file, is_symlink) = match file_type {
            Ok(file_type) if !file_type.is_symlink() => {
                (file_type.is_dir(), file_type.is_file(), false)
            }
            _ => (path.is_dir(), path.is_file(), path.is_symlink()),
        };
        if is_dir {
            self.walk(&path);
        } else if is_file {
            let journal = std::ffi::OsStr::new("journal");
            let hledger = std::ffi::OsStr::new("hledger");
            let j = std::ffi::OsStr::new("j");
            if let Some(ext) = path.extension() {
                if [journal, hledger, j].contains(&ext) {
                    if let Ok(content) = read_file(&path) {
                        self.files.push((FilePathOrStdin::from(path), content));
                    } else {
                        self.error = true;
                    }
                }
            }
        } else if is_symlink {
            eprintln!("Path {path:?} is a symlink. Symbolic links are not supported.");
            self.error = true;
        }
    }
}

#[cfg_attr(feature = "tracing", tracing::instrument(level = "trace"))]
#[cold]
fn read_file(path: &std::path::Path) -> Result<Vec<u8>, ()> {
    std::fs::read(path).map_err(|e| {
        eprintln!("Error reading file {}: {e}", path.display());
    })
}

#[cfg_attr(feature = "tracing", tracing::instrument(level = "trace"))]
#[cold]
fn read_stdin() -> Result<Vec<u8>, ()> {
    let mut buffer = Vec::new();
    std::io::stdin()
        .read_to_end(&mut buffer)
        .map_err(|e| eprintln!("Error reading from STDIN: {e}"))?;
    Ok(buffer)
}
