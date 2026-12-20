# Contributing

## Running tests

```sh
cargo build && cargo test
```

With the default features, the tests also check the help of the CLI in the
README, and update it when it is outdated.

To also run the tests of all the features, like in CI:

```sh
cargo build --all-features && cargo test --all-features
```

The tests of the `gitignore` feature compare the files that it skips with the
ones that git ignores, so they need git. Without it they are skipped with a
warning, except in CI (when the `CI` environment variable is set), where they
fail.

## Running benchmarks

```sh
cargo bench --features bench
```

## Profiling

See [PROFILING.md](PROFILING.md) for detailed profiling instructions.

Quick start:

```sh
export HLEDGER_FMT_BENCH_FILES="basic.journal"

# Profile the combined parse+format operation
./scripts/profile.sh roundtrip

# Profile just parsing
./scripts/profile.sh parse
```

Formatting happens while parsing, so it is profiled as part of the combined
operation.

This generates flamegraphs showing where CPU time is spent.

## Fuzzy testing

This project uses `cargo-fuzz` for fuzzy testing. Fuzzing requires nightly Rust.

### Installing cargo-fuzz

```sh
rustup install nightly
cargo install cargo-fuzz
```

### Running fuzz tests

Run a specific fuzz target:

```sh
# Fuzz the parser
cargo +nightly fuzz run fuzz_parse

# Fuzz the formatter
cargo +nightly fuzz run fuzz_format

# Fuzz the roundtrip (parse -> format -> parse)
cargo +nightly fuzz run fuzz_roundtrip

# Fuzz the formatting invariants (idempotence, only whitespace changes)
cargo +nightly fuzz run fuzz_invariants
```

Run with a time limit:

```sh
cargo +nightly fuzz run fuzz_parse -- -max_total_time=60
```

### Reproducing crashes

If a fuzz target finds a crash, reproduce it with:

```sh
cargo +nightly fuzz run fuzz_parse fuzz/artifacts/fuzz_parse/crash-<hash>
```

Or run it directly with the CLI:

```sh
cargo run -- fuzz/artifacts/fuzz_parse/crash-<hash>
```

### Coverage

Generate coverage information:

```sh
cargo +nightly fuzz coverage fuzz_parse
```

View coverage:

```sh
cargo +nightly fuzz coverage fuzz_parse --html
```

## Debugging with tracing

```sh
echo ' ; comment' | cargo run --features tracing -- -
```

```sh
echo ' ; comment' | cargo run --features tracing -- - --trace-file trace.log
```
