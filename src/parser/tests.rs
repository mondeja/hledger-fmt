use crate::parser::{errors::*, *};

fn assert_journal(content: &str, expected: Vec<JournalCstNode>) {
    let journal = parse_content(content.as_bytes());
    assert_eq!(journal, Ok(expected));
}

fn assert_journal_err(content: &str, expected: SyntaxError) {
    let journal = parse_content(content.as_bytes());
    assert_eq!(journal, Err(expected));
}

#[test]
fn single_line_comment_hash() {
    assert_journal(
        "# comment",
        vec![JournalCstNode::SingleLineComment(IndentedComment {
            content: " comment".into(),
            prefix: CommentPrefix::Hash,
            indent: 0,
        })],
    );
}

#[test]
fn single_line_comment_semicolon() {
    assert_journal(
        "; comment",
        vec![JournalCstNode::SingleLineComment(IndentedComment {
            content: " comment".into(),
            prefix: CommentPrefix::Semicolon,
            indent: 0,
        })],
    );
}

#[test]
fn single_line_comment_unicode() {
    assert_journal(
        "# こんにちは世界",
        vec![JournalCstNode::SingleLineComment(IndentedComment {
            content: " こんにちは世界".into(),
            prefix: CommentPrefix::Hash,
            indent: 0,
        })],
    );
}

#[test]
fn single_line_comment_indented() {
    assert_journal(
        "  # comment",
        vec![JournalCstNode::SingleLineComment(IndentedComment {
            content: " comment".into(),
            prefix: CommentPrefix::Hash,
            indent: 2,
        })],
    );

    assert_journal(
        "    ; comment # foo ; bar",
        vec![JournalCstNode::SingleLineComment(IndentedComment {
            content: " comment # foo ; bar".into(),
            prefix: CommentPrefix::Semicolon,
            indent: 4,
        })],
    );
}

#[test]
fn single_line_comment_tab_indented_hash() {
    assert_journal(
        "\t# comment",
        vec![JournalCstNode::SingleLineComment(IndentedComment {
            content: " comment".into(),
            prefix: CommentPrefix::Hash,
            // a tab is the second column in the line
            indent: 1,
        })],
    );
}

#[test]
fn single_line_comment_tab_indented_semicolon() {
    assert_journal(
        "\t\t; comment # foo ; bar",
        vec![JournalCstNode::SingleLineComment(IndentedComment {
            content: " comment # foo ; bar".into(),
            prefix: CommentPrefix::Semicolon,
            indent: 2,
        })],
    );
}

#[test]
fn multiline_comment() {
    assert_journal(
        "comment\ncontent\nend comment",
        vec![JournalCstNode::MultilineComment {
            content: "content\n".into(),
            ended: true,
        }],
    );
}

#[test]
fn multiline_comment_not_ended() {
    // Hledger treats not ended multiline comments at the end of the file as
    // multiline comments
    assert_journal(
        "comment\ncontent",
        vec![JournalCstNode::MultilineComment {
            content: "content".into(),
            ended: false,
        }],
    );
}

#[test]
fn indented_text() {
    // Hledger v1.40 raises next error parsing indented text:
    //
    // ```
    //   |
    // 1 |   foo
    //   |   ^
    // unexpected 'f'
    // expecting newline
    // ```
    //
    // The error message is not totally accurate, because a newline is not
    // mandatory, a comment prefix is also valid.
    assert_journal_err(
        "  foo",
        SyntaxError {
            lineno: 1,
            colno_start: 3,
            colno_end: 4,
            message: "Unexpected character 'f'".to_string(),
            expected: "'#', ';' or newline",
        },
    );
}

#[test]
fn directive_with_tabbed_comment() {
    assert_journal(
        "account bank\t; comment",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "account".into(),
                content: "bank".into(),
                comment: Some(InlineComment {
                    prefix: CommentPrefix::Semicolon,
                    content: " comment".into(),
                }),
                name_chars_count: 7,
                content_chars_count: 4,
            })],
            max_name_content_len: 11,
        }],
    );
}

#[test]
fn directives_with_tabbed_delimiters() {
    assert_journal(
        "account\tAssets:Bank\ncommodity $\n",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![
                DirectiveNode::Directive(Directive {
                    name: "account".into(),
                    content: "Assets:Bank".into(),
                    comment: None,
                    name_chars_count: 7,
                    content_chars_count: 11,
                }),
                DirectiveNode::Directive(Directive {
                    name: "commodity".into(),
                    content: "$".into(),
                    comment: None,
                    name_chars_count: 9,
                    content_chars_count: 1,
                }),
            ],
            max_name_content_len: 18,
        }],
    );
}

#[test]
fn directives_with_multiple_tabbed_comments() {
    assert_journal(
        "account foo\t\t; foo comment\naccount bar\t\t\t; bar comment",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![
                DirectiveNode::Directive(Directive {
                    name: "account".into(),
                    content: "foo".into(),
                    comment: Some(InlineComment {
                        prefix: CommentPrefix::Semicolon,
                        content: " foo comment".into(),
                    }),
                    name_chars_count: 7,
                    content_chars_count: 3,
                }),
                DirectiveNode::Directive(Directive {
                    name: "account".into(),
                    content: "bar".into(),
                    comment: Some(InlineComment {
                        prefix: CommentPrefix::Semicolon,
                        content: " bar comment".into(),
                    }),
                    name_chars_count: 7,
                    content_chars_count: 3,
                }),
            ],
            max_name_content_len: 10,
        }],
    );
}

#[test]
fn account_directive() {
    assert_journal(
        "account Assets:Bank:Checking",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "account".into(),
                content: "Assets:Bank:Checking".into(),
                comment: None,
                name_chars_count: 7,
                content_chars_count: 20,
            })],
            max_name_content_len: 27, // "account" (7) + "Assets:Bank:Checking" (20),
        }],
    );
}

#[test]
fn account_directive_with_whitespace() {
    assert_journal(
        "account Assets Bank:Checking",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "account".into(),
                content: "Assets Bank:Checking".into(),
                comment: None,
                name_chars_count: 7,
                content_chars_count: 20,
            })],
            max_name_content_len: 27,
        }],
    );
}

#[test]
fn account_directive_with_comment() {
    assert_journal(
        "account Assets:Bank:Checking  ; comment",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "account".into(),
                content: "Assets:Bank:Checking".into(),
                comment: Some(InlineComment {
                    prefix: CommentPrefix::Semicolon,
                    content: " comment".into(),
                }),
                name_chars_count: 7,
                content_chars_count: 20,
            })],
            max_name_content_len: 27,
        }],
    );
}

#[test]
fn commodity_directive() {
    assert_journal(
        "commodity $",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "commodity".into(),
                content: "$".into(),
                comment: None,
                name_chars_count: 9,
                content_chars_count: 1,
            })],
            max_name_content_len: 10,
        }],
    );
}

#[test]
fn decimal_mark_directive() {
    assert_journal(
        "decimal-mark ,",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "decimal-mark".into(),
                content: ",".into(),
                comment: None,
                name_chars_count: 12,
                content_chars_count: 1,
            })],
            max_name_content_len: 13,
        }],
    );
}

#[test]
fn payee_directive() {
    assert_journal(
        "payee Foo Bar",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "payee".into(),
                content: "Foo Bar".into(),
                comment: None,
                name_chars_count: 5,
                content_chars_count: 7,
            })],
            max_name_content_len: 12,
        }],
    );
}

#[test]
fn tag_directive() {
    assert_journal(
        "tag foo bar",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "tag".into(),
                content: "foo bar".into(),
                comment: None,
                name_chars_count: 3,
                content_chars_count: 7,
            })],
            max_name_content_len: 10,
        }],
    );
}

#[test]
fn include_directive() {
    assert_journal(
        "include /path/to/file",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "include".into(),
                content: "/path/to/file".into(),
                comment: None,
                name_chars_count: 7,
                content_chars_count: 13,
            })],
            max_name_content_len: 20,
        }],
    );
}

#[test]
fn p_directive() {
    assert_journal(
        "P foobarbaz",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "P".into(),
                content: "foobarbaz".into(),
                comment: None,
                name_chars_count: 1,
                content_chars_count: 9,
            })],
            max_name_content_len: 10,
        }],
    );
}

#[test]
fn directives_group() {
    assert_journal(
        "account Assets:Bank:Checking\ncommodity $\ndecimal-mark ,",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![
                DirectiveNode::Directive(Directive {
                    name: "account".into(),
                    content: "Assets:Bank:Checking".into(),
                    comment: None,
                    name_chars_count: 7,
                    content_chars_count: 20,
                }),
                DirectiveNode::Directive(Directive {
                    name: "commodity".into(),
                    content: "$".into(),
                    comment: None,
                    name_chars_count: 9,
                    content_chars_count: 1,
                }),
                DirectiveNode::Directive(Directive {
                    name: "decimal-mark".into(),
                    content: ",".into(),
                    comment: None,
                    name_chars_count: 12,
                    content_chars_count: 1,
                }),
            ],
            max_name_content_len: 27,
        }],
    );
}

#[test]
fn directives_group_with_comments() {
    assert_journal(
        "account foo:bar\n; comment\ncommodity $100.00  ; comment\n  # other comment",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![
                DirectiveNode::Directive(Directive {
                    name: "account".into(),
                    content: "foo:bar".into(),
                    comment: None,
                    name_chars_count: 7,
                    content_chars_count: 7,
                }),
                DirectiveNode::SingleLineComment(IndentedComment {
                    content: " comment".into(),
                    prefix: CommentPrefix::Semicolon,
                    indent: 0,
                }),
                DirectiveNode::Directive(Directive {
                    name: "commodity".into(),
                    content: "$100.00".into(),
                    comment: Some(InlineComment {
                        prefix: CommentPrefix::Semicolon,
                        content: " comment".into(),
                    }),
                    name_chars_count: 9,
                    content_chars_count: 7,
                }),
                DirectiveNode::SingleLineComment(IndentedComment {
                    content: " other comment".into(),
                    prefix: CommentPrefix::Hash,
                    indent: 2,
                }),
            ],
            max_name_content_len: 16,
        }],
    )
}

#[test]
fn directive_with_unicode_content_and_comment() {
    assert_journal(
        "account 资产:现金  ; 注释✨\n",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![DirectiveNode::Directive(Directive {
                name: "account".into(),
                content: "资产:现金".into(),
                comment: Some(InlineComment {
                    prefix: CommentPrefix::Semicolon,
                    content: " 注释✨".into(),
                }),
                name_chars_count: 7,
                content_chars_count: 5,
            })],
            max_name_content_len: 12,
        }],
    );
}

#[test]
fn subdirective() {
    assert_journal(
        "account Assets:Bank:Checking\n  subdirective foo bar",
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![
                DirectiveNode::Directive(Directive {
                    name: "account".into(),
                    content: "Assets:Bank:Checking".into(),
                    comment: None,
                    name_chars_count: 7,
                    content_chars_count: 20,
                }),
                DirectiveNode::Subdirective("subdirective foo bar".into()),
            ],
            max_name_content_len: 27,
        }],
    );
}

#[test]
fn all_directives() {
    assert_journal(
        r#"account Assets:Bank:Checking
commodity $
decimal-mark ,
payee Foo Bar
tag foo bar
include /path/to/file
P foobarbaz
apply account Expenses:Food
D 2024-01-01
Y 2024
apply fixed
apply tag Important
assert Assets:Bank:Checking >= $0
capture Transactions2024
check Assets:Bank:Checking
define MyDefinition
bucket / A Expenses:Food
end apply fixed
end apply tag
end apply year
end tag
eval foobar
expr foobar
python print('Hello, World!')
value $100.00
--command-line-flags foobar
"#,
        vec![JournalCstNode::DirectivesGroup {
            nodes: vec![
                DirectiveNode::Directive(Directive {
                    name: "account".into(),
                    content: "Assets:Bank:Checking".into(),
                    comment: None,
                    name_chars_count: 7,
                    content_chars_count: 20,
                }),
                DirectiveNode::Directive(Directive {
                    name: "commodity".into(),
                    content: "$".into(),
                    comment: None,
                    name_chars_count: 9,
                    content_chars_count: 1,
                }),
                DirectiveNode::Directive(Directive {
                    name: "decimal-mark".into(),
                    content: ",".into(),
                    comment: None,
                    name_chars_count: 12,
                    content_chars_count: 1,
                }),
                DirectiveNode::Directive(Directive {
                    name: "payee".into(),
                    content: "Foo Bar".into(),
                    comment: None,
                    name_chars_count: 5,
                    content_chars_count: 7,
                }),
                DirectiveNode::Directive(Directive {
                    name: "tag".into(),
                    content: "foo bar".into(),
                    comment: None,
                    name_chars_count: 3,
                    content_chars_count: 7,
                }),
                DirectiveNode::Directive(Directive {
                    name: "include".into(),
                    content: "/path/to/file".into(),
                    comment: None,
                    name_chars_count: 7,
                    content_chars_count: 13,
                }),
                DirectiveNode::Directive(Directive {
                    name: "P".into(),
                    content: "foobarbaz".into(),
                    comment: None,
                    name_chars_count: 1,
                    content_chars_count: 9,
                }),
                DirectiveNode::Directive(Directive {
                    name: "apply account".into(),
                    content: "Expenses:Food".into(),
                    comment: None,
                    name_chars_count: 13,
                    content_chars_count: 13,
                }),
                DirectiveNode::Directive(Directive {
                    name: "D".into(),
                    content: "2024-01-01".into(),
                    comment: None,
                    name_chars_count: 1,
                    content_chars_count: 10,
                }),
                DirectiveNode::Directive(Directive {
                    name: "Y".into(),
                    content: "2024".into(),
                    comment: None,
                    name_chars_count: 1,
                    content_chars_count: 4,
                }),
                DirectiveNode::Directive(Directive {
                    name: "apply fixed".into(),
                    content: "".into(),
                    comment: None,
                    name_chars_count: 11,
                    content_chars_count: 0,
                }),
                DirectiveNode::Directive(Directive {
                    name: "apply tag".into(),
                    content: "Important".into(),
                    comment: None,
                    name_chars_count: 9,
                    content_chars_count: 9,
                }),
                DirectiveNode::Directive(Directive {
                    name: "assert".into(),
                    content: "Assets:Bank:Checking >= $0".into(),
                    comment: None,
                    name_chars_count: 6,
                    content_chars_count: 26,
                }),
                DirectiveNode::Directive(Directive {
                    name: "capture".into(),
                    content: "Transactions2024".into(),
                    comment: None,
                    name_chars_count: 7,
                    content_chars_count: 16,
                }),
                DirectiveNode::Directive(Directive {
                    name: "check".into(),
                    content: "Assets:Bank:Checking".into(),
                    comment: None,
                    name_chars_count: 5,
                    content_chars_count: 20,
                }),
                DirectiveNode::Directive(Directive {
                    name: "define".into(),
                    content: "MyDefinition".into(),
                    comment: None,
                    name_chars_count: 6,
                    content_chars_count: 12,
                }),
                DirectiveNode::Directive(Directive {
                    name: "bucket / A".into(),
                    content: "Expenses:Food".into(),
                    comment: None,
                    name_chars_count: 10,
                    content_chars_count: 13,
                }),
                DirectiveNode::Directive(Directive {
                    name: "end apply fixed".into(),
                    content: "".into(),
                    comment: None,
                    name_chars_count: 15,
                    content_chars_count: 0,
                }),
                DirectiveNode::Directive(Directive {
                    name: "end apply tag".into(),
                    content: "".into(),
                    comment: None,
                    name_chars_count: 13,
                    content_chars_count: 0,
                }),
                DirectiveNode::Directive(Directive {
                    name: "end apply year".into(),
                    content: "".into(),
                    comment: None,
                    name_chars_count: 14,
                    content_chars_count: 0,
                }),
                DirectiveNode::Directive(Directive {
                    name: "end tag".into(),
                    content: "".into(),
                    comment: None,
                    name_chars_count: 7,
                    content_chars_count: 0,
                }),
                DirectiveNode::Directive(Directive {
                    name: "eval".into(),
                    content: "foobar".into(),
                    comment: None,
                    name_chars_count: 4,
                    content_chars_count: 6,
                }),
                DirectiveNode::Directive(Directive {
                    name: "expr".into(),
                    content: "foobar".into(),
                    comment: None,
                    name_chars_count: 4,
                    content_chars_count: 6,
                }),
                DirectiveNode::Directive(Directive {
                    name: "python".into(),
                    content: "print('Hello, World!')".into(),
                    comment: None,
                    name_chars_count: 6,
                    content_chars_count: 22,
                }),
                DirectiveNode::Directive(Directive {
                    name: "value".into(),
                    content: "$100.00".into(),
                    comment: None,
                    name_chars_count: 5,
                    content_chars_count: 7,
                }),
                DirectiveNode::Directive(Directive {
                    name: "--command-line-flags".into(),
                    content: "foobar".into(),
                    comment: None,
                    name_chars_count: 20,
                    content_chars_count: 6,
                }),
            ],
            max_name_content_len: 32,
        }],
    )
}

#[test]
fn parse_empty() {
    assert_journal("", vec![]);
}

#[test]
fn regression_entry_name_with_closing_paren() {
    let content = r#"2015-10-16 bought food
 ) expenses:food        $10
  assets:cash
"#;
    let result = parse_content(content.as_bytes());
    assert!(
        result.is_ok(),
        "PANIC before fix: slice index starts at 1 but ends at 0"
    );
}

#[test]
fn regression_single_char_whitespace_line() {
    let content = " \n";
    let result = parse_content(content.as_bytes());
    assert!(
        result.is_ok(),
        "PANIC before fix: out-of-bounds access line[1..0]"
    );

    let content = "\t\n";
    let result = parse_content(content.as_bytes());
    assert!(
        result.is_ok(),
        "PANIC before fix: out-of-bounds access line[1..0]"
    );
}

#[test]
fn regression_commodity_directive_bounds() {
    let content = "commodity"; // exactly 9 characters, no space
    let result = parse_content(content.as_bytes());
    assert!(
        result.is_ok(),
        "PANIC before fix: unsafe precondition violated at index 9"
    );

    let content = "commodity "; // 10 characters with space - valid directive
    let result = parse_content(content.as_bytes());
    assert!(result.is_ok());
}

#[test]
fn regression_entry_name_with_complex_spacing() {
    let content = r#"2015-10-16 test
   )   foo  $10
  assets:cash
"#;
    let result = parse_content(content.as_bytes());
    assert!(result.is_ok());
}

#[test]
fn regression_tab_indented_entries() {
    let content = "2015-10-16 test\n\tassets:cash  $10\n\texpenses:food\n";
    let result = parse_content(content.as_bytes());
    assert!(result.is_ok());
}

#[test]
fn test_entry_value_parser_stock_lot() {
    let p = parse_entry_value(
        "0.0 AAAA  =  2.0 AAAA  @   $1.50".as_bytes(),
        &DecimalMarks::default(),
    );

    assert_eq!(p.amounts[0].before_decimals, "0".as_bytes().into());
    assert_eq!(p.amounts[0].after_decimals, ".0 AAAA".as_bytes().into());
    assert_eq!(p.separators[0], "=".as_bytes().into());
    assert_eq!(p.amounts[1].before_decimals, "2".as_bytes().into());
    assert_eq!(p.amounts[1].after_decimals, ".0 AAAA".as_bytes().into());
    assert_eq!(p.separators[1], "@".as_bytes().into());
    assert_eq!(p.amounts[2].before_decimals, "$1".as_bytes().into());
    assert_eq!(p.amounts[2].after_decimals, ".50".as_bytes().into());
}

#[test]
fn test_entry_value_parser_chocolate_balance() {
    let p = parse_entry_value(
        br#"0 "Chocolate Frogs"  =       3 "Chocolate Frogs""#,
        &DecimalMarks::default(),
    );

    assert_eq!(p.amounts[0].before_decimals, "0".as_bytes().into());
    assert_eq!(
        p.amounts[0].after_decimals,
        " \"Chocolate Frogs\"".as_bytes().into()
    );
    assert_eq!(p.separators[0], "=".as_bytes().into());
    assert_eq!(p.amounts[1].before_decimals, "3".as_bytes().into());
    assert_eq!(
        p.amounts[1].after_decimals,
        " \"Chocolate Frogs\"".as_bytes().into()
    );
    assert_eq!(p.separators[1], "".as_bytes().into());
    assert_eq!(p.amounts[2].before_decimals, "".as_bytes().into());
    assert_eq!(p.amounts[2].after_decimals, "".as_bytes().into());
}

#[test]
fn test_entry_value_parser_third_part_with_extra_spaces() {
    let p = parse_entry_value(b"1 USD  @   $1.50   ", &DecimalMarks::default());

    assert_eq!(p.amounts[0].before_decimals, "1".as_bytes().into());
    assert_eq!(p.amounts[0].after_decimals, " USD".as_bytes().into());
    assert_eq!(p.separators[0], "@".as_bytes().into());
    assert_eq!(p.amounts[1].before_decimals, "$1".as_bytes().into());
    assert_eq!(p.amounts[1].after_decimals, ".50".as_bytes().into());
    assert_eq!(p.separators[1], "".as_bytes().into());
    assert_eq!(p.amounts[2].before_decimals, "".as_bytes().into());
    assert_eq!(p.amounts[2].after_decimals, "".as_bytes().into());
}
