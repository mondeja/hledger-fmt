#[doc(hidden)]
pub mod builder;
#[cfg(test)]
mod tests;

use crate::file_path::FilePathOrStdin;
use std::io::Read;

#[inline]
#[doc(hidden)]
/// Run the hledger-fmt CLI and return the exit code.
pub fn run(cmd: clap::Command) -> i32 {
    let args = cmd.get_matches();

    // initialize tracing if the feature is enabled and the flag is passed
    #[cfg(feature = "tracing")]
    {
        if let Some(trace_file_path) = args.get_one::<String>("trace-file") {
            let path = std::path::Path::new(trace_file_path);
            crate::tracing::init_file_tracing(path);
        }
    }

    let files_arg: Vec<String> = if let Some(files) = args.get_many("files") {
        files.cloned().collect()
    } else {
        Vec::new()
    };
    let files_arg: Vec<FilePathOrStdin> = files_arg
        .iter()
        .map(|s| FilePathOrStdin::FilePath(std::path::PathBuf::from(s.as_str())))
        .collect();
    let fix = args.get_flag("fix");
    let exit_zero_on_changes = args.get_flag("exit-zero-on-changes");

    #[cfg(feature = "diff")]
    let no_diff = args.get_flag("no-diff");

    // if no files, search in current directory and its subdirectories
    let mut files: Vec<(FilePathOrStdin, Vec<u8>)> = Vec::new();
    let stdin = if std::env::args().any(|arg| arg == "-") {
        read_stdin()
    } else {
        Vec::with_capacity(0)
    };

    let mut exitcode = gather_input_files(&files_arg, stdin, &mut files);
    if exitcode != 0 {
        return exitcode;
    }

    let mut something_printed = false;
    let n_files = files.len();

    for (file, content) in files {
        // 1. Parse content
        // 2. Format content
        // 3  Contents are the same?
        // 3.1 YES
        // 3.2 NO
        // 3.2.1 `--fix` passed?
        // 3.2.1.1 YES -> Write new
        // 3.2.1.2 NO  ->  Print diff

        #[cfg(any(test, feature = "tracing"))]
        {
            if !matches!(file, FilePathOrStdin::Stdin) {
                let _span = tracing::span!(
                    tracing::Level::TRACE,
                    "process_file",
                    file = format!("{:?}", file.to_string_lossy())
                )
                .entered();
            }
        }

        let opts =
            crate::formatter::FormatJournalOptions::new().with_estimated_length(content.len());
        let formatted = match crate::formatter::format_bytes_if_changed(&content, &opts) {
            Ok(formatted) => formatted,
            Err(e) => {
                if !something_printed {
                    something_printed = true;
                } else {
                    eprintln!();
                }
                eprintln!(
                    "{}",
                    crate::parser::errors::build_error_context(&e, &content, &file)
                );
                exitcode = 1;
                continue;
            }
        };
        let buffer = match formatted {
            Some(buffer) => std::borrow::Cow::Owned(buffer),
            None => {
                // without diff, the unchanged content is printed
                #[cfg(feature = "diff")]
                let print_unchanged = no_diff;
                #[cfg(not(feature = "diff"))]
                let print_unchanged = false;
                if !print_unchanged {
                    continue;
                }
                std::borrow::Cow::Borrowed(&content[..])
            }
        };

        if exitcode == 0 && !exit_zero_on_changes {
            exitcode = 2;
        }

        if fix {
            match std::fs::write(&file, &buffer) {
                Ok(_) => {}
                Err(e) => {
                    if !something_printed {
                        something_printed = true;
                    } else {
                        eprintln!();
                    }
                    eprintln!("Error writing file {file}: {e}");
                }
            }
        } else {
            if n_files > 1 {
                if something_printed {
                    eprintln!();
                } else {
                    something_printed = true;
                }
                // only print the file name if there are more than one file
                let file_name = file.to_string_lossy();
                let separator = "=".repeat(file_name.chars().count());
                eprintln!("{separator}\n{file}\n{separator}");
            }

            #[cfg(not(feature = "diff"))]
            write_stdout(&buffer);

            #[cfg(feature = "diff")]
            {
                if no_diff {
                    write_stdout(&buffer);
                    continue;
                }

                print_diff(&content, &String::from_utf8_lossy(&buffer));
            }
        }
    }

    exitcode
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

/// Print a diff between original and formatted content, colored when
/// STDERR supports it
#[cfg(feature = "diff")]
#[cold]
#[inline(never)]
fn print_diff(original: &[u8], formatted: &str) {
    use std::io::BufWriter;

    let content_as_str = String::from_utf8_lossy(original);
    let diff = similar::TextDiff::from_lines(content_as_str.as_ref(), formatted);

    // lock STDERR once and buffer the lines, instead of writing each one
    #[cfg(feature = "color")]
    let result = {
        let stderr = anstream::stderr();
        if stderr.current_choice() == anstream::ColorChoice::Never {
            // write the lines without colors, instead of letting the stream
            // remove them byte by byte, which also removes the control
            // characters of the content
            write_diff(&diff, BufWriter::new(std::io::stderr().lock()))
        } else {
            write_colored_diff(&diff, BufWriter::new(stderr.lock()))
        }
    };
    #[cfg(not(feature = "color"))]
    let result = write_diff(&diff, BufWriter::new(std::io::stderr().lock()));

    if let Err(e) = result {
        // same behaviour as `anstream::eprint!`
        if e.kind() != std::io::ErrorKind::BrokenPipe {
            panic!("failed printing to stderr: {e}");
        }
    }
}

/// Write the lines of a diff, each one after the sign of its change
#[cfg(feature = "diff")]
fn write_diff(
    diff: &similar::TextDiff<'_, '_, str>,
    mut out: impl std::io::Write,
) -> std::io::Result<()> {
    for change in diff.iter_all_changes() {
        let sign = match change.tag() {
            similar::ChangeTag::Delete => '-',
            similar::ChangeTag::Insert => '+',
            similar::ChangeTag::Equal => ' ',
        };
        write!(out, "{sign} {change}")?;
    }
    out.flush()
}

/// Write the lines of a diff, each one after the sign of its change and
/// colored by it
#[cfg(all(feature = "diff", feature = "color"))]
fn write_colored_diff(
    diff: &similar::TextDiff<'_, '_, str>,
    mut out: impl std::io::Write,
) -> std::io::Result<()> {
    let bright_red = anstyle::Style::new().fg_color(Some(anstyle::AnsiColor::BrightRed.into()));
    let bright_green = anstyle::Style::new().fg_color(Some(anstyle::AnsiColor::BrightGreen.into()));
    let dimmed = anstyle::Style::new().dimmed();

    for change in diff.iter_all_changes() {
        let (sign, style) = match change.tag() {
            similar::ChangeTag::Delete => ('-', bright_red),
            similar::ChangeTag::Insert => ('+', bright_green),
            similar::ChangeTag::Equal => (' ', dimmed),
        };
        write!(out, "{style}{sign} {change}{style:#}")?;
    }
    out.flush()
}

/// Gather input files from arguments or stdin
/// Returns 0 on success, non-zero exit code on error
#[cold]
#[inline(never)]
fn gather_input_files(
    files_arg: &[FilePathOrStdin],
    stdin: Vec<u8>,
    files: &mut Vec<(FilePathOrStdin, Vec<u8>)>,
) -> i32 {
    let mut exitcode = 0;

    if stdin.is_empty() {
        if files_arg.is_empty() {
            if gather_files_from_directory_and_subdirectories(
                &FilePathOrStdin::FilePath(std::path::PathBuf::from(".")),
                files,
            )
            .is_err()
            {
                exitcode = 1;
            }

            if files.is_empty() {
                eprintln!(
                    "No hledger journal files found in the current directory nor its subdirectories.\n\
                     Ensure that they have extensions '.hledger', '.journal' or '.j'."
                );
                return 1;
            }
        } else {
            for file_path in files_arg {
                let path = file_path.as_ref();
                if path.is_dir() {
                    if gather_files_from_directory_and_subdirectories(file_path, files).is_err() {
                        exitcode = 1;
                    }
                    break;
                } else if path.is_file() {
                    if let Ok(content) = read_file(file_path) {
                        files.push((file_path.clone(), content));
                    } else {
                        exitcode = 1;
                    }
                } else if !path.exists() {
                    eprintln!("Path {:?} does not exist.", path.display());
                    exitcode = 1;
                } else if path.is_symlink() {
                    eprintln!(
                        "Path {:?} is a symlink. Symbolic links are not supported.",
                        path.display()
                    );
                    exitcode = 1;
                }
            }

            if exitcode != 0 {
                return exitcode;
            }

            if files.is_empty() {
                let files_arg_as_strings: Vec<std::borrow::Cow<'_, str>> =
                    files_arg.iter().map(|f| f.to_string_lossy()).collect();

                eprintln!(
                    "No hledger journal files found looking for next files and/or directories: {files_arg_as_strings:#?}.\n\
                     Ensure that they have extensions '.hledger', '.journal' or '.j'.",
                );
                return 1;
            }
        }
    } else if files.is_empty() {
        files.push((FilePathOrStdin::Stdin, stdin));
    } else {
        eprintln!("Cannot read from STDIN and pass files at the same time.");
        return 1;
    }

    exitcode
}

/// Search for hledger files in the passed directory and its subdirectories
#[cold]
fn gather_files_from_directory_and_subdirectories<'a>(
    root: &'a FilePathOrStdin,
    files: &'a mut Vec<(FilePathOrStdin, Vec<u8>)>,
) -> Result<(), ()> {
    let mut error = false;

    let journal = std::ffi::OsStr::new("journal");
    let hledger = std::ffi::OsStr::new("hledger");
    let j = std::ffi::OsStr::new("j");

    match std::fs::read_dir(root) {
        Ok(read_dir_result) => {
            for maybe_entry in read_dir_result {
                match maybe_entry {
                    Ok(entry) => {
                        let path = entry.path();
                        let (is_dir, is_file, is_symlink) = match entry.file_type() {
                            Ok(file_type) if !file_type.is_symlink() => {
                                (file_type.is_dir(), file_type.is_file(), false)
                            }
                            _ => (path.is_dir(), path.is_file(), path.is_symlink()),
                        };
                        if is_dir {
                            if gather_files_from_directory_and_subdirectories(
                                &FilePathOrStdin::from(path),
                                files,
                            )
                            .is_err()
                            {
                                error = true;
                            }
                        } else if is_file {
                            let ext = path.extension();
                            if let Some(ext) = ext {
                                if [journal, hledger, j].contains(&ext) {
                                    let file_path = FilePathOrStdin::from(path);
                                    let maybe_file_content = read_file(&file_path);
                                    if let Ok(content) = maybe_file_content {
                                        files.push((file_path, content));
                                    } else {
                                        error = true;
                                    }
                                }
                            }
                        } else if is_symlink {
                            eprintln!(
                                "Path {path:?} is a symlink. Symbolic links are not supported."
                            );
                            error = true;
                        }
                    }
                    Err(e) => {
                        eprintln!("Error reading directory {root}: {e}");
                        error = true;
                    }
                }
            }
        }
        Err(e) => {
            eprintln!("Error reading directory {root}: {e}");
            error = true;
        }
    }

    if error {
        Err(())
    } else {
        Ok(())
    }
}

#[cfg_attr(feature = "tracing", tracing::instrument(level = "trace"))]
#[cold]
fn read_file(file_path: &FilePathOrStdin) -> Result<Vec<u8>, ()> {
    std::fs::read(file_path).map_err(|e| {
        eprintln!("Error reading file {file_path}: {e}");
    })
}

#[cfg_attr(feature = "tracing", tracing::instrument(level = "trace"))]
#[cold]
fn read_stdin() -> Vec<u8> {
    let mut buffer = Vec::new();
    _ = std::io::stdin().read_to_end(&mut buffer).map_err(|e| {
        eprintln!("Error reading from STDIN: {e}");
    });
    buffer
}
