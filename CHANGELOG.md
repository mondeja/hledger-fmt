# CHANGELOG

## 2026-12-21 - [0.4.1]

### New features

- Add the `HLEDGER_FMT_END_OF_LINE` environment variable and the `--end-of-line`
  option, or `--eol`, to end the lines with `lf` or `crlf`, instead of like the
  first line of each journal (`auto`).
- Add the `--stdin-filename` option to pass the path of the journal of STDIN.
- Exit with a code for each issue, documented in the help.
- Add the `--entry-spacing` option to set the minimum number of spaces between
  entry columns.

### Bug fixes

- Align amounts by their decimal marks as hledger reads them, following the
  `decimal-mark`, `commodity` and `D` directives, also the ones of the journals
  that include them, and the `commodity` directives of included files.
- Print unified diffs, with 3 lines around the changes, which `git apply`
  applies, instead of all the lines of the journals.
- Keep together the amounts with spaces between their digits, like `1 000,25 EUR`,
  which hledger reads as digit group marks, instead of adding spaces inside them.
- Read the directive of the first line of journals that start with a byte
  order mark, which hledger ignores, keeping the mark.
- Enable the features that the `env`, `manpages` and `tracing` features need,
  so they build without the default features.
- Don't allow fewer than 2 spaces between entry columns, as hledger needs them
  between account names and amounts.
- Make the build fail, or exit with code 64 at runtime, when the configuration
  environment variables have invalid values, instead of ignoring them.
- Remove the `HLEDGER_FMT_GITIGNORE` environment variable. Pass `--no-gitignore`
  instead.

### Enhancements

- Don't depend on `similar` to print diffs, which was half the size of the
  binaries. Diffs are printed 6 times as fast using less than half the memory.
- Keep the CRLF line endings of journals, like the ones written on Windows,
  instead of changing them to LF. The lines end like the first one by default.

## 2026-12-20 - [0.4.0]

This release can affect how your transaction titles and its comments are formatted,
to be more aligned how hledger formats them. No big breaking changes are expected.

### New features

- Add the `gitignore` feature to skip the files and directories ignored by the
  `.gitignore` files of git repositories, and their `info/exclude` files.

### Changes

- Format transaction titles like hledger does, separating their date, status,
  code and description by one space and removing the spaces at their end.
  The spaces inside descriptions and the titles that don't start with a date,
  like the ones of periodic transactions, are kept.
- Keep the control characters of the journals in the diffs printed without
  colors, when STDERR doesn't support them, as in the ones printed with colors.
- Rename the `release-small` profile, to build binaries optimized for size, to
  `small`, so they are built with `cargo install hledger-fmt --profile small`.

### Enhancements

This release is faster and uses less memory. With a 23 MB journal, the CLI formats
about twice as fast using half the memory, checks it when it is already formatted
about 2.5 times as fast using a quarter of the memory, and prints the diff of a
change about 7 times as fast.

- Format journals while parsing them, block by block, instead of building the
  tree of the whole journal first.
- Walk directories about 3 times faster, taking the type of each entry from the
  directory listing instead of querying the file system.
- Write the formatted content to STDOUT as bytes, without converting it to a
  string first.
- Don't count the characters of transaction entries whose name and value are
  ASCII, taking their lengths instead.
- Print diffs about 2.5 times faster, writing their lines to STDERR through a
  single buffered stream instead of one write per line.
- Check already formatted journals from the CLI about 25% faster, comparing
  their formatted content with them in chunks while formatting them.

## 2026-12-19 - [0.3.10]

### Bug fixes

- Fix `#` inside transaction descriptions being treated as a comment.
- Fix `;` comments not followed by a space being kept in transaction titles.
- Fix single character entry values and names at the end of the line being
  dropped, like `5` in `expenses:food  5`.
- Fix tabs indenting entries being kept inside entry names.
- Don't treat a single tab between an entry name and its value as a
  separator, as hledger doesn't. Two or more spaces or tabs are needed.
- Don't add `end comment` to multiline comments that reach the end of the
  file, as it is optional for hledger.
- Fix empty lines inside multiline comments being duplicated before the
  comment on each format.
- Fix content after a third part of an entry value being dropped.
- Fix transactions being dropped, merged or reordered when a directive, a
  transaction or a multiline comment starts just after them without an empty
  line between.
- Fix carriage returns at the end of lines being kept when there were more
  than one or the content did not end with a newline.
- Fix entry value parts without numbers, like `EUR` in `a  EUR`, being joined
  to the previous text.
- Indent single line comments of tab indented transactions without entries
  instead of moving them out of the transaction.
- Fix trailing whitespace of entry values with unclosed quotes being removed
  one character on each format instead of at once.
- Fix pre-built binaries of release archives not being executable.

### Enhancements

- Optimize pre-built binaries and builds from source for speed instead of
  size. Pre-built binaries optimized for size and compressed with UPX are
  available with the `-small` suffix, and smaller builds from source with
  `cargo install hledger-fmt --profile release-small`.

## 2026-05-15 - [0.3.9]

### Bug fixes

- Fix transactions with status marks stripping the mark.
- Fix transactions with single letter account names stripping the account name.

## 2025-12-13 - [0.3.8]

### Bug fixes

- Fix directives with multiple spaces of internal separation being cut back.

## 2025-11-11 - [0.3.7]

### Bug fixes

- Parse directives correctly when the keyword is followed by tabs (e.g.
  `account\tAssets`) instead of being misclassified as transaction titles.
- Preserve posting prices when extra spaces appear before the third value.
- Avoid to allocate a lot of memory when parsing big files.

## 2025-10-30 - [0.3.6]

### Enhancements

- Cache character counts in data structures for improved formatting performance.
- Optimize hot paths in parser and formatter for better overall performance.
- Reduce memory footprint by 70.8% using smaller integer types.
- Improve directive recognition with tree-based matching.

## 2025-10-29 - [0.3.5]

### Bug fixes

- Fix slice index panic in transaction entry parsing when entry names contain
  special characters like closing parenthesis followed by spaces.
- Fix out-of-bounds access when parsing single-character whitespace lines.
- Fix off-by-one error in directive parsing that could cause unsafe memory
  access for the "commodity" directive.

### Enhancements

- Optimize hot paths with SIMD-friendly UTF-8 counting, memchr comment search,
  and pre-allocation.

## 2025-10-27 - [0.3.4]

### New features

- Add `format_journal_bytes` function to format hledger journal content
  from a byte slice and return the formatted content as a byte vector.
- Add functions `format_journal_with_options` and
  `format_journal_bytes_with_options` to format hledger journal content with
  custom formatting options.
- Expose `FormatJournalOptions` struct to allow users to customize
  formatting options when using `hledger-fmt` as a library.
- Add tracing feature to allow building with tracing support for better
  debugging.
- Add `--trace-file` CLI option to write tracing logs to a file.
- Allow to configure transaction entries column spacing of formatted results.
- Add `std` feature to allow building with `alloc` support.

### Enhancements

- Major performance improvements.

#### Bug fixes

- Fix incompatibility of `--exit-zero-on-changes` option when `diff` feature
  is disabled.

## 2025-10-21 - [0.3.3]

- Fix alignments formatting multiple currency formats.

## 2025-10-21 - [0.3.2]

### Bug fixes

- Fix formatting of transactions with multiple spaces before description.

## 2025-10-07 - [0.3.1]

### Bug fixes

- Fix formatting of unicode account names.
- Fix typo in error message.

## 2025-09-16 - [0.3.0]

### Breaking changes

- Stop exiting with code 0 when files are changed if `--no-diff` CLI option is
  passed. This means that you need to use `--exit-zero-on-changes` option
  explicitly to get this behavior. This **affects to VSCode's Custom Local
  Formatters** extension configuration, so check the new documentation if you're
  using hledger-fmt with it.

### New features

- Add `--exit-zero-on-changes` CLI option to exit with code 0 even when files
  are formatted.

## 2025-06-23 - [0.2.11]

### Enhancements

- Add `diff` feature to allow installing `hledger-fmt` without diff support,
  avoiding the installation of `similar` as dependency.
- Add `cli` feature to allow installing `hledger-fmt` without CLI support,
  avoiding the installation of `clap` as dependency.

### Bug fixes

- Fix error message when custom file passed to CLI is not found.

## 2025-06-21 - [0.2.10]

### Bug fixes

- Do not generate a syntax error parsing subdirectives.

## 2025-06-13 - [0.2.9]

### Bug fixes

- Fix substraction with overflow formatting some entry values
  with currencies with more than 3 characters.

## 2025-05-20 - [0.2.8]

### Bug fixes

- Fix core dump parsing transaction entry with only comment.

## 2025-05-19 - [0.2.7]

### Bug fixes

- Fix balance assertion with prices stripped from result.

## 2025-04-14 - [0.2.6]

### Enhancements

- Remove `walkdir` dependency.
- Add public API to use `hledger-fmt` as a library (see
  [docs.rs documentation](https://docs.rs/hledger-fmt)
  for more information).

## 2025-02-09 - [0.2.5]

### Enhancements

- Speed up parsing and formatting.
- Distribute Linux ARM64 binaries.

## 2025-01-20 - [0.2.4]

### Changes

- Add MSRV.
- Add `manpages` feature to build MAN pages (`clap_mangen` dependency
  not used by default).

## 2025-01-14 - [0.2.3]

### Changes

- Exit always with code 0 when `--no-diff` option is used.

## 2025-01-13 - [0.2.2]

### Bug fixes

- Fix substraction with overflow formatting some assertions.

## 2024-11-13 - [0.2.1]

### Bug fixes

- Set exitcode 2 when CLI detects possible changes for files.

## 2024-10-18 - [0.2.0]

### Breaking changes

- `--no-color` CLI flag has been removed. Use `NO_COLOR` environment variable
  instead.
- `-f` short CLI flag has been removed. Use `--fix` instead.

### New features

- Add `auto-color` compilation feature enabled by default to automatically
  detect if your terminal supports colors.

### Enhancements

- Reduce distributed binary sizes ~80%.
- Drop `clap-derive` dependency.
- Drop `colored` dependency.
- Generate man page at compile time.

## 2024-09-29 - [0.1.4]

### New features

- Allow to read from STDIN with `-` argument.
- Allow to print formatted content to STDOUT with `--no-diff` option.

### Changes

- Exit with code 0 when a file is formatted.

## 2024-09-28 - [0.1.3]

### Enhancements

- Provide standalone binaries for Windows X86_64 and Linux X86_64,
  MacOS X86_64 and MacOS ARM64.

## 2024-09-27 - [0.1.2]

### Bug fixes

- Exit code 1 when files formatted.

## 2024-09-27 - [0.1.1]

### Bug fixes

- Fixed bug reading files from CLI.

## 2024-09-27 - 0.1.0

First beta release

[0.4.1]: https://github.com/mondeja/hledger-fmt/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/mondeja/hledger-fmt/compare/v0.3.10...v0.4.0
[0.3.10]: https://github.com/mondeja/hledger-fmt/compare/v0.3.9...v0.3.10
[0.3.9]: https://github.com/mondeja/hledger-fmt/compare/v0.3.8...v0.3.9
[0.3.8]: https://github.com/mondeja/hledger-fmt/compare/v0.3.7...v0.3.8
[0.3.7]: https://github.com/mondeja/hledger-fmt/compare/v0.3.6...v0.3.7
[0.3.6]: https://github.com/mondeja/hledger-fmt/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/mondeja/hledger-fmt/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/mondeja/hledger-fmt/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/mondeja/hledger-fmt/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/mondeja/hledger-fmt/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/mondeja/hledger-fmt/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/mondeja/hledger-fmt/compare/v0.2.11...v0.3.0
[0.2.11]: https://github.com/mondeja/hledger-fmt/compare/v0.2.10...v0.2.11
[0.2.10]: https://github.com/mondeja/hledger-fmt/compare/v0.2.9...v0.2.10
[0.2.9]: https://github.com/mondeja/hledger-fmt/compare/v0.2.8...v0.2.9
[0.2.8]: https://github.com/mondeja/hledger-fmt/compare/v0.2.7...v0.2.8
[0.2.7]: https://github.com/mondeja/hledger-fmt/compare/v0.2.6...v0.2.7
[0.2.6]: https://github.com/mondeja/hledger-fmt/compare/v0.2.5...v0.2.6
[0.2.5]: https://github.com/mondeja/hledger-fmt/compare/v0.2.4...v0.2.5
[0.2.4]: https://github.com/mondeja/hledger-fmt/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/mondeja/hledger-fmt/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/mondeja/hledger-fmt/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/mondeja/hledger-fmt/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/mondeja/hledger-fmt/compare/v0.1.4...v0.2.0
[0.1.4]: https://github.com/mondeja/hledger-fmt/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/mondeja/hledger-fmt/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/mondeja/hledger-fmt/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/mondeja/hledger-fmt/compare/v0.1.0...v0.1.1
