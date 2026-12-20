use clap::{builder::PossibleValuesParser, value_parser, Arg, ArgAction, Command};

#[doc(hidden)]
/// Build the hledger-fmt CLI with clap.
#[cold]
#[allow(clippy::missing_inline_in_public_items)]
pub fn build() -> Command {
    #[cfg(feature = "gitignore")]
    let gitignore_help = " Inside git repositories, the files and directories that their \
        '.gitignore' files ignore are skipped, unless '--no-gitignore' is passed.";
    #[cfg(not(feature = "gitignore"))]
    let gitignore_help = "";

    #[cfg(feature = "diff")]
    let fix_help = "Fix the files in place. WARNING: this is a potentially destructive \
        operation, make sure to make a backup of your files or print the diff first. \
        If not passed, hledger-fmt will print the diff between the original and the \
        formatted file.";
    #[cfg(not(feature = "diff"))]
    let fix_help = "Fix the files in place. WARNING: this is a potentially destructive \
        operation, make sure to make a backup of your files first. If not passed, \
        hledger-fmt will print the formatted files.";

    let cmd = Command::new("hledger-fmt")
        .long_about("An opinionated hledger's journal files formatter.")
        .override_usage("hledger-fmt [OPTIONS] [FILES]...\n")
        .arg(
            Arg::new("files")
                .help(format!(
                    "Paths of files to format. To read from STDIN pass '-'.\n\
            \n\
            If not defined, hledger-fmt will search for hledger files in the \
            current directory and its subdirectories (those that have the \
            extensions '.journal', '.hledger' or '.j'). \
            If the paths passed are directories, hledger-fmt will search for \
            hledger files in those directories and their subdirectories.\
            {gitignore_help}",
                ))
                .action(ArgAction::Append)
                .value_parser(value_parser!(String))
                .value_name("FILES")
                .num_args(1..),
        )
        .arg(
            Arg::new("fix")
                .long("fix")
                .help(fix_help)
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("stdin-filename")
                .long("stdin-filename")
                .help(
                    "Path of the journal read from STDIN, which is read without passing \
                     '-'. The paths of its 'include' directives are relative to its \
                     directory, instead of to the current directory, and errors and diffs \
                     show it.",
                )
                .action(ArgAction::Set)
                .value_parser(value_parser!(String))
                .value_name("PATH"),
        )
        .arg(
            Arg::new("entry-spacing")
                .long("entry-spacing")
                .help(
                    "Minimum number of spaces between entry columns, 2 at least, as \
                     hledger needs 2 between account names and amounts. Takes precedence \
                     over the environment variable HLEDGER_FMT_ENTRY_SPACING.",
                )
                .action(ArgAction::Set)
                .value_parser(value_parser!(u16).range(2..))
                .value_name("SPACES"),
        )
        .arg(
            Arg::new("end-of-line")
                .long("end-of-line")
                .visible_alias("eol")
                .help(
                    "Line endings of the formatted journals: like their first line \
                     ('auto'), 'lf' or 'crlf'. Takes precedence over the environment \
                     variable HLEDGER_FMT_END_OF_LINE.",
                )
                .action(ArgAction::Set)
                .value_parser(PossibleValuesParser::new(["auto", "lf", "crlf"]))
                .ignore_case(true)
                .value_name("EOL"),
        );

    #[cfg(feature = "diff")]
    let cmd = cmd.arg(
        Arg::new("no-diff")
            .long("no-diff")
            .help(
                "Don't print diff between original and formatted files, \
                 but formatted content instead.",
            )
            .action(ArgAction::SetTrue),
    );

    #[cfg(feature = "gitignore")]
    let cmd = cmd.arg(
        Arg::new("no-gitignore")
            .long("no-gitignore")
            .help(
                "Don't skip the files and directories ignored by the '.gitignore' \
                 files of git repositories when searching for hledger files in \
                 directories.",
            )
            .action(ArgAction::SetTrue),
    );

    let cmd = cmd.arg(
        Arg::new("exit-zero-on-changes")
            .long("exit-zero-on-changes")
            .help("Don't add the code 2 to the exit code when formatting changes some journals.")
            .action(ArgAction::SetTrue),
    );

    #[cfg(feature = "tracing")]
    let cmd = cmd.arg(
        Arg::new("trace-file")
            .long("trace-file")
            .help("Path to a file where tracing logs will be written.")
            .action(ArgAction::Set)
            .value_parser(value_parser!(String))
            .value_name("TRACE_FILE"),
    );

    cmd.disable_help_flag(true)
        .arg(
            Arg::new("help")
                .short('h')
                .long("help")
                .help("Print help.")
                .action(ArgAction::Help),
        )
        .disable_version_flag(true)
        .version(env!("CARGO_PKG_VERSION"))
        .arg(
            Arg::new("version")
                .short('V')
                .long("version")
                .help("Print version.")
                .action(ArgAction::Version),
        )
        .after_help(
            "Exit codes:\n  \
             0   The journals are formatted already, or formatting changes them and\n      \
                 '--exit-zero-on-changes' is passed.\n  \
             1   Some journals have syntax errors, so they can't be formatted.\n  \
             2   Formatting changes some journals. With '--fix', they are written\n      \
                 formatted, but the code is still 2, unless '--exit-zero-on-changes' is\n      \
                 passed.\n  \
             4   '--fix' can't write some formatted journals.\n  \
             64  The arguments are wrong, like an unknown option or '-' with files, or the\n      \
                 values of the environment variables.\n  \
             66  The paths passed don't exist or can't be read, or no journals are found.\n\
             \n\
             The codes 1, 2 and 4 are added when several of these issues happen, like 3\n\
             when some journals have syntax errors and formatting changes others, or 6\n\
             when '--fix' can't write some journals that formatting changes. The codes 64\n\
             and 66 stop hledger-fmt before formatting, so they are not added to others.\n\
             \n\
             To disable colors in the output, set the environment variable NO_COLOR.",
        )
}
