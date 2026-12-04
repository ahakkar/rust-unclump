//! Unit tests for `lib.rs`. See `doc/cli.md` › Tests.

use super::*;

#[test]
fn parse_finds_block() {
    let tree = parse("fn f() {\n    if x {\n        y();\n    }\n}\n").unwrap();
    let root = tree.root_node();
    assert!(!root.has_error());
    let mut cursor = root.walk();
    let function = root.named_children(&mut cursor).next().unwrap();
    assert_eq!(function.kind(), "function_item");
    let body = function.child_by_field_name("body").unwrap();
    assert_eq!(body.kind(), "block");
    assert_eq!(body.start_position().row, 0);
    assert_eq!(body.end_position().row, 4);
}

#[test]
fn parse_keeps_syntax_errors_in_tree() {
    let tree = parse("fn f() {\n    if x {\n}\n").unwrap();
    assert!(tree.root_node().has_error());
}

/// Joins `lines` into a source, each line ending in `\n`.
fn source(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

/// The 1-based lines `check` reports for the source made of `lines`, which must
/// parse without errors. Every violation must be for `rule` alone.
fn flagged_by(rule: Rule, lines: &[&str]) -> Vec<usize> {
    let source = source(lines);
    assert!(!parse(&source).unwrap().root_node().has_error());
    let violations = check(&source).unwrap().violations;

    for violation in &violations {
        assert_eq!(violation.rules, [rule]);
    }

    violations.iter().map(|violation| violation.line).collect()
}

/// [`flagged_by`] for blank-after-block.
fn flagged(lines: &[&str]) -> Vec<usize> {
    flagged_by(Rule::BlankAfterBlock, lines)
}

/// [`flagged_by`] for blank-before-block.
fn flagged_before(lines: &[&str]) -> Vec<usize> {
    flagged_by(Rule::BlankBeforeBlock, lines)
}

/// [`flagged_by`] for blank-before-comment.
fn flagged_comments(lines: &[&str]) -> Vec<usize> {
    flagged_by(Rule::BlankBeforeComment, lines)
}

/// Every violation `check` reports for the source made of `lines`, as
/// `(line, rules)`.
fn violations(lines: &[&str]) -> Vec<(usize, Vec<Rule>)> {
    let source = source(lines);
    assert!(!parse(&source).unwrap().root_node().has_error());
    check(&source)
        .unwrap()
        .violations
        .into_iter()
        .map(|violation| (violation.line, violation.rules))
        .collect()
}

const AFTER_BLOCK_BEFORE_COMMENT: [Rule; 2] =
    [Rule::BlankAfterBlock, Rule::BlankBeforeComment];
const AFTER_AND_BEFORE_BLOCK: [Rule; 2] = [Rule::BlankAfterBlock, Rule::BlankBeforeBlock];

#[test]
fn check_reports_line_and_rule() {
    let source = source(&["fn f() {", "    if a {", "    }", "    c();", "}"]);
    let expected = Violation {
        line: 4,
        rules: vec![Rule::BlankAfterBlock],
    };
    assert_eq!(check(&source).unwrap().violations, [expected]);
}

#[test]
fn rule_names() {
    assert_eq!(Rule::BlankAfterBlock.name(), "blank-after-block");
    assert_eq!(Rule::BlankAfterBlock.to_string(), "blank-after-block");
    assert_eq!(Rule::BlankBeforeBlock.name(), "blank-before-block");
    assert_eq!(Rule::BlankBeforeBlock.to_string(), "blank-before-block");
    assert_eq!(Rule::BlankBeforeComment.name(), "blank-before-comment");
    assert_eq!(Rule::BlankBeforeComment.to_string(), "blank-before-comment");
}

#[test]
fn group_by_line_merges_and_sorts() {
    let found = vec![
        (7, Rule::BlankBeforeComment),
        (3, Rule::BlankAfterBlock),
        (7, Rule::BlankAfterBlock),
        (7, Rule::BlankBeforeComment),
        (7, Rule::BlankBeforeBlock),
    ];
    let lines: Vec<_> = group_by_line(found)
        .into_iter()
        .map(|violation| (violation.line, violation.rules))
        .collect();
    assert_eq!(
        lines,
        [
            (3, vec![Rule::BlankAfterBlock]),
            (
                7,
                vec![
                    Rule::BlankAfterBlock,
                    Rule::BlankBeforeBlock,
                    Rule::BlankBeforeComment
                ]
            )
        ]
    );
}

#[test]
fn if_else_ends_with_block() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        b();",
        "    } else {",
        "        c();",
        "    }",
        "    d();",
        "}",
    ];
    assert_eq!(flagged(&lines), [7]);
}

#[test]
fn else_if_chain_ends_with_block() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        b();",
        "    } else if c {",
        "        d();",
        "    }",
        "    e();",
        "}",
    ];
    assert_eq!(flagged(&lines), [7]);
}

#[test]
fn let_match_ends_with_block() {
    let lines = [
        "fn f() {",
        "    let x = match y {",
        "        _ => 1,",
        "    };",
        "    z();",
        "}",
    ];
    assert_eq!(flagged(&lines), [5]);
}

#[test]
fn let_else_ends_with_block() {
    let lines = [
        "fn f() {",
        "    let Some(v) = o else {",
        "        return;",
        "    };",
        "    v();",
        "}",
    ];
    assert_eq!(flagged(&lines), [5]);
}

#[test]
fn let_closure_ends_with_block() {
    let lines = [
        "fn f() {",
        "    let g = |x| {",
        "        x + 1",
        "    };",
        "    g(1);",
        "}",
    ];
    assert_eq!(flagged(&lines), [5]);
}

#[test]
fn loop_unsafe_and_fn_end_with_block() {
    let lines = [
        "fn f() {",
        "    loop {",
        "        a();",
        "    }",
        "    unsafe {",
        "        b();",
        "    }",
        "    fn inner() {",
        "        c();",
        "    }",
        "    d();",
        "}",
    ];
    let both = AFTER_AND_BEFORE_BLOCK.to_vec();
    let expected = [
        (5, both.clone()),
        (8, both),
        (11, vec![Rule::BlankAfterBlock]),
    ];
    assert_eq!(violations(&lines), expected);
}

#[test]
fn other_block_kinds_end_with_block() {
    let lines = [
        "fn f() {",
        "    while a {",
        "        b();",
        "    }",
        "    for x in y {",
        "        z();",
        "    }",
        "    'l: {",
        "        break 'l;",
        "    }",
        "    let c = async {",
        "        1",
        "    };",
        "    let d = const {",
        "        2",
        "    };",
        "    e();",
        "}",
    ];
    let both = AFTER_AND_BEFORE_BLOCK.to_vec();
    let expected = [
        (5, both.clone()),
        (8, both.clone()),
        (11, both.clone()),
        (14, both),
        (17, vec![Rule::BlankAfterBlock]),
    ];
    assert_eq!(violations(&lines), expected);
}

#[test]
fn struct_literal_does_not_end_with_block() {
    let lines = [
        "fn f() {",
        "    let s = S {",
        "        a: 1,",
        "    };",
        "    t();",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn closure_argument_does_not_end_with_block() {
    let lines = [
        "fn f() {",
        "    items.iter().for_each(|x| {",
        "        y(x);",
        "    });",
        "    z();",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn macro_does_not_end_with_block() {
    let lines = [
        "fn f() {",
        "    let v = vec![",
        "        1,",
        "    ];",
        "    w();",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn single_line_block_statement_is_exempt() {
    let lines = [
        "fn f() {",
        "    let x = if a { 1 } else { 2 };",
        "    y();",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn last_sibling_is_exempt() {
    let lines = [
        "fn f() {",
        "    a();",
        "",
        "    if b {",
        "        c();",
        "    }",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn blank_line_already_there() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        b();",
        "    }",
        "",
        "    c();",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn same_row_is_not_touching() {
    let lines = ["fn f() {", "    if a {", "        b();", "    } c();", "}"];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn block_statement_after_statement() {
    let lines = [
        "fn f() {",
        "    a();",
        "    if c {",
        "        d();",
        "    }",
        "}",
    ];
    assert_eq!(flagged_before(&lines), [3]);
}

#[test]
fn before_block_for_each_kind() {
    // Each multi-line statement touches `a();` above it and is the last sibling.
    let ends_with_block: [&[&str]; 7] = [
        &[
            "    if b {",
            "        c();",
            "    } else {",
            "        d();",
            "    }",
        ],
        &["    let x = match y {", "        _ => 1,", "    };"],
        &["    let Some(v) = o else {", "        return;", "    };"],
        &["    let g = |x| {", "        x + 1", "    };"],
        &["    loop {", "        b();", "    }"],
        &["    unsafe {", "        b();", "    }"],
        &["    fn inner() {", "        b();", "    }"],
    ];
    let other: [&[&str]; 3] = [
        &["    let s = S {", "        b: 1,", "    };"],
        &[
            "    items.iter().for_each(|x| {",
            "        y(x);",
            "    });",
        ],
        &["    let v = vec![", "        1,", "    ];"],
    ];

    let lines = |statement: &[&'static str]| {
        let mut lines = vec!["fn f() {", "    a();"];
        lines.extend(statement);
        lines.push("}");
        lines
    };

    for statement in ends_with_block {
        assert_eq!(flagged_before(&lines(statement)), [3], "{statement:?}");
    }

    for statement in other {
        assert_eq!(flagged_before(&lines(statement)), [], "{statement:?}");
    }
}

#[test]
fn block_statement_first_sibling_is_exempt() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        loop {",
        "            b();",
        "        }",
        "    }",
        "}",
    ];
    assert_eq!(flagged_before(&lines), []);
}

#[test]
fn block_statement_after_comment_is_exempt() {
    let lines = [
        "fn f() {",
        "    a();",
        "",
        "    // why",
        "    if b {",
        "        c();",
        "    }",
        "",
        "    /* why */",
        "    let x = match y {",
        "        _ => 1,",
        "    };",
        "",
        "    /// doc",
        "    fn inner() {",
        "        d();",
        "    }",
        "}",
    ];
    assert_eq!(flagged_before(&lines), []);
}

#[test]
fn block_statement_after_attribute_is_exempt() {
    let lines = [
        "fn f() {",
        "    a();",
        "    #[allow(unused)]",
        "    let x = match y {",
        "        _ => 1,",
        "    };",
        "}",
    ];
    assert_eq!(flagged_before(&lines), []);
}

#[test]
fn single_line_block_statement_after_statement_is_exempt() {
    let lines = [
        "fn f() {",
        "    a();",
        "    let x = if b { 1 } else { 2 };",
        "    if c { d(); }",
        "}",
    ];
    assert_eq!(flagged_before(&lines), []);
}

#[test]
fn trailing_comment_does_not_exempt_block_statement() {
    let lines = [
        "fn f() {",
        "    a(); // why",
        "    if b {",
        "        c();",
        "    }",
        "}",
    ];
    assert_eq!(flagged_before(&lines), [3]);
}

#[test]
fn touching_block_statements_give_one_violation() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        b();",
        "    }",
        "    while c {",
        "        d();",
        "    }",
        "}",
    ];
    assert_eq!(violations(&lines), [(5, AFTER_AND_BEFORE_BLOCK.to_vec())]);
}

#[test]
fn blank_line_already_before_block_statement() {
    let lines = [
        "fn f() {",
        "    a();",
        "",
        "    if b {",
        "        c();",
        "    }",
        "}",
    ];
    assert_eq!(flagged_before(&lines), []);
}

#[test]
fn nested_blocks_are_checked() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        loop {",
        "            b();",
        "        }",
        "        c();",
        "    }",
        "",
        "    let g = || {",
        "        match d {",
        "            _ => {}",
        "        }",
        "        e();",
        "    };",
        "}",
    ];
    assert_eq!(flagged(&lines), [6, 13]);
}

#[test]
fn first_and_last_line_of_block_are_exempt() {
    let lines = [
        "fn f() {",
        "    {",
        "        if a {",
        "            b();",
        "        }",
        "    }",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn match_arms_are_exempt() {
    let lines = [
        "fn f() {",
        "    match x {",
        "        A => {",
        "            a();",
        "        }",
        "        B => {",
        "            b();",
        "        }",
        "    }",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn struct_literal_fields_are_exempt() {
    let lines = [
        "fn f() {",
        "    s(S {",
        "        a: if x {",
        "            1",
        "        } else {",
        "            2",
        "        },",
        "        b: 3,",
        "    });",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn closure_and_macro_arguments_are_exempt() {
    let lines = [
        "fn f() {",
        "    run(|| {",
        "        a();",
        "    },",
        "    b);",
        "    println!(\"{}\", if c {",
        "        1",
        "    } else {",
        "        2",
        "    },",
        "    d);",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn module_impl_and_trait_items_are_exempt() {
    let lines = [
        "fn a() {",
        "    b();",
        "}",
        "fn c() {}",
        "impl S {",
        "    fn d() {",
        "        e();",
        "    }",
        "    fn f() {}",
        "}",
        "trait T {",
        "    fn g() {",
        "        h();",
        "    }",
        "    fn i();",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
}

#[test]
fn trailing_comment_is_skipped() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        b();",
        "    } // done",
        "    c();",
        "}",
    ];
    assert_eq!(flagged(&lines), [5]);
}

#[test]
fn trailing_comment_after_other_statement_is_skipped() {
    let lines = [
        "fn f() {",
        "    a(); /* why */",
        "    if b {",
        "        c();",
        "    }",
        "    d();",
        "}",
    ];
    let expected = [
        (3, vec![Rule::BlankBeforeBlock]),
        (6, vec![Rule::BlankAfterBlock]),
    ];
    assert_eq!(violations(&lines), expected);
}

#[test]
fn statement_on_last_row_of_trailing_comment_is_not_touching() {
    for comment in ["/* one", "/** one"] {
        let input = source(&[
            "fn f() {",
            "    if a {",
            "        b();",
            &format!("    }} {comment}"),
            "*/ c();",
            "}",
        ]);
        assert_eq!(check(&input).unwrap().violations, []);
        assert_eq!(fix(&input).unwrap(), None);
    }
}

#[test]
fn touching_counts_from_end_of_multi_line_trailing_comment() {
    let lines = [
        "fn f() {",
        "    a(); /* one",
        "    two */",
        "    if b {",
        "        c();",
        "    } /* one",
        "    two */ /* three */",
        "    d();",
        "    e(); /* one",
        "    two */",
        "",
        "    // f",
        "}",
    ];
    let expected = [
        (4, vec![Rule::BlankBeforeBlock]),
        (8, vec![Rule::BlankAfterBlock]),
    ];
    assert_eq!(violations(&lines), expected);
}

#[test]
fn comment_after_block_gets_both_rules() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        b();",
        "    }",
        "    // next",
        "    c();",
        "}",
    ];
    assert_eq!(
        violations(&lines),
        [(5, AFTER_BLOCK_BEFORE_COMMENT.to_vec())]
    );
}

#[test]
fn doc_comment_ends_before_its_newline() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        b();",
        "    } /// why",
        "    // next",
        "    c();",
        "}",
    ];
    assert_eq!(
        violations(&lines),
        [(5, AFTER_BLOCK_BEFORE_COMMENT.to_vec())]
    );
}

#[test]
fn line_comment_after_statement() {
    let lines = ["fn f() {", "    a();", "    // why", "    b();", "}"];
    assert_eq!(flagged_comments(&lines), [3]);
}

#[test]
fn block_comment_after_statement() {
    let lines = ["fn f() {", "    let x = 1;", "    /* why */", "    x;", "}"];
    assert_eq!(flagged_comments(&lines), [3]);
}

#[test]
fn multi_line_block_comment_after_statement() {
    let lines = [
        "fn f() {",
        "    a();",
        "    /*",
        "     * why",
        "     */",
        "    b();",
        "}",
    ];
    assert_eq!(flagged_comments(&lines), [3]);
}

#[test]
fn doc_comments_in_block_count_as_comments() {
    let lines = [
        "fn f() {",
        "    a();",
        "    /// doc",
        "    fn g() {}",
        "    b();",
        "    /** doc */",
        "    fn h() {}",
        "}",
    ];
    assert_eq!(flagged_comments(&lines), [3, 6]);
}

#[test]
fn comment_after_attribute() {
    let lines = [
        "fn f() {",
        "    #[allow(unused)]",
        "    // why",
        "    let x = 1;",
        "}",
    ];
    assert_eq!(flagged_comments(&lines), [3]);
}

#[test]
fn comment_with_blank_line_before_it() {
    let lines = ["fn f() {", "    a();", "", "    // why", "    b();", "}"];
    assert_eq!(flagged_comments(&lines), []);
}

#[test]
fn first_sibling_comment_is_exempt() {
    let lines = [
        "fn f() {",
        "    // first",
        "    a();",
        "",
        "    if b {",
        "        /* first */",
        "        c();",
        "    }",
        "}",
    ];
    assert_eq!(flagged_comments(&lines), []);
}

#[test]
fn comment_after_comment_is_exempt() {
    let lines = [
        "fn f() {",
        "    a();",
        "",
        "    // one",
        "    /* two */",
        "    /// three",
        "    // four",
        "    fn g() {}",
        "}",
    ];
    assert_eq!(flagged_comments(&lines), []);
}

#[test]
fn trailing_comment_is_exempt() {
    let lines = [
        "fn f() {",
        "    a(); // why",
        "    b(); /* why */",
        "    c();",
        "}",
    ];
    assert_eq!(flagged_comments(&lines), []);
}

#[test]
fn comment_after_trailing_comment_pairs_with_statement() {
    let lines = [
        "fn f() {",
        "    a(); // why",
        "    // next",
        "    b();",
        "}",
    ];
    assert_eq!(flagged_comments(&lines), [3]);
}

#[test]
fn comment_after_trailing_doc_comment_is_not_trailing() {
    let lines = [
        "fn f() {",
        "    a(); /// why",
        "    // next",
        "    b();",
        "}",
    ];
    assert_eq!(flagged_comments(&lines), [3]);
}

#[test]
fn document_view_comment_lines() {
    let lines = [
        "fn document_view() {",
        "    if let Restore::To(offset) = restore {",
        "        area = area.vertical_scroll_offset(offset);",
        "    }",
        "    // The offset in logical pixels",
        "    let y = 1;",
        "    if ctx.will_discard() {",
        "        // first in the branch",
        "        restore = Restore::To(stored_offset);",
        "        // Hides this pass",
        "        ctx.request_discard(\"scroll position restore\");",
        "    }",
        "}",
    ];
    let expected = [
        (5, AFTER_BLOCK_BEFORE_COMMENT.to_vec()),
        (7, vec![Rule::BlankBeforeBlock]),
        (10, vec![Rule::BlankBeforeComment]),
    ];
    assert_eq!(violations(&lines), expected);
}

#[test]
fn end_row_skips_newline_in_doc_comment() {
    let source = "fn f() {\n    /// doc\r\n    fn g() {}\n}\n";
    let tree = parse(source).unwrap();
    let comment = tree
        .root_node()
        .named_descendant_for_byte_range(13, 14)
        .unwrap();
    assert_eq!(comment.kind(), LINE_COMMENT);
    assert_eq!(comment.end_position().row, 2);
    assert_eq!(end_row(comment, source.as_bytes()), 1);
}

#[test]
fn crlf_line_endings() {
    let source = source(&["fn f() {\r", "    if a {\r", "    }\r", "    c();\r", "}\r"]);
    let lines: Vec<_> = check(&source)
        .unwrap()
        .violations
        .iter()
        .map(|v| v.line)
        .collect();
    assert_eq!(lines, [4]);
}

#[test]
fn parse_error_messages() {
    let language = ParseError::Language(LanguageError::NotParseable);
    assert!(
        language
            .to_string()
            .starts_with("failed to load the Rust grammar: ")
    );
    assert!(language.source().is_some());
    let no_tree = ParseError::NoTree;
    assert_eq!(no_tree.to_string(), "the parser returned no syntax tree");
    assert!(no_tree.source().is_none());
}

#[test]
fn syntax_error_skips_only_blocks_around_it() {
    let source = source(&[
        "fn clean() {",
        "    if a {",
        "    }",
        "    b();", // 4: reported
        "}",
        "fn broken() {",
        "    if c {",
        "    }",
        "    d();", // 9: not reported, the body encloses the error
        "    loop {",
        "        if e {",
        "        }",
        "        f();", // 13: reported, the loop body has no error
        "    }",
        "    if g {", // 15: the innermost block around the error
        "        if h {",
        "        }",
        "        let = ;", // 18: the error
        "        i();",
        "    }",
        "}",
    ]);
    let report = check(&source).unwrap();
    let lines: Vec<_> = report.violations.iter().map(|v| v.line).collect();
    assert_eq!(lines, [4, 13]);
    assert_eq!(report.skipped, [15]);
}

#[test]
fn skipped_lists_innermost_block_of_each_error() {
    let source = source(&[
        "fn f() {", // 1: encloses the error on line 2
        "    let = ;",
        "    if a {", // 3: encloses the error on line 4
        "        let = ;",
        "        let = ;",
        "    }",
        "}",
    ]);
    assert_eq!(check(&source).unwrap().skipped, [1, 3]);
}

#[test]
fn error_node_skips_its_block() {
    let source = source(&["fn f() {", "    if a {", "        b(", "    }", "}"]);
    assert!(
        parse(&source)
            .unwrap()
            .root_node()
            .to_sexp()
            .contains("(ERROR)")
    );
    let report = check(&source).unwrap();
    assert_eq!(report.violations, []);
    assert_eq!(report.skipped, [2]);
}

#[test]
fn missing_node_skips_its_block() {
    let source = source(&[
        "fn f() {",
        "    if a {",
        "        if b {",
        "        }",
        "        let x = 1", // the grammar inserts a missing `;`
        "    }",
        "}",
    ]);
    let sexp = parse(&source).unwrap().root_node().to_sexp();
    assert!(sexp.contains("(MISSING \";\")"));
    assert!(!sexp.contains("ERROR"));
    let report = check(&source).unwrap();
    assert_eq!(report.violations, []);
    assert_eq!(report.skipped, [2]);
}

#[test]
fn skipped_is_empty_without_errors() {
    let source = source(&["fn f() {", "    if a {", "    }", "    b();", "}"]);
    assert_eq!(check(&source).unwrap().skipped, []);
}

/// Checks that `output` is `input` with only `added` empty lines inserted.
fn assert_only_blank_lines_added(input: &str, output: &str, added: usize) {
    let mut input_lines = input.split_inclusive('\n').peekable();
    let mut inserted = 0;

    for line in output.split_inclusive('\n') {
        if input_lines.peek() == Some(&line) {
            input_lines.next();
        } else {
            assert!(matches!(line, "\n" | "\r\n"), "changed line {line:?}");
            inserted += 1;
        }
    }

    assert_eq!(input_lines.next(), None);
    assert_eq!(inserted, added);
}

/// The `document_view` function of the acceptance test (`doc/rules.md` › Example). The
/// raw string starts with a newline only so that its first line fits the line length
/// limit, and [`document_view`] drops it.
const DOCUMENT_VIEW: &str = r#"
/// The document in the tab's mode. When the tab becomes visible or its mode changes, it
/// restores the mode's stored scroll position, once. After that, it reports each change
/// of the position as [`Action::Scrolled`] (P-2).
fn document_view(
    ui: &mut egui::Ui,
    tab: &Tab,
    document: &Document,
    caches: &mut Caches,
    actions: &mut Vec<Action>,
) {
    let shown = ui.data(|data| data.get_temp::<ShownView>(shown_view_id()));
    let same = |shown: &ShownView| shown.path == document.path && shown.mode == tab.mode;
    let mut restore = shown
        .filter(same)
        .map_or(Restore::Pending, |shown| shown.restore);
    let mut area = scroll_area(document, tab.mode);
    if let Restore::To(offset) = restore {
        area = area.vertical_scroll_offset(offset);
        restore = Restore::Done;
    }
    // The offset in logical pixels, the position it is at, and the offset that shows
    // the stored position.
    let (offset, position, stored_offset) = match tab.mode {
        Mode::Rendered => {
            let area = rendered_view(ui, area, document, caches);
            let offset = area.state.clamped_offset().y;
            let height = area.content_size.y;
            let fraction = ScrollPosition::Fraction(fraction_at(offset, height));
            let stored = f32::from(tab.scroll.fraction) / f32::from(FRACTION_STEPS);
            (offset, fraction, within(&area, stored * height))
        }
        Mode::Raw => {
            let area = raw_view(ui, area, document);
            let offset = area.state.clamped_offset().y;
            let RawText { galley, top } = &area.inner;
            let line = ScrollPosition::Line(line_at(galley, offset - top));
            (
                offset,
                line,
                within(&area, top + line_top(galley, tab.scroll.line)),
            )
        }
    };
    let ctx = ui.ctx().clone();
    if ctx.will_discard() {
        // egui shows this pass again, such as for the first pass of a table, whose
        // layout isn't right yet.
    } else if restore == Restore::Pending && offset != stored_offset {
        restore = Restore::To(stored_offset);
        // Hides this pass, which shows the content at the old offset. When egui has
        // done all the passes it allows, the next frame shows the new offset instead.
        ctx.request_discard("scroll position restore");
        if !ctx.will_discard() {
            ctx.request_repaint();
        }
    } else {
        restore = Restore::Done;
        if position != tab.scroll.get(tab.mode) {
            actions.push(Action::Scrolled(document.path.clone(), position));
        }
    }
    let shown = ShownView {
        path: document.path.clone(),
        mode: tab.mode,
        restore,
    };
    ui.data_mut(|data| data.insert_temp(shown_view_id(), shown));
}
"#;

/// [`DOCUMENT_VIEW`] without its first newline, so that line 1 is the `///` line.
fn document_view() -> &'static str {
    &DOCUMENT_VIEW[1..]
}

#[test]
fn acceptance_document_view() {
    let input = document_view();
    assert!(!parse(input).unwrap().root_node().has_error());
    let lines: Vec<&str> = input.lines().collect();
    let line = |number: usize| lines[number - 1].trim_start();

    // Reported.
    assert_eq!(line(17), "if let Restore::To(offset) = restore {");
    assert!(line(21).starts_with("// The offset in logical pixels"));
    assert_eq!(line(44), "let ctx = ui.ctx().clone();");
    assert_eq!(line(45), "if ctx.will_discard() {");
    assert!(line(50).starts_with("// Hides this pass"));
    assert_eq!(line(53), "if !ctx.will_discard() {");
    assert_eq!(line(58), "if position != tab.scroll.get(tab.mode) {");
    assert_eq!(line(62), "let shown = ShownView {");

    // Not reported: the `match` statement right after its comment, the comment first
    // in a branch, the line after a method chain that ends with `)`, and the line
    // after a struct literal.
    assert!(line(23).starts_with("let (offset, position, stored_offset) = match"));
    assert!(line(46).starts_with("// egui shows this pass again"));
    assert_eq!(line(16), "let mut area = scroll_area(document, tab.mode);");
    assert!(line(67).starts_with("ui.data_mut("));

    let report = check(input).unwrap();
    let after_block = || vec![Rule::BlankAfterBlock];
    let before_block = || vec![Rule::BlankBeforeBlock];
    let expected = [
        (17, before_block()),
        (21, AFTER_BLOCK_BEFORE_COMMENT.to_vec()),
        (44, after_block()),
        (45, before_block()),
        (50, vec![Rule::BlankBeforeComment]),
        (53, before_block()),
        (58, before_block()),
        (62, after_block()),
    ]
    .map(|(line, rules)| Violation { line, rules });
    assert_eq!(report.violations, expected);
    assert_eq!(report.skipped, []);

    let output = fix(input).unwrap().unwrap();
    let mut expected = String::new();

    for (index, line) in input.split_inclusive('\n').enumerate() {
        if [17, 21, 44, 45, 50, 53, 58, 62].contains(&(index + 1)) {
            expected.push('\n');
        }

        expected.push_str(line);
    }

    assert_eq!(output, expected);
    assert_eq!(check(&output).unwrap().violations, []);
}

#[test]
fn fix_inserts_empty_line_above_each_violation() {
    let input = source(&[
        "fn f() {",
        "    if a {",
        "        b();",
        "    }",
        "    c();",
        "    // d",
        "    e();",
        "}",
    ]);
    let expected = source(&[
        "fn f() {",
        "    if a {",
        "        b();",
        "    }",
        "",
        "    c();",
        "",
        "    // d",
        "    e();",
        "}",
    ]);
    assert_eq!(fix(&input).unwrap(), Some(expected));
}

#[test]
fn fix_inserts_on_first_line() {
    let input = "fn f() {\n    if a {\n    }\n    b();\n}";
    let expected = "fn f() {\n    if a {\n    }\n\n    b();\n}";
    assert_eq!(fix(input).unwrap().as_deref(), Some(expected));
}

#[test]
fn fix_inserts_blank_lines_around_block_statement() {
    let input = source(&[
        "fn f() {",
        "    a();",
        "    if b {",
        "        c();",
        "    }",
        "    d();",
        "}",
    ]);
    let expected = source(&[
        "fn f() {",
        "    a();",
        "",
        "    if b {",
        "        c();",
        "    }",
        "",
        "    d();",
        "}",
    ]);
    let output = fix(&input).unwrap().unwrap();
    assert_eq!(output, expected);
    assert_eq!(fix(&output).unwrap(), None);
    assert_eq!(check(&output).unwrap().violations, []);
}

#[test]
fn fix_returns_none_without_violations() {
    let input = source(&["fn f() {", "    if a {", "    }", "", "    b();", "}"]);
    assert_eq!(fix(&input).unwrap(), None);
    assert_eq!(fix("").unwrap(), None);
}

#[test]
fn fix_changes_nothing_else() {
    let input = document_view();
    let output = fix(input).unwrap().unwrap();
    assert_only_blank_lines_added(input, &output, 8);
}

#[test]
fn fix_both_rules_insert_one_line() {
    let input = source(&[
        "fn f() {",
        "    if a {",
        "    }",
        "    // b",
        "    c();",
        "}",
    ]);
    let expected = source(&[
        "fn f() {",
        "    if a {",
        "    }",
        "",
        "    // b",
        "    c();",
        "}",
    ]);
    assert_eq!(
        check(&input).unwrap().violations[0].rules,
        AFTER_BLOCK_BEFORE_COMMENT
    );
    assert_eq!(fix(&input).unwrap(), Some(expected));
}

#[test]
fn fix_crlf_line_endings() {
    let input = "fn f() {\r\n    if a {\r\n    }\r\n    b();\r\n    // c\r\n}\r\n";
    let expected =
        "fn f() {\r\n    if a {\r\n    }\r\n\r\n    b();\r\n\r\n    // c\r\n}\r\n";
    assert_eq!(fix(input).unwrap().as_deref(), Some(expected));
}

#[test]
fn fix_is_idempotent_and_leaves_no_violations() {
    for input in [
        document_view().to_string(),
        document_view().replace('\n', "\r\n"),
    ] {
        let output = fix(&input).unwrap().unwrap();
        assert_eq!(fix(&output).unwrap(), None);
        assert_eq!(check(&output).unwrap().violations, []);
    }
}

#[test]
fn fix_leaves_skipped_blocks_alone() {
    let input = source(&[
        "fn clean() {",
        "    if a {",
        "    }",
        "    b();",
        "}",
        "fn broken() {",
        "    if c {",
        "    }",
        "    d();",
        "    let = ;",
        "}",
    ]);
    let output = fix(&input).unwrap().unwrap();
    assert_eq!(output, input.replacen("    b();", "\n    b();", 1));
}
