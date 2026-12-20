# hledger-fmt

[![Crates.io](https://img.shields.io/crates/v/hledger-fmt?logo=rust)](https://crates.io/crates/hledger-fmt)
[![docs.rs](https://img.shields.io/docsrs/hledger-fmt?logo=docs.rs)](https://docs.rs/hledger-fmt)
[![Tests](https://img.shields.io/github/actions/workflow/status/mondeja/hledger-fmt/ci.yml?label=tests&logo=github)](https://github.com/mondeja/hledger-fmt/actions)
[![License](https://img.shields.io/crates/l/hledger-fmt)](https://github.com/mondeja/hledger-fmt/blob/master/LICENSE)

An opinionated [hledger]'s journal files formatter.

See [how hledger-fmt formats files].

[how hledger-fmt formats files]: https://github.com/mondeja/hledger-fmt/blob/master/EXAMPLES.md

## Installation

[![Crates.io downloads](https://img.shields.io/crates/d/hledger-fmt?label=Crate%20downloads)](https://crates.io/crates/hledger-fmt)
![GitHub downloads](https://img.shields.io/github/downloads/mondeja/hledger-fmt/total?label=GitHub%20downloads)

### Standalone pre-built binaries

Download standalone pre-built binaries from [releases page].

Binaries are optimized for speed. Binaries suffixed with `-small` are
optimized for size and, except on MacOS, compressed with [UPX].

### Cargo binaries

Install from pre-built binaries using [cargo-binstall]:

```sh
cargo binstall hledger-fmt
```

### Build from source

Build from source using [cargo]:

```sh
cargo install hledger-fmt
```

To build a binary optimized for size:

```sh
cargo install hledger-fmt --profile small
```

### pre-commit

Use it with [pre-commit] by adding the hook to your _.pre-commit-config.yaml_:

```yaml
repos:
  - repo: https://github.com/mondeja/hledger-fmt
    rev: v0.4.1
    hooks:
      # id: hledger-fmt       # Use this id to format files in place
      - id: hledger-fmt-check # Use this id to check files without formatting
```

### VS Code

With hledger-fmt in your PATH, use the [Custom Local Formatters]
extension. Just install it and add the next configuration to your
_settings.json_:

```json
{
  "customLocalFormatters.formatters": [
    {
      "command": "hledger-fmt --stdin-filename \"${file}\" --no-diff --exit-zero-on-changes",
      "languages": ["hledger"]
    }
  ]
}
```

To format on save:

```json
{
  "editor.formatOnSave": true
}
```

### Zed

With hledger-fmt in your PATH, add the next configuration to your
_settings.json_:

```json
{
  "languages": {
    "Ledger": {
      "formatter": {
        "external": {
          "command": "hledger-fmt",
          "arguments": [
            "--stdin-filename",
            "{buffer_path}",
            "--no-diff",
            "--exit-zero-on-changes"
          ]
        }
      }
    }
  }
}
```

To format on save:

```json
{
  "format_on_save": "on"
}
```

### Library

You can use `hledger-fmt` as a standalone library in your Rust projects. Add the
following to your _Cargo.toml_:

```toml
[dependencies]
hledger-fmt = { version = "0.4", default-features = false, features = ["std"] }
```

## Usage

### CLI

When you don't pass files to format, it reads all the files with
the extensions `.journal`, `.hledger` and `.j` in the current directory
and its subdirectories.

```sh
hledger-fmt [OPTIONS] [FILES]...
```

To fix them in place, use the `--fix` option:

> [!WARNING]\
> This is a potentially destructive operation. Make sure to make a backup
> of your files before running this command for the first time.

```sh
hledger-fmt --fix [FILES]...
```

<details>
  <summary>hledger-fmt --help</summary>

<!-- markdownlint-disable line-length -->

```text
An opinionated hledger's journal files formatter.

Usage: hledger-fmt [OPTIONS] [FILES]...

Arguments:
  [FILES]...
          Paths of files to format. To read from STDIN pass '-'.

          If not defined, hledger-fmt will search for hledger files in the current directory and its subdirectories (those that have the extensions '.journal', '.hledger' or '.j'). If the paths passed are directories, hledger-fmt will search for hledger files in those directories and their subdirectories.

Options:
      --fix
          Fix the files in place. WARNING: this is a potentially destructive operation, make sure to make a backup of your files or print the diff first. If not passed, hledger-fmt will print the diff between the original and the formatted file.

      --stdin-filename <PATH>
          Path of the journal read from STDIN, which is read without passing '-'. The paths of its 'include' directives are relative to its directory, instead of to the current directory, and errors and diffs show it.

      --entry-spacing <SPACES>
          Minimum number of spaces between entry columns, 2 at least, as hledger needs 2 between account names and amounts. Takes precedence over the environment variable HLEDGER_FMT_ENTRY_SPACING.

      --end-of-line <EOL>
          Line endings of the formatted journals: like their first line ('auto'), 'lf' or 'crlf'. Takes precedence over the environment variable HLEDGER_FMT_END_OF_LINE.

          [alias: --eol]
          [possible values: auto, lf, crlf]

      --no-diff
          Don't print diff between original and formatted files, but formatted content instead.

      --exit-zero-on-changes
          Don't add the code 2 to the exit code when formatting changes some journals.

  -h, --help
          Print help.

  -V, --version
          Print version.

Exit codes:
  0   The journals are formatted already, or formatting changes them and
      '--exit-zero-on-changes' is passed.
  1   Some journals have syntax errors, so they can't be formatted.
  2   Formatting changes some journals. With '--fix', they are written
      formatted, but the code is still 2, unless '--exit-zero-on-changes' is
      passed.
  4   '--fix' can't write some formatted journals.
  64  The arguments are wrong, like an unknown option or '-' with files, or the
      values of the environment variables.
  66  The paths passed don't exist or can't be read, or no journals are found.

The codes 1, 2 and 4 are added when several of these issues happen, like 3
when some journals have syntax errors and formatting changes others, or 6
when '--fix' can't write some journals that formatting changes. The codes 64
and 66 stop hledger-fmt before formatting, so they are not added to others.

To disable colors in the output, set the environment variable NO_COLOR.
```

<!-- markdownlint-enable line-length -->

</details>

### Library

```rust
use hledger_fmt::{format_journal, format_journal_bytes};

fn main() {
    let journal = r#"
2024-01-01 * "Sample transaction"
    Assets:Cash  $100
    Expenses:Food  $100
"#;
    match format_journal(journal) {
        Ok(formatted) => println!("{formatted}"),
        Err(e) => eprintln!("Error formatting journal: {e}"),
    }

    match format_journal_bytes(journal.as_bytes()) {
        Ok(formatted_bytes) => println!("{}", String::from_utf8_lossy(&formatted_bytes)),
        Err(e) => eprintln!("Error formatting journal: {e}"),
    }
}
```

### Features

- **`std`**: (enabled) Build with the standard library.
  Disable it to build with `no_std` + `alloc` support.
- **`cli`** (enabled): Build the CLI binary tool.
- **`diff`** (enabled): Show the changes made to the files as unified diffs,
  which `git apply` applies. Adds the `--no-diff` option to disable it.
- **`color`** (enabled): Build with terminal color support.
- **`auto-color`** (enabled): Detects if your terminal supports colors.
- **`gitignore`**: Skip the files and directories ignored by git
  (see [Following `.gitignore` files](#following-gitignore-files)).
  Adds the `--no-gitignore` option to disable it.
- **`env`**: Read configuration from environment variables at run time.
- **`tracing`**: Build with tracing support.
  Adds the CLI argument `--trace-file` to write tracing logs to a file.

### Configuration

<!-- markdownlint-disable line-length -->

| Environment variable        | Default value |                         Description                         |
| --------------------------- | :-----------: | :---------------------------------------------------------: |
| `HLEDGER_FMT_ENTRY_SPACING` |      `2`      |       Minimum number of spaces between entry columns.       |
| `HLEDGER_FMT_END_OF_LINE`   |    `auto`     | Line endings: like the first line (`auto`), `lf` or `crlf`. |

<!-- markdownlint-enable line-length -->

By default, environment variables are read at compile time only. Enabling the `env`
feature adds support for reading them at runtime. Invalid values make the build
fail, or exit with code 64 when they are read at runtime.

### Following `.gitignore` files

```sh
cargo install hledger-fmt --features gitignore
```

hledger-fmt skips the files and directories that git ignores when it searches
for journals in directories inside git repositories:

- It follows the patterns of the `.gitignore` files of each directory and its
  parent directories, up to the root of the repository, and of the
  `.git/info/exclude` file, with the rules of git: the patterns of deeper
  `.gitignore` files take precedence and, in each file, the last one that
  matches a path decides if it is ignored.
- Patterns are case insensitive if `core.ignoreCase` is enabled in the
  configuration of the repository, which git enables in repositories created
  in file systems that are not case sensitive, like the default ones of macOS
  and Windows.
- It doesn't search inside `.git` directories.
- Outside git repositories, `.gitignore` files are not followed. Inside
  repositories nested in others, only their own patterns are followed.
- Files passed explicitly are always formatted. The directories passed, or the
  current directory when no files are passed, are searched even if ignored.

Pass the `--no-gitignore` option to not skip them.

<details>
  <summary>Differences with git</summary>

- Files tracked by git are skipped if ignored.
- `core.ignoreCase` is only read from the configuration of the repository.
- Global ignore files, like the one set by `core.excludesFile`, are not read.

</details>

[cargo-binstall]: https://github.com/cargo-bins/cargo-binstall
[hledger]: https://hledger.org
[cargo]: https://doc.rust-lang.org/cargo/
[releases page]: https://github.com/mondeja/hledger-fmt/releases
[UPX]: https://upx.github.io
[pre-commit]: https://pre-commit.com
[Custom Local Formatters]: https://marketplace.visualstudio.com/items?itemName=jkillian.custom-local-formatters
