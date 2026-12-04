//! Checks and fixes blank lines in Rust source, without I/O. See `doc/rules.md`.

use std::error::Error;
use std::fmt;

use tree_sitter::{LanguageError, Node, Parser, Tree};

/// Node kinds the rules rely on (`doc/rules.md` › Implementation notes).
const BLOCK: &str = "block";
const MATCH_BLOCK: &str = "match_block";
const LINE_COMMENT: &str = "line_comment";
const BLOCK_COMMENT: &str = "block_comment";
const SEMICOLON: &str = ";";

/// A rule from `doc/rules.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    /// `doc/rules.md` › blank-after-block.
    BlankAfterBlock,
}

impl Rule {
    /// The name used in the output, for example `blank-after-block`.
    pub fn name(self) -> &'static str {
        match self {
            Self::BlankAfterBlock => "blank-after-block",
        }
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A line that needs a blank line above it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// 1-based line number.
    pub line: usize,
    /// The rules that apply to the line, sorted and without duplicates.
    pub rules: Vec<Rule>,
}

/// Why [`parse`] produced no syntax tree.
#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The runtime can't load the Rust grammar, for example because of an ABI version
    /// mismatch. Fatal: exit code 2 (`doc/dependencies.md`).
    Language(LanguageError),
    /// The parser returned no tree. It only does that without a language, or after a
    /// timeout or cancellation, none of which `parse` sets up.
    NoTree,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Language(error) => {
                write!(f, "failed to load the Rust grammar: {error}")
            }
            Self::NoTree => f.write_str("the parser returned no syntax tree"),
        }
    }
}

impl Error for ParseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Language(error) => Some(error),
            Self::NoTree => None,
        }
    }
}

/// Parses Rust source with the tree-sitter Rust grammar.
///
/// Syntax errors don't make it fail: they show up as error nodes in the tree.
///
/// # Errors
///
/// [`ParseError::Language`] if the grammar can't be loaded, and [`ParseError::NoTree`]
/// if the parser returns no tree.
pub fn parse(source: &str) -> Result<Tree, ParseError> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .map_err(ParseError::Language)?;
    parser.parse(source, None).ok_or(ParseError::NoTree)
}

/// Checks Rust source against the rules and returns the violations sorted by line,
/// one per line.
///
/// # Errors
///
/// The errors of [`parse`].
pub fn check(source: &str) -> Result<Vec<Violation>, ParseError> {
    let tree = parse(source)?;
    Ok(check_tree(&tree, source))
}

/// Runs the rules on every `block` in the tree, nested ones included.
fn check_tree(tree: &Tree, source: &str) -> Vec<Violation> {
    let mut found = Vec::new();
    let mut cursor = tree.walk();
    'walk: loop {
        let node = cursor.node();
        if node.kind() == BLOCK {
            check_block(node, source.as_bytes(), &mut found);
        }
        if cursor.goto_first_child() || cursor.goto_next_sibling() {
            continue;
        }
        loop {
            if !cursor.goto_parent() {
                break 'walk;
            }
            if cursor.goto_next_sibling() {
                break;
            }
        }
    }
    group_by_line(found)
}

/// Compares the siblings of one block, skipping trailing comments.
fn check_block(block: Node, source: &[u8], found: &mut Vec<(usize, Rule)>) {
    let mut cursor = block.walk();
    let mut siblings = Vec::new();
    let mut previous_end = None;
    for node in block.named_children(&mut cursor) {
        let trailing =
            is_comment(node) && previous_end == Some(node.start_position().row);
        previous_end = Some(end_row(node, source));
        if !trailing {
            siblings.push(node);
        }
    }
    for pair in siblings.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let a_end = end_row(a, source);
        let touching = b.start_position().row == a_end + 1;
        if touching && a.start_position().row < a_end && ends_with_block(a) {
            found.push((b.start_position().row + 1, Rule::BlankAfterBlock));
        }
    }
}

fn is_comment(node: Node) -> bool {
    matches!(node.kind(), LINE_COMMENT | BLOCK_COMMENT)
}

/// The row of the node's last byte that isn't `\n` or `\r`. The grammar puts the
/// newline after a doc comment inside the comment, which would end it on the next row.
fn end_row(node: Node, source: &[u8]) -> usize {
    let range = &source[node.start_byte()..node.end_byte()];
    let content_len = range
        .iter()
        .rposition(|byte| !matches!(byte, b'\n' | b'\r'))
        .map_or(0, |last| last + 1);
    let newlines = range[content_len..]
        .iter()
        .filter(|&&byte| byte == b'\n')
        .count();
    node.end_position().row - newlines
}

/// Follows the last child, skipping a final `;`, until it reaches a `block` or
/// `match_block` (`doc/rules.md` › Terms).
fn ends_with_block(node: Node) -> bool {
    let mut node = node;
    loop {
        if matches!(node.kind(), BLOCK | MATCH_BLOCK) {
            return true;
        }
        let count = node.child_count();
        let mut last = count.checked_sub(1).and_then(|index| node.child(index));
        if last.is_some_and(|child| child.kind() == SEMICOLON) {
            last = count.checked_sub(2).and_then(|index| node.child(index));
        }
        match last {
            Some(child) => node = child,
            None => return false,
        }
    }
}

/// Merges `(line, rule)` pairs into one violation per line, sorted by line.
fn group_by_line(mut found: Vec<(usize, Rule)>) -> Vec<Violation> {
    found.sort_unstable();
    found.dedup();
    let mut violations: Vec<Violation> = Vec::new();
    for (line, rule) in found {
        match violations.last_mut() {
            Some(last) if last.line == line => last.rules.push(rule),
            _ => violations.push(Violation {
                line,
                rules: vec![rule],
            }),
        }
    }
    violations
}

#[cfg(test)]
mod tests {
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
        let source =
            source(&["fn f() {\r", "    if a {\r", "    }\r", "    c();\r", "}\r"]);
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
}
