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
/// parse without errors. Every violation must be blank-after-block.
fn flagged(lines: &[&str]) -> Vec<usize> {
    let source = source(lines);
    assert!(!parse(&source).unwrap().root_node().has_error());
    let violations = check(&source).unwrap();
    for violation in &violations {
        assert_eq!(violation.rules, [Rule::BlankAfterBlock]);
    }
    violations.iter().map(|violation| violation.line).collect()
}

#[test]
fn check_reports_line_and_rule() {
    let source = source(&["fn f() {", "    if a {", "    }", "    c();", "}"]);
    let expected = Violation {
        line: 4,
        rules: vec![Rule::BlankAfterBlock],
    };
    assert_eq!(check(&source).unwrap(), [expected]);
}

#[test]
fn rule_names() {
    assert_eq!(Rule::BlankAfterBlock.name(), "blank-after-block");
    assert_eq!(Rule::BlankAfterBlock.to_string(), "blank-after-block");
}

#[test]
fn group_by_line_merges_and_sorts() {
    let found = vec![
        (7, Rule::BlankAfterBlock),
        (3, Rule::BlankAfterBlock),
        (7, Rule::BlankAfterBlock),
    ];
    let lines: Vec<_> = group_by_line(found)
        .into_iter()
        .map(|violation| (violation.line, violation.rules.len()))
        .collect();
    assert_eq!(lines, [(3, 1), (7, 1)]);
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
    assert_eq!(flagged(&lines), [5, 8, 11]);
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
    assert_eq!(flagged(&lines), [5, 8, 11, 14, 17]);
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
fn block_statement_after_statement_needs_no_blank() {
    let lines = [
        "fn f() {",
        "    a();",
        "    if c {",
        "        d();",
        "    }",
        "}",
    ];
    assert_eq!(flagged(&lines), []);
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
        "    } // why",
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
    assert_eq!(flagged(&lines), [6]);
}

#[test]
fn comment_after_block_is_a_sibling() {
    let lines = [
        "fn f() {",
        "    if a {",
        "        b();",
        "    }",
        "    // next",
        "    c();",
        "}",
    ];
    assert_eq!(flagged(&lines), [5]);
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
    assert_eq!(flagged(&lines), [5]);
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
    let lines: Vec<_> = check(&source).unwrap().iter().map(|v| v.line).collect();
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
