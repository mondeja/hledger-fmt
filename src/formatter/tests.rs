use crate::formatter::{format_bytes, EndOfLine, FormatJournalOptions};

/// Add a newline to the end of the string if it doesn't have one.
///
/// The formatter adds a newline at the end if the provided content doesn't have one.
fn with_ending_newline(s: &str) -> String {
    if s.ends_with('\n') {
        s.to_string()
    } else {
        format!("{}\n", s)
    }
}

fn assert_raw_format(content: &str, expected: &str) {
    let buffer = format_bytes(content.as_bytes(), &FormatJournalOptions::default()).unwrap();
    let formatted = String::from_utf8_lossy(&buffer).to_string();
    assert_eq!(formatted, expected, "{}", {
        let mut lines = String::from("\n");
        crate::diff::diff_lines::<()>(expected.as_bytes(), formatted.as_bytes(), |change, line| {
            lines.push(change.sign() as char);
            lines.push(' ');
            lines.push_str(&String::from_utf8_lossy(line));
            if !lines.ends_with('\n') {
                lines.push('\n');
            }
            Ok(())
        })
        .unwrap();
        lines
    });
}

fn assert_format(content: &str, expected: &str) {
    assert_raw_format(content, &with_ending_newline(expected));
}

fn assert_noop_format(content: &str) {
    assert_format(content, &with_ending_newline(content));
}

/// Read a corpus file from the fuzz/corpus directory
fn read_corpus_file(filename: &str) -> String {
    let path = format!("fuzz/corpus/{}", filename);
    let content = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("Failed to read corpus file: {}", path));
    // Normalize CRLF to LF for cross-platform compatibility
    content.replace("\r\n", "\n")
}

#[test]
fn empty() {
    // empty content does not add a newline
    assert_raw_format("", "");
}

#[test]
fn single_line_comment_hash() {
    assert_noop_format("# comment");
}

#[test]
fn single_line_comment_semicolon() {
    assert_noop_format("; comment");
}

#[test]
fn indented_single_line_comment() {
    // must not be dedented
    assert_noop_format("  ; comment");
}

#[test]
fn commodities() {
    assert_noop_format(
        r#"
; Declare commodities/currencies and their decimal mark, digit grouping,
; number of decimal places..
commodity 10.000000000€  ; Euro
commodity 10.000000000$  ; Dollar
commodity 80.00Kg        ; weight in Kg
"#,
    );
}

#[test]
fn multiline_comment() {
    assert_noop_format("comment\nfoo\nbar\nend comment");
}

#[test]
fn empty_newlines_are_preserved() {
    assert_noop_format("\n\n\n\n");
}

#[test]
fn single_directive_with_comment() {
    // move comment to two spaces of separation
    assert_format("decimal-mark .      ; comment", "decimal-mark .  ; comment");
}

#[test]
fn directives_group_with_comments() {
    // align comments in group of directives
    assert_format(
        "account cash:foo:bar:baz     ; comment\ntag foo  ; comment",
        "account cash:foo:bar:baz  ; comment\ntag foo                   ; comment",
    );
}

#[test]
fn directive_group_with_trailing_comments() {
    // comments that are in the newline just after a directive group
    // are aligned with the directive group comments
    assert_format(
        r#"account cash:foo:bar:baz     ; comment
tag foo  ; comment
; trailing comment"#,
        r#"account cash:foo:bar:baz  ; comment
tag foo                   ; comment
                          ; trailing comment"#,
    );
}

#[test]
fn one_directive_compounds_a_directives_group() {
    // just one directive creates a directive group
    assert_format(
        r#"
tag foo      ; comment
; trailing comment"#,
        r#"
tag foo  ; comment
         ; trailing comment"#,
    );
}

#[test]
fn comment_before_directives_group() {
    // comments in lines just before directive groups are not aligned
    assert_format(
        r#"; comment
tag foo      ; comment
; trailing comment"#,
        r#"; comment
tag foo  ; comment
         ; trailing comment"#,
    );
}

#[test]
fn transaction_comment_with_title_comment() {
    // transaction titles and entry comments are aligned
    assert_noop_format(
        r#"
2021-01-01 title  ; comment
  account  10     ; entry comment
"#,
    )
}

#[test]
fn transaction_comments() {
    // even when there is no title, entry comments are aligned
    // with a possible title future comment
    assert_format(
        r#"
2023-05-25 trip to the supermarket
    expenses             $10.06   ; hello
    assets              $-1  ; hello
    assets              $-1000
"#,
        r#"
2023-05-25 trip to the supermarket
    expenses     $10.06             ; hello
    assets       $-1                ; hello
    assets    $-1000
"#,
    );
}

#[test]
fn transaction_comments_alignments() {
    // comments are aligned with the longest entry
    //
    // TODO: this extreme case is not handled by the current implementation
    assert_format(
        r#"
2023-05-25 trip to the supermarket  ; foo bar
    expenses             $10.06   ; hello
    assets              $-1  ; hello
    assets              $-100000000000,000000000    ; hello
"#,
        r#"
2023-05-25 trip to the supermarket  ; foo bar
    expenses             $10.06     ; hello
    assets               $-1        ; hello
    assets    $-100000000000,000000000  ; hello
"#,
    );
}

#[test]
fn transaction_single_line_comments() {
    // single line comments inside translations are aligned with the indentation
    assert_format(
        r#"
2021-01-01 title  ; comment
      ; Explain this translation
  account  10  ; entry comment
    ; Another comment"#,
        r#"
2021-01-01 title  ; comment
  ; Explain this translation
  account  10     ; entry comment
  ; Another comment
"#,
    );
}

#[test]
fn comment_before_transaction() {
    // comments before transactions are not aligned
    assert_format(
        r#"
; comment
2021-01-01 title  ; comment
  account  10  ; entry comment"#,
        r#"
; comment
2021-01-01 title  ; comment
  account  10     ; entry comment
"#,
    );
}

#[test]
fn first_entry_defines_indentation() {
    // The indentation of a transaction is defined by the indentation of the first entry
    assert_format(
        r#"
2023-05-25 trip to the supermarket
    expenses             $10.06   ; hello
      assets              $-1  ; hello
      assets              $-1000
"#,
        r#"
2023-05-25 trip to the supermarket
    expenses     $10.06             ; hello
    assets       $-1                ; hello
    assets    $-1000
"#,
    );
}

#[test]
fn periodic_transaction() {
    assert_format(
        r#"
~ monthly  set budget goals  ; <- Note, 2 spaces before the description.
    (expenses:rent)      $1000  ; <- Note, 2+ spaces before comment.
    (expenses:food)       $500
"#,
        r#"
~ monthly  set budget goals  ; <- Note, 2 spaces before the description.
    (expenses:rent)  $1000   ; <- Note, 2+ spaces before comment.
    (expenses:food)   $500
"#,
    );
}

#[test]
fn auto_posting_rule() {
    assert_format(
        r#"
= revenues:consulting  ; different transactions can have different indentation of entries.
    liabilities:tax:2024:us          *0.25  ; Add a tax liability & expense
    expenses:tax:2024:us            *-0.25  ; for 25% of the revenue.
"#,
        r#"
= revenues:consulting  ; different transactions can have different indentation of entries.
    liabilities:tax:2024:us   *0.25  ; Add a tax liability & expense
    expenses:tax:2024:us     *-0.25  ; for 25% of the revenue.
"#,
    );
}

#[test]
fn full_transaction_1() {
    assert_format(
        r#"
2024-01-01 opening balances         ; At the start, declare pre-existing balances this way.
    assets:savings          $10000  ; Account names can be anything. lower case is easy to type.
    assets:checking          $1000  ; assets, liabilities, equity, revenues, expenses are common.
    liabilities:credit card  $-500  ; liabilities, equity, revenues balances are usually negative.
    equity:start                    ; One amount can be left blank. $-10500 is inferred here.
                                    ; Some of these accounts we didn't declare above,
                                    ; so -s/--strict would complain.
"#,
        r#"
2024-01-01 opening balances  ; At the start, declare pre-existing balances this way.
    assets:savings           $10000  ; Account names can be anything. lower case is easy to type.
    assets:checking           $1000  ; assets, liabilities, equity, revenues, expenses are common.
    liabilities:credit card   $-500  ; liabilities, equity, revenues balances are usually negative.
    equity:start             ; One amount can be left blank. $-10500 is inferred here.
    ; Some of these accounts we didn't declare above,
    ; so -s/--strict would complain.
"#,
    );
}

#[test]
fn full_transaction_2() {
    assert_format(
        r#"2024-01-03 ! (12345) pay rent
    ; Additional transaction comment lines, indented.
    ; There can be a ! or * after the date meaning "pending" or "cleared".
    ; There can be a parenthesised (code) after the date/status.
                                    ; Amounts' sign shows direction of flow.
    assets:checking          $-500  ; Minus means removed from this account (credit).
    expenses:rent             $500  ; Plus means added to this account (debit).
"#,
        r#"2024-01-03 ! (12345) pay rent
    ; Additional transaction comment lines, indented.
    ; There can be a ! or * after the date meaning "pending" or "cleared".
    ; There can be a parenthesised (code) after the date/status.
    ; Amounts' sign shows direction of flow.
    assets:checking  $-500     ; Minus means removed from this account (credit).
    expenses:rent     $500     ; Plus means added to this account (debit).
"#,
    )
}

#[test]
fn transaction_with_payee_note() {
    assert_format(
        r#"
2024-01-02 Gringott's Bank | withdrawal  ; Description can be PAYEE | NOTE
    assets:bank:gold       -10 gold  ; foo
    assets:pouch            10 gold  ; bar
"#,
        r#"
2024-01-02 Gringott's Bank | withdrawal  ; Description can be PAYEE | NOTE
    assets:bank:gold  -10 gold           ; foo
    assets:pouch       10 gold           ; bar
"#,
    );
}

#[test]
fn transaction_with_shares() {
    assert_format(
        r#"
2024-01-15 buy some shares, in two lots                 ; Cost
    assets:investments:2024-01-15     2.0 AAAA @ $1.50  ; @  means per-unit cost
    assets:investments:2024-01-15-02  3.0 AAAA @@ $4    ; @@ means total cost
                      ; ^ Per-lot subaccounts are sometimes useful.
    assets:checking                 $-7
"#,
        r#"
2024-01-15 buy some shares, in two lots  ; Cost
    assets:investments:2024-01-15       2.0 AAAA  @   $1.50  ; @  means per-unit cost
    assets:investments:2024-01-15-02    3.0 AAAA  @@  $4     ; @@ means total cost
    ; ^ Per-lot subaccounts are sometimes useful.
    assets:checking                   $-7
"#,
    );
}

#[test]
fn transaction_without_postings() {
    assert_format(
        r#"
2024-02-01 note some event, or a transaction not yet fully entered, on this date
    ; Postings are not required.
; next comments are aligned with the first one
  ; foo
      ; bar
"#,
        r#"
2024-02-01 note some event, or a transaction not yet fully entered, on this date
    ; Postings are not required.
    ; next comments are aligned with the first one
    ; foo
    ; bar
"#,
    );
}

#[test]
fn date_formats_empty_transactions() {
    // example from the cheatsheet, transactions must be separated by a newline
    assert_format(
        r#"
; Some other date formats are allowed (but, consistent YYYY-MM-DD is useful).
2024.01.01
2024/1/1
2024-1-1
2024-01-1
2024-1-01
"#,
        r#"
; Some other date formats are allowed (but, consistent YYYY-MM-DD is useful).
2024.01.01

2024/1/1

2024-1-1

2024-01-1

2024-1-01"#,
    );
}

#[test]
fn separate_transactions() {
    // transactions must be separated by a newline
    assert_format(
        r#"
2015-10-16 bought food
  expenses:food  $10
  assets:cash
2015-10-17 bought tool
  expenses:food  $10
  assets:cash
"#,
        r#"
2015-10-16 bought food
  expenses:food  $10
  assets:cash

2015-10-17 bought tool
  expenses:food  $10
  assets:cash
"#,
    );
}

#[test]
fn balance_transaction() {
    // assert balance transactions are formatted aligning the equal sign
    assert_format(
        r#"
2024-01-15 assert some account balances on this date
    ; Balances can be asserted in any transaction, with =, for extra error checking.
    ; Assertion txns like this one can be made with hledger close --assert --show-costs
    ;
    assets:savings                    $0                   = $10000
    assets:checking                   $0                   =   $493
    assets:bank:gold                   0 gold              =    -10 gold
    assets:pouch                       0 gold              =      4 gold
    assets:pouch                       0 "Chocolate Frogs" =      3 "Chocolate Frogs"
    assets:investments:2024-01-15      0.0 AAAA            =      2.0 AAAA @  $1.50
    assets:investments:2024-01-15-02   0.0 AAAA            =      3.0 AAAA @@ $4
    liabilities:credit card           $0                   =  $-500
"#,
        r#"
2024-01-15 assert some account balances on this date
    ; Balances can be asserted in any transaction, with =, for extra error checking.
    ; Assertion txns like this one can be made with hledger close --assert --show-costs
    ;
    assets:savings                    $0                    =  $10000
    assets:checking                   $0                    =    $493
    assets:bank:gold                   0 gold               =     -10 gold
    assets:pouch                       0 gold               =       4 gold
    assets:pouch                       0 "Chocolate Frogs"  =       3 "Chocolate Frogs"
    assets:investments:2024-01-15      0.0 AAAA             =       2.0 AAAA             @   $1.50
    assets:investments:2024-01-15-02   0.0 AAAA             =       3.0 AAAA             @@  $4
    liabilities:credit card           $0                    =   $-500
"#,
    );
}

#[test]
fn complex_transaction() {
    assert_format(
        r#"
2024-01-15 hello  ; a comment
    assets:checking   10000,00€  @ 32543.000345€  ==*  $56424324€  ; posting
    assets:checking  10000€  @ 32543.000345€  ==*  $56424324€  ; comments
    expenses:food      $10.010000 @@  $33.3  = 56€   ; must be
    foo  50000000.0000000000€   @@ 65579€  == $78.7   ; aligned
"#,
        r#"
2024-01-15 hello  ; a comment
    assets:checking     10000,00€          @   32543.000345€  ==*  $56424324€   ; posting
    assets:checking     10000€             @   32543.000345€  ==*  $56424324€   ; comments
    expenses:food         $10.010000       @@    $33.3        =           56€   ; must be
    foo              50000000.0000000000€  @@  65579€         ==         $78.7  ; aligned
"#,
    );
}

// https://github.com/mondeja/hledger-fmt/issues/13
#[test]
fn issue_13() {
    assert_format(
        r#"
2022-01-01 SHELL OIL
    asset:checking           $-8.42 = $11373.17
    expense:transport:gas           $8.42
"#,
        r#"
2022-01-01 SHELL OIL
    asset:checking         $-8.42  =  $11373.17
    expense:transport:gas   $8.42
"#,
    );
}

#[test]
fn lots() {
    assert_format(
        r#"2024-01-15 foobar
    assets:investments:2024-01-15      0.0 AAAA            =      2.0 AAAA @  $1.50
    assets:investments:2024-01-15-02   0.0 AAAA            =      3.0 AAAA @@ $4
"#,
        r#"2024-01-15 foobar
    assets:investments:2024-01-15     0.0 AAAA  =  2.0 AAAA  @   $1.50
    assets:investments:2024-01-15-02  0.0 AAAA  =  3.0 AAAA  @@  $4
"#,
    );
}

// https://github.com/mondeja/hledger-fmt/issues/25
#[test]
fn issue_25() {
    assert_format(
        r#"1/1/1 * transaction
	; vacation  $2350 hawaii flight
"#,
        r#"1/1/1 * transaction
    ; vacation  $2350 hawaii flight
"#,
    );
}

// https://github.com/mondeja/hledger-fmt/issues/27
#[test]
fn issue_27() {
    assert_format(
        r#"2024-01-02 exchange imaginary currency
    income:cash    EUR -100 @@ USDT 120
    assets:cash    USDT 120
"#,
        r#"2024-01-02 exchange imaginary currency
    income:cash  EUR -100  @@  USDT 120
    assets:cash  USDT 120
"#,
    )
}

// https://github.com/mondeja/hledger-fmt/issues/78
#[test]
fn issue_78() {
    assert_format(
        r#"P   2025-01-01   HOUSE    100.341 USD
"#,
        r#"P 2025-01-01   HOUSE    100.341 USD
"#,
    );
}

// https://github.com/mondeja/hledger-fmt/issues/32
#[test]
fn unicode_in_entry_name() {
    assert_noop_format(
        r#"2025-09-23 * Zakupy
    a.ca      -106,98
    słodycze     6,99  ; one unicode char
    książki     77,77  ; two
    alkohol     22,22  ; none
"#,
    );
}

#[test]
fn subdirective() {
    assert_noop_format(
        r#"
commodity $
  note USD ; US Dollar
"#,
    );
}

#[test]
fn multiple_subdirectives_in_directives_group() {
    // Subdirective comments are not aligned. The rationale is that
    // currently, hledger ignores them.
    assert_format(
        r#"
account assets:bank:checking
  format subdirective  ; subdirective comments are not aligned
    ; this is a comment
tag foo
  hola;
  #another comment
account assets:bank:savings
  format subdirective  ; subdirective comments are not aligned
    ; this is another comment
tag foo
  hola;
"#,
        r#"
account assets:bank:checking
  format subdirective  ; subdirective comments are not aligned
                              ; this is a comment
tag foo
  hola;
                              #another comment
account assets:bank:savings
  format subdirective  ; subdirective comments are not aligned
                              ; this is another comment
tag foo
  hola;
"#,
    );
}

// https://github.com/mondeja/hledger-fmt/issues/40
#[test]
fn transaction_with_multi_spaced_description() {
    // the description is kept, separated from the date by one space
    assert_format(
        r#"2025-10-10  Description after two spaces
    assets:A   10 EUR
    assets:B  -10 EUR
"#,
        r#"2025-10-10 Description after two spaces
    assets:A   10 EUR
    assets:B  -10 EUR
"#,
    );
}

#[test]
fn transaction_with_multi_spaced_description_and_valid_comment() {
    assert_format(
        r#"2025-10-10               Description after multiple spaces; comment
    assets:A   10 EUR
    assets:B  -10 EUR
"#,
        r#"2025-10-10 Description after multiple spaces  ; comment
    assets:A   10 EUR
    assets:B  -10 EUR
"#,
    );

    assert_format(
        r#"2025-10-10        Description after multiple spaces ; comment
    assets:A   10 EUR
    assets:B  -10 EUR
"#,
        r#"2025-10-10 Description after multiple spaces  ; comment
    assets:A   10 EUR
    assets:B  -10 EUR
"#,
    );
}

#[test]
fn transaction_title_parts_separated_by_one_space() {
    // like hledger, the date, status, code and description are separated by
    // one space and the description is trimmed, keeping its inner spaces
    assert_format(
        "2025-10-01   * (123)   Description   with   inner   spaces\x20\x20\x20
    a  1
    b

2025-10-02=2025-10-03\t!\t(code)Payee | note
    a  1
    b

2025-10-03 *Status next to description
    a  1
    b

2025-10-04  *\x20\x20
    a  1
    b
",
        "2025-10-01 * (123) Description   with   inner   spaces
    a  1
    b

2025-10-02=2025-10-03 ! (code) Payee | note
    a  1
    b

2025-10-03 * Status next to description
    a  1
    b

2025-10-04 *
    a  1
    b
",
    );
}

#[test]
fn transaction_title_status_next_to_parenthesis() {
    // hledger only reads a code after whitespace, so a status followed by
    // `(` is followed by the description, and a space would make it a code
    assert_format(
        "2025-10-05  *(not a code) description
    a  1
    b
",
        "2025-10-05 *(not a code) description
    a  1
    b
",
    );
}

#[test]
fn transaction_title_code_without_closing_parenthesis() {
    // kept in the description, not to lose it
    assert_format(
        "2025-10-06    (unclosed code
    a  1
    b
",
        "2025-10-06 (unclosed code
    a  1
    b
",
    );
}

#[test]
fn transaction_title_not_starting_with_date() {
    // periodic transactions need two spaces between the period expression
    // and the description, so only their spaces at the end are removed, like
    // the ones of auto posting rules
    assert_format(
        "~ monthly  from 2025    rent\x20\x20\x20
    a  1
    b

=   expenses:food\x20\x20\x20
    a  *2
",
        "~ monthly  from 2025    rent
    a  1
    b

=   expenses:food
    a  *2
",
    );

    // a date followed by other character than ASCII whitespace is kept as is
    assert_noop_format(
        "2025-10-07\u{a0}  non-breaking   space
    a  1
    b
",
    );
}

#[test]
fn transaction_title_normalized_aligns_entry_comments() {
    // entry comments are aligned with the comment of the formatted title
    assert_format(
        "2025-10-08    long   title  ; title comment
    a  1  ; entry comment
    b
",
        "2025-10-08 long   title  ; title comment
    a  1                 ; entry comment
    b
",
    );
}

#[test]
fn entry_comments_aligned_after_long_titles_by_characters() {
    // `€` takes three bytes but one column, like the other characters
    assert_format(
        "2026-01-01 a long description for the title
    a  10 €  ; comment
    b
",
        "2026-01-01 a long description for the title
    a  10 €                                  ; comment
    b
",
    );
}

#[test]
fn amounts_with_spaces_as_digit_group_marks() {
    // hledger reads spaces between digits as digit group marks, so the
    // amounts are kept together
    assert_format(
        "2025-01-01 groups
    a  1 000,25 EUR
    b  -1 000 EUR
    c  1 000 000,50 EUR
    d  EUR 1 000,25
    e  10,50 EUR
    f

2025-01-02 cost and assertion
    a  2 000 USD @ 1 000,50 EUR = 2 000 USD
    b
",
        "2025-01-01 groups
    a      1 000,25 EUR
    b     -1 000 EUR
    c  1 000 000,50 EUR
    d  EUR 1 000,25
    e         10,50 EUR
    f

2025-01-02 cost and assertion
    a  2 000 USD  @  1 000,50 EUR  =  2 000 USD
    b
",
    );
}

#[test]
fn byte_order_mark_at_the_start() {
    // hledger ignores the byte order mark, so the directive of the first line
    // is read, but formatting keeps the mark
    assert_raw_format(
        "\u{feff}commodity   1,000. JPY

2025-01-01 x
    a  9,999 JPY
    b  100.50 EUR
    c
",
        "\u{feff}commodity 1,000. JPY

2025-01-01 x
    a  9,999 JPY
    b    100.50 EUR
    c
",
    );
    assert_raw_format("\u{feff}", "\u{feff}");
    assert_raw_format("\u{feff}\n", "\u{feff}\n");
    assert_raw_format(
        "\u{feff}; comment\n2025-01-01   x\n",
        "\u{feff}; comment\n2025-01-01 x\n",
    );
}

// https://github.com/mondeja/hledger-fmt/issues/79
#[test]
fn decimal_marks_declared_by_commodity_directives() {
    // hledger reads `9,999 JPY` as 9999, as the decimal mark of JPY is `.`
    assert_format(
        r#"commodity 1,000. JPY
commodity 1,000.00 PLN
commodity 1,000.00 EUR

2025-01-01 cash
    assets:cash:EUR  100.50 EUR
    assets:cash:JPY  9,999 JPY
    assets:cash:PLN  100.50 PLN
"#,
        r#"commodity 1,000. JPY
commodity 1,000.00 PLN
commodity 1,000.00 EUR

2025-01-01 cash
    assets:cash:EUR    100.50 EUR
    assets:cash:JPY  9,999 JPY
    assets:cash:PLN    100.50 PLN
"#,
    );
}

#[test]
fn decimal_marks_without_directives() {
    // like hledger, a period or a comma once is the decimal mark, even if
    // three digits follow it, wherever the commodity is, and repeated ones
    // are digit group marks, so the number is integer
    assert_format(
        r#"2025-01-01 cash
    assets:cash:EUR  100.50 EUR
    assets:cash:JPY  9,999 JPY
    assets:cash:USD  USD 9,999
    assets:bank:JPY  1,999,999 JPY
"#,
        r#"2025-01-01 cash
    assets:cash:EUR        100.50 EUR
    assets:cash:JPY          9,999 JPY
    assets:cash:USD      USD 9,999
    assets:bank:JPY  1,999,999 JPY
"#,
    );
}

#[test]
fn decimal_marks_declared_by_decimal_mark_and_default_commodity_directives() {
    assert_format(
        r#"decimal-mark .

2025-01-01 cash
    assets:cash:EUR  100.50 EUR
    assets:cash:JPY  9,999 JPY
"#,
        r#"decimal-mark .

2025-01-01 cash
    assets:cash:EUR    100.50 EUR
    assets:cash:JPY  9,999 JPY
"#,
    );

    // the decimal mark of the `D` directive is the one of the amounts
    // without commodity and of the rest when they have a separator once
    assert_format(
        r#"D 1.000,00 EUR

2025-01-01 cash
    assets:cash:EUR  100,50
    assets:cash:JPY  9.999 JPY
"#,
        r#"D 1.000,00 EUR

2025-01-01 cash
    assets:cash:EUR    100,50
    assets:cash:JPY  9.999 JPY
"#,
    );
}

#[test]
fn decimal_marks_declared_by_format_subdirectives() {
    assert_format(
        r#"commodity JPY
  format 1,000. JPY

2025-01-01 cash
    a  100.50 EUR
    b  9,999 JPY
"#,
        r#"commodity JPY
  format 1,000. JPY

2025-01-01 cash
    a    100.50 EUR
    b  9,999 JPY
"#,
    );
}

#[test]
fn decimal_marks_declared_after_amounts() {
    // like for hledger, the directives only apply to the amounts after them
    assert_format(
        r#"2025-01-01 before
    a  100.50 EUR
    b  9,999 JPY

commodity 1,000. JPY

2025-01-02 after
    a  100.50 EUR
    b  9,999 JPY
"#,
        r#"2025-01-01 before
    a  100.50 EUR
    b    9,999 JPY

commodity 1,000. JPY

2025-01-02 after
    a    100.50 EUR
    b  9,999 JPY
"#,
    );
}

#[test]
fn decimal_marks_declared_by_commodity_directives_with_comments() {
    assert_format(
        r#"commodity 1,000. JPY  ; yen

2025-01-01 cash
    a  100.50 EUR
    b  9,999 JPY
"#,
        r#"commodity 1,000. JPY  ; yen

2025-01-01 cash
    a    100.50 EUR
    b  9,999 JPY
"#,
    );
}

#[test]
fn decimal_marks_of_quoted_commodities_and_amounts_without_commodity() {
    assert_format(
        r#"commodity 1.000,00 "AB C"
commodity 1.000,00

2025-01-01 cash
    a  100,50 EUR
    b  9.999 "AB C"
    c  9.999
"#,
        r#"commodity 1.000,00 "AB C"
commodity 1.000,00

2025-01-01 cash
    a    100,50 EUR
    b  9.999 "AB C"
    c  9.999
"#,
    );
}

// https://github.com/mondeja/hledger-fmt/issues/32
#[test]
fn transaction_with_multiple_currency_formatting() {
    assert_noop_format(
        r#"2025-01-01 Example transaction
    assets:acc1  £10,000.00
    assets:acc2    1.000,00€
    assets:acc3    £1000,00
    assets:acc3    £1000€
    equity
"#,
    )
}

// https://github.com/mondeja/hledger-fmt/issues/32
#[test]
fn space_as_thousands_separator() {
    assert_noop_format(
        r#"2025-09-21 * Example transaction
    a.bankaccount       -2 049,44
    e.expanse              116,99
    e.someotherexpense  $1 018,99
    e.anotherexpense         1,99
    e.thirdexpense
"#,
    )
}

// https://github.com/mondeja/hledger-fmt/issues/87
#[test]
fn single_letter_account_names() {
    assert_noop_format(
        r"2026-01-01 Test
    A  $-1
    B   $1
",
    )
}

// https://github.com/mondeja/hledger-fmt/issues/83
#[test]
fn transactions_with_status() {
    assert_noop_format(
        r"2026-02-02 Gas
    * Liabilities:Current Liabilities:Credit Cards  USD -10.00
    ! Expenses:Auto & Transport:Gas & Fuel           USD 10.00
",
    )
}

// https://github.com/mondeja/hledger-fmt/issues/91
#[test]
fn hash_inside_transaction_title() {
    // '#' only starts a comment at the beginning of a line, so inside a
    // transaction title it is ordinary text
    assert_noop_format(
        r"2026-01-01 * TRAILING HASH#
    Expenses:a  £1.00
    Assets:b

2026-01-02 * SPACED HASH #35
    Expenses:a  £1.00
    Assets:b

2026-01-03 * MID#WORD
    Expenses:a  £1.00
    Assets:b

2026-01-04 * PAYEE# | NOTE#
    Expenses:a  £1.00
    Assets:b
",
    )
}

#[test]
fn hash_inside_directives() {
    // '#' only starts a comment at the beginning of a line, so inside a
    // directive it is ordinary text
    assert_noop_format(
        r#"account Assets:foo#bar
account Assets:Apt #4    ; comment with # inside
payee Apt #4
tag trip#1
include 2026#01.journal
commodity 1.000,00 "C#"
P 2026-01-01 "C#" $1.35
"#,
    );
}

#[test]
fn hash_note_after_directive_value() {
    // hledger ignores the rest of the line after the value of these
    // directives, so the note is kept as it was written
    let formatted = r#"P 2026-01-01 EUR $1.35 # ecb rate
P 2026-01-02 EUR $1.36             ; manual
D $1,000.00   # default
Y 2026 # year
decimal-mark . # mark
"#;
    assert_format(
        r#"P 2026-01-01 EUR $1.35 # ecb rate
P 2026-01-02 EUR $1.36 ; manual
D $1,000.00   # default
Y 2026 # year
decimal-mark . # mark
"#,
        formatted,
    );
    assert_noop_format(formatted);
}

#[test]
fn transaction_title_comment_without_spaces_around_semicolon() {
    // the ';' is never part of the title, even when no space follows it
    let expected = r"2026-01-01 * NO SPACE  ;comment
    Expenses:a  £1.00
    Assets:b

2026-01-02 * NO SPACE BEFORE  ; comment
    Expenses:a  £1.00
    Assets:b

2026-01-03 * TRAILING SEMICOLON  ;
    Expenses:a  £1.00
    Assets:b

2026-01-04 * SPACES BEFORE  ;comment
    Expenses:a  £1.00
    Assets:b
";
    assert_format(
        r"2026-01-01 * NO SPACE;comment
    Expenses:a  £1.00
    Assets:b

2026-01-02 * NO SPACE BEFORE; comment
    Expenses:a  £1.00
    Assets:b

2026-01-03 * TRAILING SEMICOLON;
    Expenses:a  £1.00
    Assets:b

2026-01-04 * SPACES BEFORE   ;comment
    Expenses:a  £1.00
    Assets:b
",
        expected,
    );
    // formatting is idempotent
    assert_noop_format(expected);
}

#[test]
fn single_character_entry_values_and_names() {
    // single character values and names at the end of the line were dropped
    assert_format(
        r"2026-01-01 groceries
    expenses:food  5
    assets:cash  -5

2026-01-02 single letter accounts
    a  1
    b
",
        r"2026-01-01 groceries
    expenses:food   5
    assets:cash    -5

2026-01-02 single letter accounts
    a  1
    b
",
    );
}

#[test]
fn tab_indented_and_tab_separated_entries() {
    // tabs can indent entries and, as hledger, two or more whitespaces
    // separate entry names from values, but a single tab doesn't
    assert_format(
        "2026-01-01 tab indented
\tassets:cash\t\t$10
\texpenses:food

2026-01-02 a single tab is not a separator
    a\t1
    b  1
",
        "2026-01-01 tab indented
    assets:cash    $10
    expenses:food

2026-01-02 a single tab is not a separator
    a\t1
    b    1
",
    );
}

#[test]
fn unexpected_content_after_third_entry_value_part() {
    // content after the third part of a value was dropped
    assert_format(
        r#"2026-01-01 extra separators
    a  1 A = 2 B @ 3 C = 4 D
    b  1 A @ 3 C @ 4 D
    c  1 A = 2 B @ 3 "C D" extra
"#,
        r#"2026-01-01 extra separators
    a  1 A  =  2 B  @  3 C = 4 D
    b  1 A  @  3 C  @  4 D
    c  1 A  =  2 B  @  3 "C D" extra
"#,
    );
}

#[test]
fn entry_value_parts_without_numbers() {
    // value parts without numbers were joined to the previous text
    assert_format(
        r#"2026-01-01 x
    a  EUR
    b  "Chocolate Frogs"
    c  1 A = B
    dd  10 EUR
"#,
        r#"2026-01-01 x
    a     EUR
    b     "Chocolate Frogs"
    c    1 A                 =  B
    dd  10 EUR
"#,
    );
    assert_noop_format(
        r#"2026-01-01 x
    a     EUR
    b     "Chocolate Frogs"
    c    1 A                 =  B
    dd  10 EUR
"#,
    );
}

#[test]
fn blocks_without_empty_lines_between_them() {
    // transactions were dropped or merged when directives or multiline
    // comments started just after them, and vice versa
    assert_noop_format(
        r"2024-01-01 buy
    assets:stock  10 AAPL  @  $150
    assets:cash
P 2024-01-02 AAPL $155
account foo
2026-01-01 x
    a  10
account bar
2026-01-02 y
    b  20
comment
foo
end comment
",
    );
}

#[test]
fn carriage_returns_at_the_end_of_lines() {
    // the lines end like the first one, without other carriage returns
    assert_raw_format(
        "2026-01-01 x\r\r\n    a  1\r\n    b\r\r",
        "2026-01-01 x\r\n    a  1\r\n    b\r\n",
    );
    assert_raw_format(
        "2026-01-01 x\n    a  1\r\n    b\r\r",
        "2026-01-01 x\n    a  1\n    b\n",
    );
}

#[test]
fn end_of_line_option() {
    let format = |content: &str, end_of_line| {
        let opts = FormatJournalOptions::default().with_end_of_line(end_of_line);
        String::from_utf8(format_bytes(content.as_bytes(), &opts).unwrap()).unwrap()
    };
    let lf = "2026-01-01 x\n    a   1\n    b\n";
    let crlf = "2026-01-01 x\r\n    a   1\r\n    b\r\n";
    let formatted_lf = "2026-01-01 x\n    a  1\n    b\n";
    let formatted_crlf = "2026-01-01 x\r\n    a  1\r\n    b\r\n";
    for content in [lf, crlf] {
        assert_eq!(format(content, EndOfLine::Lf), formatted_lf);
        assert_eq!(format(content, EndOfLine::Crlf), formatted_crlf);
    }
    assert_eq!(format(lf, EndOfLine::Auto), formatted_lf);
    assert_eq!(format(crlf, EndOfLine::Auto), formatted_crlf);
    assert_eq!(
        FormatJournalOptions::default().end_of_line(),
        EndOfLine::Auto
    );
}

#[test]
fn end_of_line_from_str() {
    assert_eq!("auto".parse(), Ok(EndOfLine::Auto));
    assert_eq!("lf".parse(), Ok(EndOfLine::Lf));
    assert_eq!("LF".parse(), Ok(EndOfLine::Lf));
    assert_eq!("CrLf".parse(), Ok(EndOfLine::Crlf));
    assert_eq!("cr".parse::<EndOfLine>(), Err(()));
    assert_eq!("".parse::<EndOfLine>(), Err(()));
}

#[test]
fn crlf_line_endings_are_kept() {
    // the multiline comments are kept as they are, with their line endings
    let content = concat!(
        "commodity   1,000.00 USD   ; dollar\r\n",
        "account assets\r\n",
        "\r\n",
        "; comment\r\n",
        "2026-01-01   x  ; title\r\n",
        "    a     $10  ; entry\r\n",
        "    ; comment\r\n",
        "    b\r\n",
        "   \r\n",
        "comment\r\n",
        "  first\r\n",
        "  second\n",
        "end comment\r\n",
        "2026-01-02 y\r\n",
        "    a  1 USD\r\n",
        "    b",
    );
    let expected = concat!(
        "commodity 1,000.00 USD  ; dollar\r\n",
        "account assets\r\n",
        "\r\n",
        "; comment\r\n",
        "2026-01-01 x  ; title\r\n",
        "    a  $10    ; entry\r\n",
        "    ; comment\r\n",
        "    b\r\n",
        "\r\n",
        "comment\r\n",
        "  first\r\n",
        "  second\n",
        "end comment\r\n",
        "2026-01-02 y\r\n",
        "    a  1 USD\r\n",
        "    b\r\n",
    );
    assert_raw_format(content, expected);
    // formatted, so formatting it doesn't change it
    assert_raw_format(expected, expected);
}

#[test]
fn multiline_comment_not_ended_at_end_of_file() {
    // `end comment` is optional at the end of the file, as in hledger
    assert_format("comment\nfoo", "comment\nfoo\n");
    assert_noop_format("comment\nfoo\n\nbar\n");
}

#[test]
fn empty_lines_inside_multiline_comment() {
    assert_noop_format(
        r"comment
first

second

end comment
",
    );
}

/// Bytes of the content that are not whitespace
fn non_whitespace(content: &[u8]) -> Vec<u8> {
    content
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect()
}

#[test]
fn entry_values_longer_than_u16_max_bytes() {
    // positions inside entry values were stored as u16, so values longer
    // than 65,535 bytes were cut inside characters and lost content
    let content = format!(
        "2026-01-01 x\n    a  1 {} = 2 B\n    b\n",
        "€".repeat(30_000)
    );
    let formatted = format_bytes(content.as_bytes(), &FormatJournalOptions::default()).unwrap();
    assert!(
        core::str::from_utf8(&formatted).is_ok(),
        "formatted content must be valid UTF-8"
    );
    assert!(non_whitespace(content.as_bytes()) == non_whitespace(&formatted));
}

#[test]
fn formatting_fuzz_corpus_is_idempotent_and_only_changes_whitespace() {
    let mut paths: Vec<_> = std::fs::read_dir("fuzz/corpus")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());

    let options = FormatJournalOptions::default();
    for path in paths {
        let file_name = path.file_name().unwrap().to_string_lossy().to_string();
        let content = read_corpus_file(&file_name);

        let first = format_bytes(content.as_bytes(), &options).unwrap();
        let second = format_bytes(&first, &options).unwrap();
        assert!(first == second, "formatting {file_name} is not idempotent");

        assert!(
            non_whitespace(content.as_bytes()) == non_whitespace(&first),
            "formatting {file_name} changes more than whitespace"
        );
    }
}

/// Formatting only if the content changes, which only the CLI does
#[cfg(feature = "cli")]
mod if_changed {
    use super::*;
    use crate::{formatter::format_bytes_if_changed, parser::DecimalMarks};

    /// Check that formatting a content only if it changes gives none when the
    /// formatted content is the same, or the same formatted content otherwise
    fn assert_format_if_changed(content: &[u8]) {
        let opts = FormatJournalOptions::default().with_estimated_length(content.len());
        let formatted = format_bytes(content, &opts).unwrap();
        let if_changed =
            format_bytes_if_changed(content, &opts, None, DecimalMarks::default()).unwrap();
        if formatted == content {
            assert!(
                if_changed.is_none(),
                "{:?}",
                String::from_utf8_lossy(content)
            );
        } else {
            assert!(
                if_changed.as_deref() == Some(&formatted[..]),
                "{:?}",
                String::from_utf8_lossy(content)
            );
        }
    }

    #[test]
    fn format_if_changed_like_format() {
        let mut paths: Vec<_> = std::fs::read_dir("fuzz/corpus")
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .collect();
        paths.sort();
        for path in paths {
            let content = read_corpus_file(&path.file_name().unwrap().to_string_lossy());
            assert_format_if_changed(content.as_bytes());
            let formatted =
                format_bytes(content.as_bytes(), &FormatJournalOptions::default()).unwrap();
            assert_format_if_changed(&formatted);
        }
    }

    #[test]
    fn format_if_changed_compares_in_chunks() {
        // contents of several compared chunks, with long lines to parse few
        let description = "food ".repeat(200).trim_end().to_string();
        let formatted_transaction =
            format!("2015-10-16 {description}\n  expenses:food  $10\n  assets\n\n");
        let transactions = 200;
        let formatted = formatted_transaction.repeat(transactions);
        assert!(formatted.len() > 4 * crate::formatter::COMPARED_CHUNK_LENGTH);
        assert!(format_bytes_if_changed(
            formatted.as_bytes(),
            &FormatJournalOptions::default(),
            None,
            DecimalMarks::default(),
        )
        .unwrap()
        .is_none());

        // changed at the start, in the middle and at the end
        let unformatted_transaction =
            format!("2015-10-16 {description}\n  expenses:food     $10\n  assets\n\n");
        for position in [0, transactions / 2, transactions - 1] {
            let content = format!(
                "{}{}{}",
                formatted_transaction.repeat(position),
                unformatted_transaction,
                formatted_transaction.repeat(transactions - position - 1)
            );
            assert_format_if_changed(content.as_bytes());
        }

        // the formatted content is longer, as it ends with a newline
        assert_format_if_changed(formatted.trim_end().as_bytes());
    }

    #[test]
    fn formatted_crlf_journals_are_unchanged() {
        assert!(format_bytes_if_changed(
            b"2026-01-01 x\r\n    a  $10\r\n    b\r\n",
            &FormatJournalOptions::default(),
            None,
            DecimalMarks::default(),
        )
        .unwrap()
        .is_none());
        assert_format_if_changed(b"2026-01-01   x\r\n    a     $10\r\n    b\r\n");
    }
}

// Real-world corpus file tests
// These tests verify that real-world journal files can be parsed and formatted correctly

#[test]
fn corpus_multicurrency_example() {
    let content = read_corpus_file("multicurrency.journal");

    let test_input = r#"2015-01-01 * Opening state 1
    Equity:Opening Balances                     -100.00 HRK
    Assets:Cash                                  100.00 HRK

2015-01-03 * Money exchange office
    Assets:Cash                                  -20 EUR @ 7.53 HRK
    Assets:Cash                                  150.60 HRK
"#;

    let expected = r#"2015-01-01 * Opening state 1
    Equity:Opening Balances  -100.00 HRK
    Assets:Cash               100.00 HRK

2015-01-03 * Money exchange office
    Assets:Cash  -20 EUR     @  7.53 HRK
    Assets:Cash  150.60 HRK
"#;

    assert_format(test_input, expected);

    let formatted = format_bytes(content.as_bytes(), &FormatJournalOptions::default());
    assert!(formatted.is_ok(), "Failed to parse multicurrency.journal");
}

#[test]
fn corpus_balance_assertions() {
    let content = read_corpus_file("uk-finances.journal");

    let test_input = r#"2016-01-01 opening balances
    assets:Lloyds:current                   £650.00 = £650.00
    assets:Lloyds:savings                      £500 = £500
    assets:house                           £1000.00 = £1000.00
    equity:opening/closing balances
"#;

    let expected = r#"2016-01-01 opening balances
    assets:Lloyds:current             £650.00  =   £650.00
    assets:Lloyds:savings             £500     =   £500
    assets:house                     £1000.00  =  £1000.00
    equity:opening/closing balances
"#;

    assert_format(test_input, expected);

    let formatted = format_bytes(content.as_bytes(), &FormatJournalOptions::default());
    assert!(formatted.is_ok(), "Failed to parse uk-finances.journal");
}

#[test]
fn corpus_transaction_codes() {
    let content = read_corpus_file("uk-finances.journal");

    let test_input = r#"2016-03-30 (BGC) EMPLOYER INC
    assets:Lloyds:current         £664.72 = £1314.72
    income:employer

2016-04-02 (FOREIGN CCY) HLEDGER
    assets:Lloyds:current             £-6 = £1208.72
    expenses:donations        $7.68 @@ £6
"#;

    let expected = r#"2016-03-30 (BGC) EMPLOYER INC
    assets:Lloyds:current  £664.72  =  £1314.72
    income:employer

2016-04-02 (FOREIGN CCY) HLEDGER
    assets:Lloyds:current  £-6     =   £1208.72
    expenses:donations      $7.68  @@     £6
"#;

    assert_format(test_input, expected);

    let formatted = format_bytes(content.as_bytes(), &FormatJournalOptions::default());
    assert!(formatted.is_ok(), "Failed to parse uk-finances.journal");
}

#[test]
fn corpus_stock_trading() {
    let content = read_corpus_file("stock-trading.journal");

    let test_input = r#"2023-01-05 Buy AAPL
    Asset:Stocks                                  5 AAPL @ 160 USD
    Asset:Bank

2023-01-15 Sold Y.AAPL  ; cost_method:fifo
    ; commodity:Y.AAPL, qtty:3.00, price:163.00
    Asset:Bank                           489.00 USD
    Asset:Stocks            -3.0 AAPL @ 160 USD  ; buy_date:2023-01-05, base_cur:USD
    Revenue:Capital Gain                  -9.00 USD
"#;

    let expected = r#"2023-01-05 Buy AAPL
    Asset:Stocks  5 AAPL  @  160 USD
    Asset:Bank

2023-01-15 Sold Y.AAPL  ; cost_method:fifo
    ; commodity:Y.AAPL, qtty:3.00, price:163.00
    Asset:Bank            489.00 USD
    Asset:Stocks           -3.0 AAPL  @  160 USD  ; buy_date:2023-01-05, base_cur:USD
    Revenue:Capital Gain   -9.00 USD
"#;

    assert_format(test_input, expected);

    let formatted = format_bytes(content.as_bytes(), &FormatJournalOptions::default());
    assert!(formatted.is_ok(), "Failed to parse stock-trading.journal");
}

#[test]
fn corpus_price_directives() {
    let content = read_corpus_file("stock-trading.journal");

    let test_input = r#"P 2023-01-06 "AAPL" 129.42239379882812 USD
P 2023-01-09 "AAPL" 129.9515838623047 USD
P 2023-01-10 "AAPL" 130.53070068359375 USD
"#;

    assert_noop_format(test_input);

    let formatted = format_bytes(content.as_bytes(), &FormatJournalOptions::default());
    assert!(formatted.is_ok(), "Failed to parse stock-trading.journal");
}

#[test]
fn corpus_commodity_with_format() {
    let content = read_corpus_file("multi-bank-currencies.journal");

    let test_input = r#"commodity ILS
  format ILS 9,999,999.00

commodity USD
  format USD 9,999,999.00
"#;

    assert_noop_format(test_input);

    let formatted = format_bytes(content.as_bytes(), &FormatJournalOptions::default());
    assert!(
        formatted.is_ok(),
        "Failed to parse multi-bank-currencies.journal"
    );
}

#[test]
fn corpus_virtual_postings() {
    let content = read_corpus_file("multi-bank-currencies.journal");

    let test_input = r#"2019/01/01 set initial assets balance
    (assets:banks:israel:boi:ils)    ILS 10,000.00
"#;

    let expected = r#"2019/01/01 set initial assets balance
    (assets:banks:israel:boi:ils)  ILS 10,000.00
"#;

    assert_format(test_input, expected);

    let uk_content = read_corpus_file("uk-finances.journal");
    let test_input2 = r#"2016-12-31 pension valuation
    assets:pension:aviva                   = £308.27
    virtual:unrealized pnl
"#;

    let expected2 = r#"2016-12-31 pension valuation
    assets:pension:aviva    = £308.27
    virtual:unrealized pnl
"#;

    assert_format(test_input2, expected2);

    let formatted1 = format_bytes(content.as_bytes(), &FormatJournalOptions::default());
    assert!(
        formatted1.is_ok(),
        "Failed to parse multi-bank-currencies.journal"
    );

    let formatted2 = format_bytes(uk_content.as_bytes(), &FormatJournalOptions::default());
    assert!(formatted2.is_ok(), "Failed to parse uk-finances.journal");
}

#[test]
fn corpus_include_directive() {
    let content = read_corpus_file("timelog.journal");
    assert_noop_format(content.trim_end());
}

#[test]
fn corpus_custom_directives() {
    let content = read_corpus_file("stock-trading.journal");

    let test_input = r#"#+hledger-lots avg_cost:false, check:true
#+hledger-lots no_desc:

#+args buy_aapl:bal desc:"Buy AAPL"
#+args aapl_cur:bal desc:"Buy AAPL" cur:{commodity}
"#;

    assert_noop_format(test_input);

    let formatted = format_bytes(content.as_bytes(), &FormatJournalOptions::default());
    assert!(formatted.is_ok(), "Failed to parse stock-trading.journal");
}

#[test]
fn entry_spacing_is_2_at_least() {
    // hledger needs two spaces between account names and amounts
    let content = "2015-10-16 food\n  expenses:food      $10 @ 2 EUR ; comment\n  assets\n";
    let format = |entry_spacing| {
        let options = FormatJournalOptions::default().with_entry_spacing(entry_spacing);
        String::from_utf8(format_bytes(content.as_bytes(), &options).unwrap()).unwrap()
    };
    let formatted = format(2);
    assert_eq!(
        formatted,
        "2015-10-16 food\n  expenses:food  $10  @  2 EUR  ; comment\n  assets\n"
    );
    for entry_spacing in [0, 1] {
        assert_eq!(format(entry_spacing), formatted, "{entry_spacing}");
    }
    assert_eq!(
        format(3),
        "2015-10-16 food\n  expenses:food   $10   @   2 EUR   ; comment\n  assets\n"
    );
}
