//! Checks and fixes blank lines in Rust source, without I/O. See `doc/rules.md`.
//!
//! This library exists for the `unclump` binary and its tests, and isn't a stable API:
//! any release may change it. Use the `unclump` command instead, as the README
//! describes (`doc/cli.md` › Code layout).

use std::error::Error;
use std::fmt;

use tree_sitter::{LanguageError, Node, Parser, Tree};

/// Node kinds the rules rely on (`doc/rules.md` › Implementation notes).
const BLOCK: &str = "block";
const MATCH_BLOCK: &str = "match_block";
const LINE_COMMENT: &str = "line_comment";
const BLOCK_COMMENT: &str = "block_comment";
const SEMICOLON: &str = ";";
const ATTRIBUTE_ITEM: &str = "attribute_item";

/// A rule from `doc/rules.md`. The order of the variants is the order of
/// [`Violation::rules`] (`doc/cli.md` › Output).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[doc(hidden)]
pub enum Rule {
    /// `doc/rules.md` › blank-after-block.
    BlankAfterBlock,
    /// `doc/rules.md` › blank-before-block.
    BlankBeforeBlock,
    /// `doc/rules.md` › blank-before-comment.
    BlankBeforeComment,
}

impl Rule {
    /// The name used in the output, for example `blank-after-block`.
    pub fn name(self) -> &'static str {
        match self {
            Self::BlankAfterBlock => "blank-after-block",
            Self::BlankBeforeBlock => "blank-before-block",
            Self::BlankBeforeComment => "blank-before-comment",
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
#[doc(hidden)]
pub struct Violation {
    /// 1-based line number.
    pub line: usize,
    /// The rules that apply to the line, sorted and without duplicates.
    pub rules: Vec<Rule>,
}

/// What [`check`] found in one source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[doc(hidden)]
pub struct Report {
    /// The violations, sorted by line, one per line.
    pub violations: Vec<Violation>,
    /// 1-based lines of the `{` of the skipped blocks that get a warning, sorted and
    /// without duplicates: the innermost block around each syntax error
    /// (`doc/rules.md` › Limitations).
    pub skipped: Vec<usize>,
}

/// Why [`parse`] produced no syntax tree.
#[derive(Debug, PartialEq, Eq)]
#[doc(hidden)]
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
#[doc(hidden)]
pub fn parse(source: &str) -> Result<Tree, ParseError> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .map_err(ParseError::Language)?;
    parser.parse(source, None).ok_or(ParseError::NoTree)
}

/// Checks Rust source against the rules. Blocks that contain a syntax error are
/// skipped, and [`Report::skipped`] lists the ones to warn about.
///
/// # Errors
///
/// The errors of [`parse`].
#[doc(hidden)]
pub fn check(source: &str) -> Result<Report, ParseError> {
    let tree = parse(source)?;
    Ok(check_tree(&tree, source))
}

/// Inserts an empty line above each line that [`check`] reports, and returns the
/// result, or `None` if there are no violations (`doc/cli.md` › Fix behaviour).
/// Blocks with syntax errors are left alone, because `check` skips them.
///
/// # Errors
///
/// The errors of [`parse`].
#[doc(hidden)]
pub fn fix(source: &str) -> Result<Option<String>, ParseError> {
    let report = check(source)?;
    Ok(insert_blank_lines(source, &report.violations))
}

/// Inserts an empty line above each violation's line, from the bottom up so that
/// each insertion leaves the earlier offsets unchanged. The line ending is `\r\n` if
/// the source has one, and `\n` otherwise.
fn insert_blank_lines(source: &str, violations: &[Violation]) -> Option<String> {
    if violations.is_empty() {
        return None;
    }

    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };

    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(index, _)| index + 1))
        .collect();
    let mut fixed = source.to_owned();

    for violation in violations.iter().rev() {
        // A violation's line is where a node starts, so it is always in the source.
        if let Some(&start) = line_starts.get(violation.line - 1) {
            fixed.insert_str(start, newline);
        }
    }

    Some(fixed)
}

/// Runs the rules on every `block` in the tree without a syntax error, nested ones
/// included, and finds the innermost block around each error.
fn check_tree(tree: &Tree, source: &str) -> Report {
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    let mut cursor = tree.walk();

    'walk: loop {
        let node = cursor.node();

        if node.kind() == BLOCK && !node.has_error() {
            check_block(node, source.as_bytes(), &mut found);
        }

        if node.is_error() || node.is_missing() {
            skipped.extend(
                enclosing_block(node).map(|block| block.start_position().row + 1),
            );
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

    skipped.sort_unstable();
    skipped.dedup();
    Report {
        violations: group_by_line(found),
        skipped,
    }
}

/// The nearest `block` above the node, if any.
fn enclosing_block(node: Node) -> Option<Node> {
    let mut node = node.parent()?;

    while node.kind() != BLOCK {
        node = node.parent()?;
    }

    Some(node)
}

/// Compares the siblings of one block, skipping trailing comments. Each sibling is
/// kept with the row where it or its last trailing comment ends, so that a sibling
/// after a multi-line trailing comment touches only if its line starts with it.
fn check_block(block: Node, source: &[u8], found: &mut Vec<(usize, Rule)>) {
    let mut cursor = block.walk();
    let mut siblings: Vec<(Node, usize)> = Vec::new();

    for node in block.named_children(&mut cursor) {
        let end = end_row(node, source);

        match siblings.last_mut() {
            Some((_, previous_end))
                if is_comment(node) && *previous_end == node.start_position().row =>
            {
                *previous_end = end;
            }
            _ => siblings.push((node, end)),
        }
    }

    for pair in siblings.windows(2) {
        let ((a, a_end), (b, _)) = (pair[0], pair[1]);

        if b.start_position().row != a_end + 1 {
            continue;
        }

        let line = b.start_position().row + 1;

        if is_multi_line_block(a, source) {
            found.push((line, Rule::BlankAfterBlock));
        }

        if is_multi_line_block(b, source) && !is_comment(a) && a.kind() != ATTRIBUTE_ITEM
        {
            found.push((line, Rule::BlankBeforeBlock));
        }

        if is_comment(b) && !is_comment(a) {
            found.push((line, Rule::BlankBeforeComment));
        }
    }
}

/// Whether the node ends with a block and spans more than one row.
fn is_multi_line_block(node: Node, source: &[u8]) -> bool {
    node.start_position().row < end_row(node, source) && ends_with_block(node)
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
mod tests;
