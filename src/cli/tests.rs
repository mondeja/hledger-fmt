use ctor::ctor;
use tempfile::TempDir;

#[cfg(not(windows))]
static EXECUTABLE_PATH: &str = "target/debug/hledger-fmt";
#[cfg(windows)]
static EXECUTABLE_PATH: &str = "target\\debug\\hledger-fmt.exe";

#[ctor]
/// Check that the CLI is built and located at `./target/debug/hledger-fmt`.
///
/// This function only runs once, at the start of the test suite.
unsafe fn check_cli_is_built() {
    if !std::path::Path::new(EXECUTABLE_PATH).exists() {
        panic!("CLI not built. Run `cargo build` to build the hledger-fmt debug executable!\n");
    }

    // Check that the executable has been compiled with the `diff` feature enabled.
    let mut cmd = build_cmd();
    let output = cmd.arg("--help").output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !stdout.contains("--no-diff") {
        panic!("The CLI executable must be built with the `diff` feature enabled.\n\
                Run `cargo build` to build the hledger-fmt debug executable with the `diff` feature enabled!\n");
    }
}

fn build_cmd() -> assert_cmd::Command {
    let current_source_file = std::path::absolute(file!()).unwrap();
    let target_bin = current_source_file
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(EXECUTABLE_PATH);
    assert_cmd::Command::new(&target_bin)
}

fn tempdir() -> TempDir {
    TempDir::new().unwrap()
}

fn init_cmd(dir: &TempDir) -> assert_cmd::Command {
    let mut cmd = build_cmd();
    cmd.current_dir(dir.path());
    cmd
}

fn assert_contains_journal(value: &str, expected_journal_substring: &str) {
    let normalized_value = value.replace(std::path::MAIN_SEPARATOR_STR, "/");
    assert!(
        normalized_value.contains(expected_journal_substring),
        "Expected to find journal substring:\n\
         --------------------\n\
         {}\n\
         --------------------\n\
         in value:\n\
         --------------------\n\
         {}\n\
         --------------------",
        expected_journal_substring,
        normalized_value
    );
}

/// When no argument is passed and there are no journal files in the current
/// directory nor its subdirectories, hledger-fmt prints help and exits with
/// error code.
#[test]
fn no_args_and_no_journals_prints_help() {
    let dir = tempdir();
    let mut cmd = init_cmd(&dir);

    let output = cmd.output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(
        "No hledger journal files found in the current directory nor its subdirectories."
    ))
}

/// Walks the current directory and its subdirectories to find hledger journal files.
#[test]
fn walks_directory() {
    let dir = tempdir();
    let file = dir.path().join("test.journal");
    std::fs::write(&file, "2015-10-16 food\n  expenses:food     $10\n").unwrap();
    let subdir = dir.path().join("subdir");
    std::fs::create_dir(&subdir).unwrap();
    let subfile = subdir.join("test.hledger");
    std::fs::write(&subfile, "2015-10-16 food\n  expenses:food     $10\n").unwrap();

    let mut cmd = init_cmd(&dir);

    let output = cmd.output().unwrap();
    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.is_empty(), "{}", stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_contains_journal(
        &stderr,
        "=====================
./subdir/test.hledger
=====================
  2015-10-16 food
-   expenses:food     $10
+   expenses:food  $10",
    );

    assert_contains_journal(
        &stderr,
        "==============
./test.journal
==============
  2015-10-16 food
-   expenses:food     $10
+   expenses:food  $10",
    );
}

/// `--exit-zero-on-changes` exits with code 0 when there are changes.
#[test]
fn exit_zero_on_changes_with_changes() {
    let dir = tempdir();
    let file = dir.path().join("test.journal");
    std::fs::write(&file, "2015-10-16 food\n  expenses:food     $10\n").unwrap();
    let mut cmd = init_cmd(&dir);
    let cmd = cmd.arg("--exit-zero-on-changes");

    let output = cmd.output().unwrap();
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        &stderr,
        "  2015-10-16 food
-   expenses:food     $10
+   expenses:food  $10
"
    );
}

/// `--no-diff` does not print diff, but formatted content instead.
#[test]
fn no_diff_prints_formatted_content() {
    let dir = tempdir();
    let file = dir.path().join("test.journal");
    std::fs::write(&file, "2015-10-16 food\n  expenses:food     $10\n").unwrap();
    let mut cmd = init_cmd(&dir);
    let cmd = cmd.arg("--no-diff");

    let output = cmd.output().unwrap();
    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        &stdout,
        "2015-10-16 food
  expenses:food  $10
"
    );
}

/// `--no-diff` + `--exit-zero-on-changes`.
#[test]
fn no_diff_and_exit_zero_on_changes() {
    let dir = tempdir();
    let file = dir.path().join("test.journal");
    std::fs::write(&file, "2015-10-16 food\n  expenses:food     $10\n").unwrap();
    let mut cmd = init_cmd(&dir);
    let cmd = cmd.arg("--no-diff").arg("--exit-zero-on-changes");
    let output = cmd.output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        &stdout,
        "2015-10-16 food
  expenses:food  $10
"
    );
}

/// Journal with control characters in a comment, a bell and an ANSI escape
/// sequence, which are kept in the diffs
const JOURNAL_WITH_CONTROL_CHARACTERS: &str =
    "2015-10-16 food\n  expenses:food     $10  ; bell \x07 and \x1b[31mred\n";

/// Diffs printed to STDERR when it doesn't support colors have no colors
/// and keep the control characters of the journal.
#[test]
fn diff_without_colors_keeps_control_characters() {
    let expected = "  2015-10-16 food
-   expenses:food     $10  ; bell \x07 and \x1b[31mred
+   expenses:food  $10  ; bell \x07 and \x1b[31mred
";

    // STDERR captured by a pipe doesn't support colors, and `NO_COLOR`
    // disables them
    for no_color in [false, true] {
        let dir = tempdir();
        let file = dir.path().join("test.journal");
        std::fs::write(&file, JOURNAL_WITH_CONTROL_CHARACTERS).unwrap();
        let mut cmd = init_cmd(&dir);
        cmd.arg("--exit-zero-on-changes")
            .env_remove("CLICOLOR_FORCE")
            .env_remove("NO_COLOR");
        if no_color {
            cmd.env("NO_COLOR", "1");
        }

        let output = cmd.output().unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            expected,
            "NO_COLOR={no_color}"
        );
    }
}

/// Diffs printed to STDERR when colors are forced have the lines colored by
/// their changes and keep the control characters of the journal.
#[cfg(feature = "color")]
#[test]
fn diff_with_colors() {
    let dir = tempdir();
    let file = dir.path().join("test.journal");
    std::fs::write(&file, JOURNAL_WITH_CONTROL_CHARACTERS).unwrap();
    let mut cmd = init_cmd(&dir);
    cmd.arg("--exit-zero-on-changes")
        .env("CLICOLOR_FORCE", "1")
        .env_remove("NO_COLOR");

    let output = cmd.output().unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "\x1b[2m  2015-10-16 food
\x1b[0m\x1b[91m-   expenses:food     $10  ; bell \x07 and \x1b[31mred
\x1b[0m\x1b[92m+   expenses:food  $10  ; bell \x07 and \x1b[31mred
\x1b[0m"
    );
}

/// The names of the files are printed before their diffs, which are
/// buffered, also with colors.
#[cfg(feature = "color")]
#[test]
fn diffs_with_colors_of_multiple_files() {
    let dir = tempdir();
    std::fs::write(
        dir.path().join("a.journal"),
        "2015-10-16 food\n  expenses:food     $10\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("b.journal"),
        "2015-10-17 rent\n  expenses:rent     $20\n",
    )
    .unwrap();
    let mut cmd = init_cmd(&dir);
    cmd.arg("--exit-zero-on-changes")
        .arg("a.journal")
        .arg("b.journal")
        .env("CLICOLOR_FORCE", "1")
        .env_remove("NO_COLOR");

    let output = cmd.output().unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "=========
a.journal
=========
\x1b[2m  2015-10-16 food
\x1b[0m\x1b[91m-   expenses:food     $10
\x1b[0m\x1b[92m+   expenses:food  $10
\x1b[0m
=========
b.journal
=========
\x1b[2m  2015-10-17 rent
\x1b[0m\x1b[91m-   expenses:rent     $20
\x1b[0m\x1b[92m+   expenses:rent  $20
\x1b[0m"
    );
}

/// Formatted journals are not printed nor written, and exit with code 0.
#[test]
fn formatted_journal() {
    let content = "2015-10-16 food\n  expenses:food  $10\n";
    for fix in [false, true] {
        let dir = tempdir();
        let file = dir.path().join("test.journal");
        std::fs::write(&file, content).unwrap();
        let mut cmd = init_cmd(&dir);
        if fix {
            cmd.arg("--fix");
        }

        let output = cmd.output().unwrap();
        assert!(output.status.success(), "--fix={fix}");
        assert!(output.stdout.is_empty(), "--fix={fix}");
        assert!(output.stderr.is_empty(), "--fix={fix}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), content);
    }
}

#[cfg(feature = "gitignore")]
const UNFORMATTED_JOURNAL: &str = "2015-10-16 food\n  expenses:food     $10\n";
#[cfg(feature = "gitignore")]
const FORMATTED_JOURNAL: &str = "2015-10-16 food\n  expenses:food  $10\n";

/// Write files in a directory, creating their directories, unformatted
/// journals if their content is not given
#[cfg(feature = "gitignore")]
fn write_files(dir: &std::path::Path, files: &[&str]) {
    for file in files {
        let (path, content) = file.split_once(':').unwrap_or((file, UNFORMATTED_JOURNAL));
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content.replace("\\n", "\n")).unwrap();
    }
}

/// Paths of the journals of a directory that are formatted
#[cfg(feature = "gitignore")]
fn formatted_journals<'p>(dir: &std::path::Path, journals: &[&'p str]) -> Vec<&'p str> {
    journals
        .iter()
        .filter(|path| std::fs::read_to_string(dir.join(path)).unwrap() == FORMATTED_JOURNAL)
        .copied()
        .collect()
}

/// Run hledger-fmt with `--fix` in a directory, following `.gitignore` files
#[cfg(feature = "gitignore")]
fn fix(dir: &std::path::Path, args: &[&str]) {
    let output = build_cmd()
        .current_dir(dir)
        .arg("--fix")
        .arg("--exit-zero-on-changes")
        .args(args)
        .env_remove("HLEDGER_FMT_GITIGNORE")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Journals of a repository with `.gitignore` files and `info/exclude`
#[cfg(feature = "gitignore")]
const REPOSITORY_JOURNALS: [&str; 10] = [
    "a.journal",
    "ignored.journal",
    "excluded.journal",
    "ignored/b.journal",
    "c.hledger",
    "kept.hledger",
    "sub/c.hledger",
    "sub/d.journal",
    "sub/e.journal",
    ".git/f.journal",
];

#[cfg(feature = "gitignore")]
fn write_repository(dir: &std::path::Path) {
    write_files(
        dir,
        &[
            ".git/info/exclude:excluded.journal\\n",
            ".gitignore:ignored.journal\\nignored/\\n*.hledger\\n!kept.hledger\\n",
            "sub/.gitignore:!c.hledger\\nd.journal\\n",
        ],
    );
    write_files(dir, &REPOSITORY_JOURNALS);
}

/// The files and directories ignored by the `.gitignore` files and
/// `info/exclude` of a repository are skipped, like by git, and so is `.git`.
#[cfg(feature = "gitignore")]
#[test]
fn gitignore_skips_ignored_files() {
    let dir = tempdir();
    write_repository(dir.path());

    fix(dir.path(), &[]);
    assert_eq!(
        formatted_journals(dir.path(), &REPOSITORY_JOURNALS),
        [
            "a.journal",
            "kept.hledger",
            "sub/c.hledger",
            "sub/e.journal"
        ]
    );
}

/// The rules of the `.gitignore` files of the parent directories apply when
/// walking a subdirectory, which is walked even if they ignore it.
#[cfg(feature = "gitignore")]
#[test]
fn gitignore_of_parent_directories() {
    let dir = tempdir();
    write_repository(dir.path());

    fix(&dir.path().join("sub"), &[]);
    assert_eq!(
        formatted_journals(dir.path(), &REPOSITORY_JOURNALS),
        ["sub/c.hledger", "sub/e.journal"]
    );

    fix(&dir.path().join("ignored"), &[]);
    assert_eq!(
        formatted_journals(dir.path(), &REPOSITORY_JOURNALS),
        ["ignored/b.journal", "sub/c.hledger", "sub/e.journal"]
    );
}

/// Files passed are formatted even if ignored.
#[cfg(feature = "gitignore")]
#[test]
fn gitignore_doesnt_skip_files_passed() {
    let dir = tempdir();
    write_repository(dir.path());

    fix(dir.path(), &["ignored.journal", "c.hledger"]);
    assert_eq!(
        formatted_journals(dir.path(), &REPOSITORY_JOURNALS),
        ["ignored.journal", "c.hledger"]
    );
}

/// Outside repositories `.gitignore` files are not followed, and inside
/// nested repositories only their own rules apply.
#[cfg(feature = "gitignore")]
#[test]
fn gitignore_only_inside_repositories() {
    let journals = ["a.journal", "nested/a.journal", "nested/b.journal"];

    let dir = tempdir();
    write_files(dir.path(), &[".gitignore:a.journal\\n"]);
    write_files(dir.path(), &journals);
    fix(dir.path(), &[]);
    assert_eq!(formatted_journals(dir.path(), &journals), journals);

    let dir = tempdir();
    write_files(
        dir.path(),
        &[
            ".git/HEAD:",
            ".gitignore:a.journal\\n",
            "nested/.git/HEAD:",
            "nested/.gitignore:b.journal\\n",
        ],
    );
    write_files(dir.path(), &journals);
    fix(dir.path(), &[]);
    assert_eq!(
        formatted_journals(dir.path(), &journals),
        ["nested/a.journal"]
    );
}

/// `HLEDGER_FMT_GITIGNORE=false` disables following `.gitignore` files.
#[cfg(all(feature = "gitignore", feature = "env"))]
#[test]
fn gitignore_disabled_by_environment_variable() {
    let dir = tempdir();
    write_repository(dir.path());

    let output = build_cmd()
        .current_dir(dir.path())
        .arg("--fix")
        .arg("--exit-zero-on-changes")
        .env("HLEDGER_FMT_GITIGNORE", "false")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        formatted_journals(dir.path(), &REPOSITORY_JOURNALS),
        REPOSITORY_JOURNALS
    );
}

/// With `core.ignoreCase` enabled in the configuration of the repository,
/// patterns are case insensitive.
#[cfg(feature = "gitignore")]
#[test]
fn gitignore_ignore_case() {
    let journals = ["a.journal", "b.hledger"];
    for (ignore_case, expected) in [(false, &journals[..]), (true, &journals[1..])] {
        let dir = tempdir();
        let config = format!(".git/config:[core]\\nignorecase = {ignore_case}\\n");
        write_files(dir.path(), &[&config, ".gitignore:*.JOURNAL\\n"]);
        write_files(dir.path(), &journals);
        fix(dir.path(), &[]);
        assert_eq!(
            formatted_journals(dir.path(), &journals),
            expected,
            "core.ignoreCase={ignore_case}"
        );
    }
}

/// `--no-gitignore` disables following `.gitignore` files.
#[cfg(feature = "gitignore")]
#[test]
fn gitignore_disabled_by_option() {
    let dir = tempdir();
    write_repository(dir.path());

    fix(dir.path(), &["--no-gitignore"]);
    assert_eq!(
        formatted_journals(dir.path(), &REPOSITORY_JOURNALS),
        REPOSITORY_JOURNALS
    );
}

/// `--no-gitignore` takes precedence over `HLEDGER_FMT_GITIGNORE=true`.
#[cfg(all(feature = "gitignore", feature = "env"))]
#[test]
fn gitignore_option_takes_precedence_over_environment_variable() {
    let dir = tempdir();
    write_repository(dir.path());

    let output = build_cmd()
        .current_dir(dir.path())
        .arg("--fix")
        .arg("--exit-zero-on-changes")
        .arg("--no-gitignore")
        .env("HLEDGER_FMT_GITIGNORE", "true")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        formatted_journals(dir.path(), &REPOSITORY_JOURNALS),
        REPOSITORY_JOURNALS
    );
}
