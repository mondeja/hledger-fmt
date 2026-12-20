<!-- markdownlint-disable MD013 MD040 -->

# Architecture Overview

`hledger-fmt` follows a deliberately slim architecture: a thin CLI feeds a
library that parses the journal line by line and formats each block
(transaction, group of directives, comment...) as soon as the parser completes
it, without building the tree of the whole journal. The implementation prefers
borrowed byte-slices (`&[u8]`) to avoid copying, caches character counts so the
formatter can align output without walking strings repeatedly, and reuses the
same vectors for every block, so formatting barely allocates memory besides the
output buffer.

```
CLI (src/main.rs → src/cli/mod.rs)
    └─ Library API (src/lib.rs)
         └─ Formatter (src/formatter/mod.rs): format_bytes
               └─ Parser (src/parser/mod.rs): parse_into(bytes, sink)
                     └─ JournalSink → FormatterSink writes each completed
                        block into the output buffer
```

## Parser

Entry point: `parse_into(bytes: &[u8], sink: &mut impl JournalSink) -> Result<(), SyntaxError>`.

The parser passes the nodes of the journal, in order, to a `JournalSink` as
soon as it completes each of them:

| Sink method           | Node                                                                              | Description                                                      |
| --------------------- | --------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| `empty_line`          | —                                                                                 | blank line (including whitespace-only lines)                     |
| `single_line_comment` | `IndentedComment`                                                                 | top-level comment line (`# foo`, `; foo`)                        |
| `multiline_comment`   | content, `ended`                                                                  | `comment … end comment` block (`end comment` is optional at EOF) |
| `directives_group`    | `DirectiveNode` list, `max_name_content_len`                                      | consecutive directives                                           |
| `transaction`         | `TransactionTitle`, title comment, `TransactionNode` list, entries indent, widths | full postings block                                              |

The vectors of directives and transaction entries are lent to the sink, which
can read them or take them. The parser empties them afterwards and reuses them
for the next block.

Supporting nodes:

- `DirectiveNode`
  - `Directive` – name/content/comment + cached UTF-8 counts
  - `Subdirective` – e.g. `subdirective foo`
  - `SingleLineComment`
- `TransactionNode`
  - `TransactionEntry` – stored inline (not boxed):
    - `name` and its cached character count
    - `amounts: [EntryAmount; 3]` – the amount, its cost and/or a balance
      assertion, each split in the parts before and after its decimals
    - `separators: [ByteStr; 2]` – separators between amounts (`@`, `=`...)
    - `amounts_chars_counts` – cached character counts of each amount part,
      kept together to avoid padding inside the amounts
    - optional comment
  - `SingleLineComment`
- `EntryWidths` – maximum widths of the entry names, amount parts and
  separators of a transaction, widened as entries are parsed, used to align
  them.

All counts are stored as `u16` because the formatter only needs widths up to a
few thousand characters.

### Temporary Parser State

`ParserTempData` is a mutable scratchpad holding:

- The reusable vectors of the pending group of directives or transaction
- Byte indices for the transaction title and multi-line comments
- The `EntryWidths` of the pending transaction
- The `DecimalMarks` declared by the directives read

The parser never allocates new strings; it only stores ranges into the original
byte buffer, except for the commodities declared by included files, which are
copied.

### Pipeline

1. Walk the input line by line using `memchr` to find `\n`. Carriage returns at
   the end of lines are part of the line ending (CRLF) or whitespace.
2. Classify each line:
   - inside a `comment` block ⇒ content of the block until `end comment`
   - blank / whitespace-only ⇒ empty line
   - indented ⇒ transaction entry, or comment / subdirective outside
     transactions
   - `#` / `;` ⇒ single line comment
   - directive keyword (`maybe_start_with_directive`) ⇒ `parse_directive`
   - `comment` ⇒ starts a multi-line comment block
   - otherwise ⇒ transaction title
3. A group of directives or a transaction ends at a blank line, at a
   non-indented line that starts another block (directive, transaction or
   comment block) or at the end of the file, and is passed to the sink.
4. `split_transaction_title` splits a title like hledger reads it: the date
   and secondary date, an optional status mark, an optional code in
   parentheses after whitespace, and the description. Titles that don't start
   with a date followed by whitespace, like the ones of periodic transactions,
   are kept as they are.
5. `parse_transaction_entry` splits an entry line into its indentation (a tab
   counts as 4 columns), name, value and comment. As in hledger, the name ends
   at two or more consecutive spaces or tabs; a single tab is not a separator.
6. `parse_entry_value` splits the value into up to three amounts and two
   separators with a phase machine (commodity before, number, commodity after,
   separator). The third amount takes the rest of the value, so unexpected
   content is never lost. `split_amount_by_decimal_mark` (`src/parser/amount.rs`)
   splits each amount by its decimal mark, known like hledger knows it: the
   one declared by the `decimal-mark`, `commodity` and `D` directives read
   before, including the `commodity` directives of the files included before
   when the sink reads them and the directives inherited from the journals
   that include it, or otherwise inferred from the separators of the number.

Error handling is incremental: the parser reports the first syntax issue with
line/column metadata (`errors::SyntaxError`), and the partially formatted
output is discarded.

## Formatter

`format_bytes(content, opts) -> Result<Vec<u8>, SyntaxError>`:

1. Pre-allocate the output buffer with the length of the input.
2. Run `parse_into` with a `FormatterSink`, which writes each block as soon as
   the parser completes it:
   - `format_single_line_comment` / `format_multiline_comment` render comments
     with their stored indent and prefix.
   - `format_directives_group` computes padding using cached character counts
     and `max_name_content_len`.
   - `format_transaction` writes the parts of the title separated by one
     space, like hledger, and aligns postings with the `EntryWidths` of the
     transaction; `extend_entry` writes each amount part aligned by its
     decimals, and the comments are aligned after the widest last amount.
3. `push_spaces` writes padding with `Vec::resize`.
4. `push_newline` ends the lines with LF or CRLF, depending on the
   `EndOfLine` of the options, set by the `HLEDGER_FMT_END_OF_LINE`
   environment variable or the `--end-of-line` option of the CLI: by default
   (`Auto`), like the first line of the journal (`ends_lines_with_crlf`). The
   content of multiline comments is kept as it is, with its line endings.

The CLI uses `format_bytes_if_changed` instead, which returns nothing when the
formatted content is the same as the content. While they are the same, the
`FormatterSink` compares the formatted content with the content in chunks of
32 KiB and discards it, so formatted journals are checked without allocating
their formatted content. At the first difference, the buffer gets the content
compared until then and keeps the rest of the formatted content.

Because the parser provided character counts (UTF-8 aware), the formatter never
re-scans slices to compute display widths.

## Supporting Components

- **CLI (`src/cli/mod.rs`, run by `src/main.rs`)** – wraps the library,
  handles input discovery (walking directories with the entry types of the
  directory listing), diffing, writing the formatted output as bytes and exit
  codes.
- **Configuration (`src/config.rs`)** – the `env_config!` macro of
  `src/lib.rs` reads the configuration environment variables,
  `HLEDGER_FMT_ENTRY_SPACING` and `HLEDGER_FMT_END_OF_LINE`, at compile time
  and, with the `env` feature, at run time, which takes precedence.
  `src/config.rs` checks their values: the build script includes it to make
  the build fail with invalid values, and the CLI uses it to exit with code 64
  when they are read at run time, unless the `--entry-spacing` and
  `--end-of-line` options replace them. The library uses 2 spaces between
  entry columns at least, as hledger needs them between account names and
  amounts.
- **Diffs (`src/diff.rs`, `diff` feature)** – as formatting only changes
  whitespace and keeps the lines that are not blank in the same order, the
  lines of a journal and its formatted content are aligned in one pass,
  pairing in order the lines that are not blank and the blank lines between
  them, instead of searching for the shortest diff. The consecutive changes
  are visited as their deleted lines before their inserted lines. In the same
  pass, the changes are grouped with up to 3 equal lines around them in the
  hunks of the unified diffs that the CLI prints. Each hunk keeps the ranges
  of bytes of its changes, to print its lines when it ends without aligning
  them again.
- **Included files (`src/cli/include.rs`)** – when the parser reads an
  `include` directive, the sink of the CLI finds the included files like
  hledger 2.0 does: relative to the directory of the including file, expanding
  `~`, skipping files of other formats by their prefix or extension and the
  files that would include themselves, and matching glob patterns like the
  Glob library of hledger (`*`, `?`, bracket expressions, `<m-n>` number
  ranges and `**`, with its rules for names that start with a period), sorted
  by path. Each one is parsed once per run, with a sink that only keeps the
  decimal marks declared by its `commodity` directives and by the files that
  it includes, which don't depend on the journal that includes it. After a
  cycle, where hledger fails, included files are not read, instead of reading
  the files of the cycle in all their orders.
  Before formatting more than one journal, the CLI reads the ones that
  include others and are not included by the others, like hledger, to know
  the decimal marks that the included files inherit from the first journal
  that includes them, which the parser declares before formatting them.
  The library functions don't read included files, as they don't know the
  path of the journal.
- **Gitignore rules (`src/cli/gitignore.rs`, `gitignore` feature)** – while
  walking directories inside git repositories, skips the entries ignored by
  the `.gitignore` files from the root of the repository to each directory and
  by `info/exclude`, with the precedence of git. Patterns are compiled into
  segments between slashes (`**` or globs of bytes, `?`, `*` and bracket
  expressions), matched against the components of the paths,
  case insensitively if `core.ignoreCase` is enabled in the configuration of
  the repository.
  Without the feature the walk has no code nor data about it.
- **Library facade (`src/lib.rs`)** – exposes `format_journal`,
  `format_journal_with_options`, `format_journal_bytes` and
  `format_journal_bytes_with_options`. The functions returning a `String` don't
  validate the formatted bytes as UTF-8 again in release builds, as the
  formatter only writes slices of the valid UTF-8 input cut next to ASCII bytes
  and ASCII bytes.
- **`bench` feature** – exposes `parse_journal_bytes`, which parses with a sink
  that discards the nodes, to benchmark the parser alone.
- **Tests**
  - Unit tests live alongside parser/formatter logic. In the parser tests,
    `parse_content` collects the nodes into a `JournalFile`
    (`Vec<JournalCstNode>`). The formatter tests format while parsing, with
    `format_bytes`, like the library and the CLI.
  - `formatting_fuzz_corpus_is_idempotent_and_only_changes_whitespace` checks
    that formatting the files of `fuzz/corpus` is idempotent and only changes
    whitespace.
  - CLI tests in `src/cli/tests.rs`, and documentation tests in the `tests/`
    crate.
- **Fuzzing (`fuzz/`)** – `fuzz_parse`, `fuzz_format`, `fuzz_roundtrip` and
  `fuzz_invariants`, which checks that formatting is idempotent and only
  changes whitespace.

## Implementation Notes

- The nodes borrow from the original buffer, so the input must outlive them.
  Reusing the vectors of each block keeps formatting allocation-free aside from
  the output buffer and the growth of those vectors.
- Unsafe code is confined to hot paths where the invariants are guaranteed:
  `get_unchecked` in line splitting and directive keyword matching, and
  `String::from_utf8_unchecked` for the formatted output of `&str` inputs.
- Character counts rely on `ByteStr::chars_count` (SIMD-friendly) to remain
  locale-agnostic.
- Formatting alignment assumes monospace output; cached counts handle multi-byte
  UTF-8 but not East Asian width—sufficient for the current CLI use case.
