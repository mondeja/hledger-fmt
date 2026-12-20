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

/// Major and minor version of git, if it is installed, which is
/// required in CI, where the test fails without it, otherwise it is
/// skipped with a warning
fn git_version() -> Option<(u32, u32)> {
    use std::io::Write;

    if let Ok(output) = std::process::Command::new("git").arg("--version").output() {
        // like `git version 2.53.0` or `git version 2.53.0.windows.1`
        let output = String::from_utf8_lossy(&output.stdout);
        let version = output.split_whitespace().nth(2).unwrap_or_default();
        let mut numbers = version.split('.').map(|number| number.parse().unwrap_or(0));
        return Some((numbers.next().unwrap_or(0), numbers.next().unwrap_or(0)));
    }
    let ci = std::env::var("CI").is_ok_and(|ci| !ci.is_empty() && ci != "false");
    assert!(!ci, "git is required to run the tests in CI");
    // the output of the print macros is captured by the tests
    let _ = writeln!(
        std::io::stderr(),
        "warning: git is not installed, skipping the tests that run it"
    );
    None
}

/// Run git in a directory, without the system and global configurations
fn git(dir: &std::path::Path, args: &[&str]) -> Vec<u8> {
    let no_config = dir.join("nonexistent-config");
    let output = std::process::Command::new("git")
        .arg("-c")
        .arg(format!("core.excludesFile={}", no_config.display()))
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", &no_config)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// When no argument is passed and there are no journal files in the current
/// directory nor its subdirectories, hledger-fmt prints help and exits with
/// error code.
#[test]
fn no_args_and_no_journals_prints_help() {
    let dir = tempdir();
    let mut cmd = init_cmd(&dir);

    let output = cmd.output().unwrap();
    assert_eq!(output.status.code(), Some(66));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(
        "No hledger journal files found in the current directory nor its subdirectories."
    ))
}

/// Wrong arguments exit with code 64, instead of the code 2 of clap, which
/// means that journals were not formatted, and `--help` and `--version` with
/// code 0
#[test]
fn exit_codes_of_arguments() {
    for (arg, code) in [
        ("--wrong", 64),
        ("--stdin-filename", 64),
        ("--help", 0),
        ("--version", 0),
    ] {
        let output = init_cmd(&tempdir()).arg(arg).output().unwrap();
        assert_eq!(output.status.code(), Some(code), "{arg}");
        let printed = if code == 0 {
            &output.stdout
        } else {
            &output.stderr
        };
        assert!(!printed.is_empty(), "{arg}");
    }
}

/// The exit codes of the issues found formatting journals are added, and
/// paths that don't exist exit with code 66 before formatting
#[test]
fn exit_codes_of_issues() {
    let dir = tempdir();
    std::fs::write(
        dir.path().join("unformatted.journal"),
        "2015-10-16 food\n  expenses:food     $10\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("syntax error.journal"), "  foo\n").unwrap();

    for (args, code) in [
        (&[][..], 3),
        (&["--exit-zero-on-changes"], 1),
        (&["unformatted.journal"], 2),
        (&["unformatted.journal", "nonexistent.journal"], 66),
    ] {
        let output = init_cmd(&dir).args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?}");
    }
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
        "--- a/subdir/test.hledger
+++ b/subdir/test.hledger
@@ -1,2 +1,2 @@
 2015-10-16 food
-  expenses:food     $10
+  expenses:food  $10",
    );

    assert_contains_journal(
        &stderr,
        "--- a/test.journal
+++ b/test.journal
@@ -1,2 +1,2 @@
 2015-10-16 food
-  expenses:food     $10
+  expenses:food  $10",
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
        "--- a/test.journal
+++ b/test.journal
@@ -1,2 +1,2 @@
 2015-10-16 food
-  expenses:food     $10
+  expenses:food  $10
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

/// `--no-diff` prints the journals that are formatted already as they
/// are, and exits with code 0
#[test]
fn no_diff_prints_formatted_journals() {
    let content = "2015-10-16 food\n  expenses:food  $10\n";
    let output = init_cmd(&tempdir())
        .args(["--no-diff", "-"])
        .write_stdin(content)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), content);
}

/// All the files and directories passed are formatted
#[test]
fn formats_all_files_and_directories_passed() {
    let dir = tempdir();
    for subdir in ["a", "b"] {
        std::fs::create_dir(dir.path().join(subdir)).unwrap();
    }
    let files = ["a/a.journal", "b/b.journal", "c.journal"];
    for file in files {
        std::fs::write(
            dir.path().join(file),
            "2015-10-16 food\n  expenses:food     $10\n",
        )
        .unwrap();
    }

    let output = init_cmd(&dir)
        .args(["--fix", "a", "b", "c.journal"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    for file in files {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(file)).unwrap(),
            "2015-10-16 food\n  expenses:food  $10\n",
            "{file}"
        );
    }
}

/// STDIN is not formatted with files
#[test]
fn stdin_and_files_at_the_same_time() {
    let dir = tempdir();
    std::fs::write(
        dir.path().join("test.journal"),
        "2015-10-16 food\n  expenses:food     $10\n",
    )
    .unwrap();

    for args in [
        &["-", "test.journal"][..],
        &["--stdin-filename", "stdin.journal", "test.journal"],
    ] {
        let output = init_cmd(&dir)
            .args(args)
            .write_stdin("2015-10-16 food\n  expenses:food     $10\n")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "Cannot read from STDIN and pass files at the same time.\n",
            "{args:?}"
        );
    }
}

/// Empty STDIN is an empty journal, which is formatted already
#[test]
fn empty_stdin() {
    let output = init_cmd(&tempdir())
        .args(["--no-diff", "-"])
        .write_stdin("")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

/// `--fix` prints formatted STDIN, which has no file to write, even if
/// `--stdin-filename` passes its path
#[test]
fn fix_stdin() {
    let dir = tempdir();
    for args in [
        &["--fix", "-"][..],
        &["--fix", "--stdin-filename", "test.journal"],
    ] {
        let output = init_cmd(&dir)
            .args(args)
            .write_stdin("2015-10-16 food\n  expenses:food     $10\n")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "2015-10-16 food\n  expenses:food  $10\n",
            "{args:?}"
        );
    }
    assert!(!dir.path().join("test.journal").exists());
}

/// Files that `--fix` can't write exit with code 4, even with
/// `--exit-zero-on-changes`
#[test]
fn fix_files_that_cant_be_written() {
    let dir = tempdir();
    let file = dir.path().join("test.journal");
    std::fs::write(&file, "2015-10-16 food\n  expenses:food     $10\n").unwrap();
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions).unwrap();
    if std::fs::OpenOptions::new().write(true).open(&file).is_ok() {
        // users like root can write read-only files
        return;
    }

    let output = init_cmd(&dir)
        .args(["--fix", "--exit-zero-on-changes"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("Error writing file "), "{stderr}");
}

/// Transactions whose amounts are aligned by their decimal marks, which
/// depend on the `commodity` directives of the files included before them
const TRANSACTION_WITH_DECIMAL_MARKS: &str = "
2025-01-01 cash
    a  100.50 EUR
    b  9,999 JPY
";

/// The decimal marks declared by the `commodity` directives of included
/// files apply to the amounts after them, like for hledger, but not the ones
/// declared by their `decimal-mark` and `D` directives
#[test]
fn decimal_marks_declared_by_included_files() {
    let dir = tempdir();
    let commodities = dir.path().join("commodities");
    std::fs::create_dir_all(commodities.join("yen")).unwrap();
    std::fs::write(
        commodities.join("all.journal"),
        "include yen/*.journal\ndecimal-mark ,\nD 1.000,00 EUR\n",
    )
    .unwrap();
    // with a byte order mark, which hledger ignores
    std::fs::write(
        commodities.join("yen").join("jpy.journal"),
        "\u{feff}commodity 1,000. JPY\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("main.journal"),
        format!("include commodities/all.journal\n{TRANSACTION_WITH_DECIMAL_MARKS}"),
    )
    .unwrap();

    let output = init_cmd(&dir)
        .arg("--no-diff")
        .arg("main.journal")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "include commodities/all.journal

2025-01-01 cash
    a    100.50 EUR
    b  9,999 JPY
"
    );
}

/// Included files that include the files that include them are skipped, and
/// the files included after the amounts or missing don't change them
#[test]
fn included_files_that_include_themselves() {
    let dir = tempdir();
    std::fs::write(
        dir.path().join("a.journal"),
        "include main.journal\ncommodity 1,000. JPY\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("b.journal"), "commodity 1.000,00 JPY\n").unwrap();
    std::fs::write(
        dir.path().join("main.journal"),
        format!(
            "include missing.journal\ninclude a.journal\n{TRANSACTION_WITH_DECIMAL_MARKS}\n\
             include b.journal\n"
        ),
    )
    .unwrap();

    let output = init_cmd(&dir)
        .arg("--no-diff")
        .arg("main.journal")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "include missing.journal
include a.journal

2025-01-01 cash
    a    100.50 EUR
    b  9,999 JPY

include b.journal
"
    );
}

/// Files that include each other, which is a cycle for hledger, are not read
/// in all their orders, which would take too long
#[test]
fn files_that_include_each_other() {
    let dir = tempdir();
    for i in 0..12 {
        std::fs::write(
            dir.path().join(format!("{i:02}.journal")),
            "include *.journal\ncommodity 1,000. JPY\n",
        )
        .unwrap();
    }
    std::fs::write(
        dir.path().join("main.journal"),
        format!("include *.journal\n{TRANSACTION_WITH_DECIMAL_MARKS}"),
    )
    .unwrap();

    let output = init_cmd(&dir)
        .arg("--no-diff")
        .arg("main.journal")
        .timeout(std::time::Duration::from_secs(10))
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "include *.journal

2025-01-01 cash
    a    100.50 EUR
    b  9,999 JPY
"
    );
}

/// The journals included by others among the formatted ones inherit the
/// decimal marks declared before the `include` directives, like for hledger,
/// also through other included files, but not when formatted alone
#[test]
fn decimal_marks_inherited_from_including_journals() {
    let dir = tempdir();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(
        dir.path().join("main.journal"),
        "commodity 1,000. JPY\ninclude 2025.journal\ninclude sub/index.journal\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("sub").join("index.journal"),
        "include 2026.journal\n",
    )
    .unwrap();
    for journal in ["2025.journal", "sub/2026.journal"] {
        std::fs::write(
            dir.path().join(journal),
            TRANSACTION_WITH_DECIMAL_MARKS.trim_start(),
        )
        .unwrap();
    }

    let output = init_cmd(&dir)
        .arg("--no-diff")
        .arg("2025.journal")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "2025-01-01 cash
    a  100.50 EUR
    b    9,999 JPY
"
    );

    init_cmd(&dir).arg("--fix").output().unwrap();
    for journal in ["2025.journal", "sub/2026.journal"] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(journal)).unwrap(),
            "2025-01-01 cash
    a    100.50 EUR
    b  9,999 JPY
",
            "{journal}"
        );
    }
}

/// The journals that include others and are included by others pass the
/// decimal marks that they inherit, whatever the order of the journals
#[test]
fn decimal_marks_inherited_through_including_journals() {
    let dir = tempdir();
    std::fs::write(
        dir.path().join("main.journal"),
        "decimal-mark ,\ninclude accounts.journal\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("accounts.journal"),
        "include transactions.journal\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("transactions.journal"),
        "2025-01-01 cash\n    a  100,50 EUR\n    b  9.999 JPY\n",
    )
    .unwrap();

    init_cmd(&dir)
        .arg("--fix")
        .arg("accounts.journal")
        .arg("main.journal")
        .arg("transactions.journal")
        .output()
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("transactions.journal")).unwrap(),
        "2025-01-01 cash
    a    100,50 EUR
    b  9.999 JPY
"
    );
}

/// The paths of the `include` directives of STDIN are relative to the
/// current directory
#[test]
fn files_included_by_stdin() {
    let dir = tempdir();
    std::fs::write(dir.path().join("jpy.journal"), "commodity 1,000. JPY\n").unwrap();

    let output = init_cmd(&dir)
        .arg("--no-diff")
        .arg("-")
        .write_stdin(format!(
            "include *.journal\n{TRANSACTION_WITH_DECIMAL_MARKS}"
        ))
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "include *.journal

2025-01-01 cash
    a    100.50 EUR
    b  9,999 JPY
"
    );
}

/// The paths of the `include` directives of STDIN are relative to the
/// directory of the journal that `--stdin-filename` passes, which reads STDIN
/// without passing `-`
#[test]
fn files_included_by_stdin_with_filename() {
    let dir = tempdir();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/jpy.journal"), "commodity 1,000. JPY\n").unwrap();
    let journal = format!("include jpy.journal\n{TRANSACTION_WITH_DECIMAL_MARKS}");

    let output = init_cmd(&dir)
        .args(["--no-diff", "--stdin-filename", "sub/main.journal"])
        .write_stdin(journal.clone())
        .output()
        .unwrap();
    let formatted = "include jpy.journal

2025-01-01 cash
    a    100.50 EUR
    b  9,999 JPY
";
    assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);

    // relative to the current directory, the included file is not found
    let output = init_cmd(&dir)
        .args(["--no-diff", "-"])
        .write_stdin(journal)
        .output()
        .unwrap();
    assert_ne!(String::from_utf8_lossy(&output.stdout), formatted);
}

/// The errors and the diffs of STDIN show the path that `--stdin-filename`
/// passes, unless it is empty, like editors can pass for new files
#[test]
fn stdin_filename_in_errors_and_diffs() {
    let output = init_cmd(&tempdir())
        .args(["--stdin-filename", "sub/main.journal"])
        .write_stdin("2015-10-16 food\n  expenses:food     $10\n")
        .env_remove("CLICOLOR_FORCE")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        concat!(
            "--- a/sub/main.journal\n",
            "+++ b/sub/main.journal\n",
            "@@ -1,2 +1,2 @@\n",
            " 2015-10-16 food\n",
            "-  expenses:food     $10\n",
            "+  expenses:food  $10\n",
        )
    );

    for (path, name) in [("sub/main.journal", "sub/main.journal"), ("", "[STDIN]")] {
        let output = init_cmd(&tempdir())
            .args(["--stdin-filename", path])
            .write_stdin("  foo\n")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.starts_with(&format!("hledger-fmt error: {name}:1:3:\n")),
            "{stderr}"
        );
    }
}

/// `HLEDGER_FMT_END_OF_LINE` sets the line endings of the formatted journals,
/// which are like their first line by default
#[cfg(feature = "env")]
#[test]
fn end_of_line_from_environment_variable() {
    let dir = tempdir();
    let file = dir.path().join("test.journal");
    for (end_of_line, expected) in [
        (None, "2015-10-16 food\r\n  expenses:food  $10\r\n"),
        (Some("lf"), "2015-10-16 food\n  expenses:food  $10\n"),
        (Some("crlf"), "2015-10-16 food\r\n  expenses:food  $10\r\n"),
    ] {
        std::fs::write(&file, "2015-10-16 food\r\n  expenses:food     $10\r\n").unwrap();
        let mut cmd = init_cmd(&dir);
        cmd.arg("--fix").env_remove("HLEDGER_FMT_END_OF_LINE");
        if let Some(end_of_line) = end_of_line {
            cmd.env("HLEDGER_FMT_END_OF_LINE", end_of_line);
        }
        cmd.output().unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            expected,
            "{end_of_line:?}"
        );
    }
}

/// `--entry-spacing` sets the minimum number of spaces between entry columns,
/// 2 at least, taking precedence over `HLEDGER_FMT_ENTRY_SPACING`
#[test]
fn entry_spacing_option() {
    let output = init_cmd(&tempdir())
        .args(["--no-diff", "--entry-spacing", "4", "-"])
        .env("HLEDGER_FMT_ENTRY_SPACING", "3")
        .write_stdin("2015-10-16 food\n  expenses:food  $10  ; comment\n")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "2015-10-16 food\n  expenses:food    $10    ; comment\n"
    );

    for spaces in ["1", "0", "two"] {
        let output = init_cmd(&tempdir())
            .args(["--entry-spacing", spaces, "-"])
            .write_stdin("")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(64), "{spaces}");
    }
}

/// Invalid values of the environment variables exit with code 64, unless
/// the options replace them
#[cfg(feature = "env")]
#[test]
fn invalid_environment_variables() {
    for (name, value, args, code) in [
        ("HLEDGER_FMT_ENTRY_SPACING", "1", &[][..], 64),
        ("HLEDGER_FMT_ENTRY_SPACING", "two", &[], 64),
        (
            "HLEDGER_FMT_ENTRY_SPACING",
            "1",
            &["--entry-spacing", "2"],
            0,
        ),
        ("HLEDGER_FMT_ENTRY_SPACING", "", &[], 0),
        ("HLEDGER_FMT_END_OF_LINE", "cr", &[], 64),
        ("HLEDGER_FMT_END_OF_LINE", "cr", &["--eol", "lf"], 0),
    ] {
        let output = init_cmd(&tempdir())
            .args(["--no-diff", "-"])
            .args(args)
            .env(name, value)
            .write_stdin("2015-10-16 food\n  expenses:food  $10\n")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{name}={value} {args:?}");
        if code == 64 {
            assert_eq!(
                String::from_utf8_lossy(&output.stderr),
                format!(
                    "Invalid value '{value}' of the environment variable {name}: {}\n",
                    if name == "HLEDGER_FMT_END_OF_LINE" {
                        "expected 'auto', 'lf' or 'crlf'."
                    } else {
                        "expected a number of spaces, 2 at least."
                    }
                ),
            );
        }
    }
}

/// `--end-of-line`, or `--eol`, sets the line endings of the formatted
/// journals, in any case, taking precedence over `HLEDGER_FMT_END_OF_LINE`
#[test]
fn end_of_line_option() {
    let dir = tempdir();
    let file = dir.path().join("test.journal");
    let lf = "2015-10-16 food\n  expenses:food     $10\n";
    let crlf = "2015-10-16 food\r\n  expenses:food     $10\r\n";
    let formatted_lf = "2015-10-16 food\n  expenses:food  $10\n";
    let formatted_crlf = "2015-10-16 food\r\n  expenses:food  $10\r\n";
    for (args, content, environment, expected) in [
        (&["--end-of-line", "crlf"][..], lf, "lf", formatted_crlf),
        (&["--eol", "lf"], crlf, "crlf", formatted_lf),
        (&["--eol", "auto"], crlf, "lf", formatted_crlf),
        (&["--eol", "CRLF"], lf, "lf", formatted_crlf),
    ] {
        std::fs::write(&file, content).unwrap();
        let output = init_cmd(&dir)
            .arg("--fix")
            .args(args)
            .env("HLEDGER_FMT_END_OF_LINE", environment)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            expected,
            "{args:?}"
        );
    }

    let output = init_cmd(&dir).args(["--eol", "cr"]).output().unwrap();
    assert_eq!(output.status.code(), Some(64));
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
    let expected = "--- a/test.journal
+++ b/test.journal
@@ -1,2 +1,2 @@
 2015-10-16 food
-  expenses:food     $10  ; bell \x07 and \x1b[31mred
+  expenses:food  $10  ; bell \x07 and \x1b[31mred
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

/// The lines of the diffs are aligned like other diffs align them, with all
/// kinds of changes: whitespace inside lines, tabs, CRLF line endings, blank
/// lines added and changed, multiline comments and a last line without
/// newline, in one hunk, as they are separated by up to 6 equal lines
#[test]
fn diff_of_journal_with_all_kinds_of_changes() {
    let journal = concat!(
        "commodity   1,000.00 USD   ; dollar\n",
        "account assets:cash\r\n",
        "\n",
        "2025-01-01   *   (123)   Shop  ; title comment\n",
        "  expenses:food     $10.00   ; food\n",
        "  assets:cash\n",
        "2025-01-02 Rent\n",
        "    expenses:rent  $1,000.00\n",
        "    assets:bank\n",
        "   \n",
        "comment\n",
        "  multiline   comment   kept\n",
        "end comment\n",
        "2025-01-03 Last\n",
        "\texpenses:misc  5 EUR\n",
        "\tassets:cash",
    );
    let expected = concat!(
        "--- a/test.journal\n",
        "+++ b/test.journal\n",
        "@@ -1,16 +1,17 @@\n",
        "-commodity   1,000.00 USD   ; dollar\n",
        "-account assets:cash\r\n",
        "+commodity 1,000.00 USD  ; dollar\n",
        "+account assets:cash\n",
        " \n",
        "-2025-01-01   *   (123)   Shop  ; title comment\n",
        "-  expenses:food     $10.00   ; food\n",
        "+2025-01-01 * (123) Shop  ; title comment\n",
        "+  expenses:food  $10.00  ; food\n",
        "   assets:cash\n",
        "+\n",
        " 2025-01-02 Rent\n",
        "     expenses:rent  $1,000.00\n",
        "     assets:bank\n",
        "-   \n",
        "+\n",
        " comment\n",
        "   multiline   comment   kept\n",
        " end comment\n",
        " 2025-01-03 Last\n",
        "-\texpenses:misc  5 EUR\n",
        "-\tassets:cash\n",
        "\\ No newline at end of file\n",
        "+    expenses:misc  5 EUR\n",
        "+    assets:cash\n",
    );

    let dir = tempdir();
    std::fs::write(dir.path().join("test.journal"), journal).unwrap();
    let output = init_cmd(&dir)
        .arg("--exit-zero-on-changes")
        .env_remove("CLICOLOR_FORCE")
        .output()
        .unwrap();
    assert!(output.stdout.is_empty());
    assert_eq!(String::from_utf8_lossy(&output.stderr), expected);
}

/// The last line of a journal without newline is followed in diffs by a
/// newline and the mark of unified diffs for it
#[test]
fn diff_of_last_line_without_newline() {
    let dir = tempdir();
    std::fs::write(
        dir.path().join("test.journal"),
        "2015-10-16 food\n  expenses:food     $10",
    )
    .unwrap();
    let output = init_cmd(&dir)
        .arg("--exit-zero-on-changes")
        .env_remove("CLICOLOR_FORCE")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        concat!(
            "--- a/test.journal\n",
            "+++ b/test.journal\n",
            "@@ -1,2 +1,2 @@\n",
            " 2015-10-16 food\n",
            "-  expenses:food     $10\n",
            "\\ No newline at end of file\n",
            "+  expenses:food  $10\n",
        )
    );
}

/// The last line of a journal that ends with a carriage return without
/// newline is followed in diffs by a newline, to not print the next line
/// over it, and the mark of unified diffs for it
#[test]
fn diff_of_last_line_with_carriage_return_without_newline() {
    let dir = tempdir();
    std::fs::write(
        dir.path().join("test.journal"),
        "2015-10-16 food\n  expenses:food     $10\r",
    )
    .unwrap();
    let output = init_cmd(&dir)
        .arg("--exit-zero-on-changes")
        .env_remove("CLICOLOR_FORCE")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        concat!(
            "--- a/test.journal\n",
            "+++ b/test.journal\n",
            "@@ -1,2 +1,2 @@\n",
            " 2015-10-16 food\n",
            "-  expenses:food     $10\r\n",
            "\\ No newline at end of file\n",
            "+  expenses:food  $10\n",
        )
    );
}

/// The paths of the journals passed with absolute paths are relative to the
/// current directory in diffs, if they are inside it
#[test]
fn diff_paths_relative_to_current_directory() {
    let dir = tempdir();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let file = dir.path().join("sub").join("test.journal");
    std::fs::write(&file, "2015-10-16 food\n  expenses:food     $10\n").unwrap();
    assert!(file.is_absolute());

    let output = init_cmd(&dir)
        .arg("--exit-zero-on-changes")
        .arg(&file)
        .env_remove("CLICOLOR_FORCE")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("--- a/sub/test.journal\n+++ b/sub/test.journal\n"),
        "{stderr}"
    );
}

/// Diffs keep the bytes that are not valid UTF-8, like formatted contents
#[test]
fn diff_keeps_bytes_that_are_not_utf8() {
    let dir = tempdir();
    std::fs::write(
        dir.path().join("test.journal"),
        b"2015-10-16 food\n  expenses:food     $10  ; \xff\n",
    )
    .unwrap();
    let output = init_cmd(&dir)
        .arg("--exit-zero-on-changes")
        .env_remove("CLICOLOR_FORCE")
        .output()
        .unwrap();
    assert_eq!(
        output.stderr,
        b"--- a/test.journal\n+++ b/test.journal\n@@ -1,2 +1,2 @@\n 2015-10-16 food\n-  expenses:food     $10  ; \xff\n+  expenses:food  $10  ; \xff\n"
    );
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
        "\x1b[1m--- a/test.journal\x1b[0m
\x1b[1m+++ b/test.journal\x1b[0m
\x1b[36m@@ -1,2 +1,2 @@\x1b[0m
\x1b[2m 2015-10-16 food
\x1b[0m\x1b[91m-  expenses:food     $10  ; bell \x07 and \x1b[31mred
\x1b[0m\x1b[92m+  expenses:food  $10  ; bell \x07 and \x1b[31mred
\x1b[0m"
    );
}

/// The diffs of multiple files are separated by blank lines, also with
/// colors.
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
        "\x1b[1m--- a/a.journal\x1b[0m
\x1b[1m+++ b/a.journal\x1b[0m
\x1b[36m@@ -1,2 +1,2 @@\x1b[0m
\x1b[2m 2015-10-16 food
\x1b[0m\x1b[91m-  expenses:food     $10
\x1b[0m\x1b[92m+  expenses:food  $10
\x1b[0m
\x1b[1m--- a/b.journal\x1b[0m
\x1b[1m+++ b/b.journal\x1b[0m
\x1b[36m@@ -1,2 +1,2 @@\x1b[0m
\x1b[2m 2015-10-17 rent
\x1b[0m\x1b[91m-  expenses:rent     $20
\x1b[0m\x1b[92m+  expenses:rent  $20
\x1b[0m"
    );
}

/// The diffs are patches that `git apply` applies to format the journals
mod patches {
    use super::{build_cmd, git, git_version, tempdir};
    use std::path::Path;

    /// Apply with `git apply` the diffs printed for the journals of a
    /// directory, which must format them
    fn assert_git_applies_diffs(dir: &Path) {
        let output = build_cmd()
            .current_dir(dir)
            .arg("--exit-zero-on-changes")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap();
        assert!(
            output.status.success() && !output.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        std::fs::write(dir.join("format.diff"), &output.stderr).unwrap();
        git(dir, &["apply", "--whitespace=nowarn", "format.diff"]);

        let output = build_cmd()
            .current_dir(dir)
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap();
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "the journals are not formatted after applying their diffs:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn diffs_apply_with_git() {
        if git_version().is_none() {
            return;
        }
        // changes at the start, close enough to be in the same hunk, and at
        // the end
        let transactions: String = (1..=12)
            .map(|day| {
                let spaces = if [1, 5, 6, 12].contains(&day) {
                    "     "
                } else {
                    "  "
                };
                format!("2024-01-{day:02} t{day}\n    a{spaces}1\n    b\n\n")
            })
            .collect();
        let journals: &[(&str, &[u8])] = &[
            ("hunks.journal", transactions.as_bytes()),
            (
                "sub/dir/nested.journal",
                b"2024-01-01 x\n    a     1\n    b\n",
            ),
            (
                "last line without newline.journal",
                b"2024-01-01 x\n    a     1\n    b     2",
            ),
            ("crlf.journal", b"2024-01-01 x\r\n    a     1\r\n    b\r\n"),
            (
                "byte order mark.journal",
                "\u{feff}2024-01-01 x\n    a     1\n    b\n".as_bytes(),
            ),
            (
                "carriage return at the end.journal",
                b"2024-01-01 x\n    a     1\n    b\r",
            ),
            (
                "blank lines.journal",
                b"  \n2024-01-01 x\n    a     1\n    b\n  \n",
            ),
        ];
        let dir = tempdir();
        for (path, content) in journals {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        assert_git_applies_diffs(dir.path());
    }

    #[test]
    fn diffs_of_fuzz_corpus_apply_with_git() {
        if git_version().is_none() {
            return;
        }
        let dir = tempdir();
        let mut directories = vec![std::path::PathBuf::from("fuzz/corpus")];
        let mut journals = 0;
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    directories.push(path);
                    continue;
                }
                let content = std::fs::read(&path).unwrap();
                // the errors of the journals that can't be formatted are
                // printed instead of diffs
                if crate::format_journal_bytes(&content).is_err() {
                    continue;
                }
                // each journal in its own directory, to not include others
                let journal_dir = dir.path().join(journals.to_string());
                std::fs::create_dir(&journal_dir).unwrap();
                std::fs::write(journal_dir.join("fuzz.journal"), content).unwrap();
                journals += 1;
            }
        }
        assert!(journals > 0);
        assert_git_applies_diffs(dir.path());
    }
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

/// Tests of the CLI built with the features that change its help like the
/// default features
#[cfg(all(feature = "diff", not(feature = "gitignore"), not(feature = "tracing")))]
mod default_features {
    /// The README shows the help of the CLI built with the default features,
    /// which the test updates when it is outdated
    #[test]
    fn readme_shows_help() {
        let help = crate::cli::builder::build().render_long_help().to_string();
        // without the whitespace at the end of the lines, which is removed
        let lines: Vec<&str> = help.trim_end().lines().map(str::trim_end).collect();
        let help = lines.join("\n");

        let content = std::fs::read_to_string("README.md").unwrap();
        // the lines end with CRLF in Windows
        let readme = content.replace("\r\n", "\n");
        // the help is in the first code block after its summary
        let summary = readme
            .find("<summary>hledger-fmt --help</summary>")
            .expect("README.md has no summary of the help");
        let start = summary + readme[summary..].find("```text\n").unwrap() + "```text\n".len();
        let end = start + readme[start..].find("\n```").unwrap();
        if readme[start..end] == help {
            return;
        }

        let mut updated = format!("{}{help}{}", &readme[..start], &readme[end..]);
        if content.contains("\r\n") {
            updated = updated.replace('\n', "\r\n");
        }
        std::fs::write("README.md", updated).unwrap();
        panic!("The help in README.md was outdated, and it has been updated");
    }
}

/// Tests of the `gitignore` feature
#[cfg(feature = "gitignore")]
mod gitignore {
    use super::{build_cmd, tempdir};

    const UNFORMATTED_JOURNAL: &str = "2015-10-16 food\n  expenses:food     $10\n";
    const FORMATTED_JOURNAL: &str = "2015-10-16 food\n  expenses:food  $10\n";

    /// Write files in a directory, creating their directories, unformatted
    /// journals if their content is not given
    fn write_files(dir: &std::path::Path, files: &[&str]) {
        for file in files {
            let (path, content) = file.split_once(':').unwrap_or((file, UNFORMATTED_JOURNAL));
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content.replace("\\n", "\n")).unwrap();
        }
    }

    /// Paths of the journals of a directory that are formatted
    fn formatted_journals<'p>(dir: &std::path::Path, journals: &[&'p str]) -> Vec<&'p str> {
        journals
            .iter()
            .filter(|path| std::fs::read_to_string(dir.join(path)).unwrap() == FORMATTED_JOURNAL)
            .copied()
            .collect()
    }

    /// Run hledger-fmt with `--fix` in a directory, following `.gitignore` files
    fn fix(dir: &std::path::Path, args: &[&str]) {
        let output = build_cmd()
            .current_dir(dir)
            .arg("--fix")
            .arg("--exit-zero-on-changes")
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Journals of a repository with `.gitignore` files and `info/exclude`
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

    /// With `core.ignoreCase` enabled in the configuration of the repository,
    /// patterns are case insensitive.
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

    /// Comparison of the files skipped following `.gitignore` files with the
    /// ones that git ignores, with the git installed, to detect differences
    /// between systems and versions of git
    mod like_git {
        use super::super::{git, git_version};
        use crate::cli::{gather_files_from_directory_and_subdirectories, SearchOptions};
        use std::{collections::BTreeSet, io::Write};

        /// Journals of the repository of every case, with names valid in all the
        /// systems and not only different in case
        const JOURNALS: [&str; 16] = [
            "a.journal",
            "b.hledger",
            "c.j",
            "x y.journal",
            "#hash.journal",
            "!bang.journal",
            "[ab].journal",
            "Upper.journal",
            "ab.journal",
            "ab/h.journal",
            "build/i.journal",
            "dir/e.journal",
            "dir/sub/d.journal",
            "dir/sub/deep/f.hledger",
            "other/dir/g.journal",
            ".hidden/k.journal",
        ];

        /// Rules of a case
        #[derive(Clone, Copy)]
        struct Case {
            /// Content of the `.gitignore` file of the root of the repository
            gitignore: &'static str,
            /// Directories and contents of other `.gitignore` files
            nested: &'static [(&'static str, &'static str)],
            /// Content of `.git/info/exclude`
            exclude: &'static str,
            /// Value of `core.ignoreCase` set in the repository, if any
            ignore_case: Option<bool>,
            /// Directory walked, relative to the root of the repository
            walk: &'static str,
            /// Version of git, major and minor, from which it behaves like this
            since_git: (u32, u32),
        }

        /// Case with the content of the `.gitignore` file of the root
        const fn gitignore(gitignore: &'static str) -> Case {
            Case {
                gitignore,
                nested: &[],
                exclude: "",
                ignore_case: None,
                walk: "",
                since_git: (0, 0),
            }
        }

        impl Case {
            const fn nested(self, nested: &'static [(&'static str, &'static str)]) -> Self {
                Self { nested, ..self }
            }

            const fn exclude(self, exclude: &'static str) -> Self {
                Self { exclude, ..self }
            }

            const fn ignore_case(self, ignore_case: bool) -> Self {
                Self {
                    ignore_case: Some(ignore_case),
                    ..self
                }
            }

            const fn walk(self, walk: &'static str) -> Self {
                Self { walk, ..self }
            }

            const fn since_git(self, major: u32, minor: u32) -> Self {
                Self {
                    since_git: (major, minor),
                    ..self
                }
            }
        }

        const CASES: &[Case] = &[
            // names at any level and paths relative to the `.gitignore` file
            gitignore("a.journal\n"),
            gitignore("*.journal\n"),
            gitignore("/a.journal\ndir/e.journal\n"),
            gitignore("dir/*/\n"),
            gitignore("?.j\n"),
            // directories
            gitignore("dir/\n"),
            gitignore("build\n.hidden/\n"),
            // any number of directories
            gitignore("**/dir\n"),
            gitignore("dir/**\n"),
            gitignore("dir/**/f.hledger\n"),
            gitignore("a**/h.journal\n"),
            // older versions matched `**` after other characters like `**/`
            gitignore("a**/*.journal\n").since_git(2, 52),
            // negations
            gitignore("*.journal\n!a.journal\n"),
            gitignore("*\n!*/\n!*.hledger\n"),
            gitignore("dir/\n!dir/e.journal\n"),
            // bracket expressions
            gitignore("[ab].journal\n"),
            gitignore("\\[ab].journal\n"),
            gitignore("[!a]*.journal\n"),
            gitignore("[a-c].*\n"),
            gitignore("[[:upper:]]*\n"),
            gitignore("[A]*\n"),
            gitignore("[a\n"),
            // escapes, spaces, comments and line endings
            gitignore("\\#hash.journal\n\\!bang.journal\n"),
            gitignore("x y.journal   \n"),
            gitignore("# a.journal\n\nb.hledger\n"),
            gitignore("a.journal\r\nc.j\r\n"),
            gitignore("\u{feff}a.journal\n"),
            // case insensitive patterns
            gitignore("upper.journal\n*.HLEDGER\n").ignore_case(true),
            gitignore("upper.journal\n*.HLEDGER\n").ignore_case(false),
            gitignore("[A]*\n[[:upper:]]*.j\n").ignore_case(true),
            // nested `.gitignore` files and `info/exclude`
            gitignore("*.journal\n").nested(&[("dir", "!e.journal\n")]),
            gitignore("").nested(&[("dir/sub", "/d.journal\ndeep/\n")]),
            gitignore("!b.hledger\n").exclude("*.hledger\n"),
            gitignore("").exclude("c.j\n"),
            // the rules of parent directories apply when walking subdirectories
            gitignore("sub/\n").walk("dir"),
            gitignore("*.hledger\n").walk("dir/sub"),
        ];

        fn is_journal(path: &str) -> bool {
            [".journal", ".hledger", ".j"]
                .iter()
                .any(|extension| path.ends_with(extension))
        }

        /// Journals that git doesn't ignore and journals that are not skipped
        /// walking the directory of a case, relative to the root of the repository
        fn not_ignored(case: &Case) -> (BTreeSet<String>, BTreeSet<String>) {
            let repository = super::tempdir();
            let root = repository.path();
            git(root, &["init", "-q"]);
            for journal in JOURNALS {
                let path = root.join(journal);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, "").unwrap();
            }
            std::fs::write(root.join(".gitignore"), case.gitignore).unwrap();
            for (dir, gitignore) in case.nested {
                std::fs::write(root.join(dir).join(".gitignore"), gitignore).unwrap();
            }
            std::fs::write(root.join(".git/info/exclude"), case.exclude).unwrap();
            if let Some(ignore_case) = case.ignore_case {
                git(
                    root,
                    &["config", "core.ignorecase", &ignore_case.to_string()],
                );
            }

            let walked_dir = root.join(case.walk);
            let git_journals = git(
                &walked_dir,
                &[
                    "ls-files",
                    "--others",
                    "--exclude-standard",
                    "--full-name",
                    "-z",
                ],
            )
            .split(|&byte| byte == 0)
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .filter(|path| is_journal(path))
            .collect();

            let mut files = Vec::new();
            let _ = gather_files_from_directory_and_subdirectories(
                &walked_dir,
                &mut files,
                SearchOptions { gitignore: true },
            );
            let journals = files
                .iter()
                .map(|(path, _)| {
                    let path = path.file().unwrap().strip_prefix(root).unwrap();
                    let components: Vec<_> = path
                        .components()
                        .map(|component| component.as_os_str().to_string_lossy())
                        .collect();
                    components.join("/")
                })
                .collect();
            (git_journals, journals)
        }

        #[test]
        fn gitignore_skips_like_git() {
            let Some(version) = git_version() else {
                return;
            };
            let (cases, newer_git_cases): (Vec<_>, Vec<_>) =
                CASES.iter().partition(|case| case.since_git <= version);
            if !newer_git_cases.is_empty() {
                let _ = writeln!(
                    std::io::stderr(),
                    "warning: skipping {} cases of .gitignore rules that need a newer version of git",
                    newer_git_cases.len()
                );
            }
            let differences: Vec<String> = cases
                .into_iter()
                .filter_map(|case| {
                    let (git_journals, journals) = not_ignored(case);
                    (git_journals != journals).then(|| {
                        format!(
                            "gitignore {:?}, nested {:?}, exclude {:?}, ignore case {:?}, walk {:?}\n  \
                             only git doesn't ignore: {:?}\n  only hledger-fmt doesn't skip: {:?}",
                            case.gitignore,
                            case.nested,
                            case.exclude,
                            case.ignore_case,
                            case.walk,
                            git_journals.difference(&journals).collect::<Vec<_>>(),
                            journals.difference(&git_journals).collect::<Vec<_>>(),
                        )
                    })
                })
                .collect();
            assert!(differences.is_empty(), "{}", differences.join("\n"));
        }
    }
}
