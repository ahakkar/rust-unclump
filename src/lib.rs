//! Checks and fixes blank lines in Rust source, without I/O. See `doc/rules.md`.

use std::error::Error;
use std::fmt;

use tree_sitter::{LanguageError, Parser, Tree};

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
