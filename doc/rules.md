# Rules

## Terms

- **Block**: a tree-sitter `block` node.
  This covers function and method bodies, closures with braces, `if`/`else` branches, loop bodies, `match` arms written as blocks, `unsafe`/`async`/`const` blocks, labelled blocks and the `else` of `let … else`.

- **Sibling**: a named child of a block.
  A sibling is a statement (`let_declaration`, `expression_statement`, a nested item, `attribute_item`), a comment (`line_comment`, `block_comment`) or the block's final expression.

- **Trailing comment**: a comment that starts on the row where the sibling before it ends, as in `x += 1; // why`.
  It belongs to that sibling, and pairing skips it.

- **Touching**: sibling *B* comes right after sibling *A* and starts on the row after *A* ends, so there is no line between them.
  If *A* has trailing comments, *A* ends where the last of them ends.
  So a sibling that starts on the last row of a multi-line trailing comment, as in `} /* one` followed by `*/ c();`, isn't touching, and a line that a rule flags always starts with the sibling.

- **Ends with a block**: start at the statement and keep moving to its last child, skipping a final `;`.
  If that reaches a `block` or `match_block` node, the statement ends with a block.

  | Statement | Ends with a block |
  |---|---|
  | `if … { … } else { … }` | yes |
  | `let x = match y { … };` | yes |
  | `let Some(v) = o else { … };` | yes |
  | `let f = \|x\| { … };` | yes |
  | `loop { … }`, `unsafe { … }`, `fn inner() { … }` | yes |
  | `let s = S { … };` (struct literal) | no |
  | `items.iter().for_each(\|x\| { … });` | no, ends with `)` |
  | `let v = vec![ … ];` | no, macro |

The rules only compare siblings in the same block.
Every block in the file is checked, including nested ones.

## blank-after-block

This rule matches SA1513 and IDE2003.

A statement that ends with a block and spans more than one line needs a blank line after it, unless it is the last sibling in its block.

It is a violation when statement *A* ends with a block, spans more than one row, and the next sibling *B* is touching it.
The blank line goes above *B*.

```rust
if let Restore::To(offset) = restore {
    area = area.vertical_scroll_offset(offset);
}
let ctx = ui.ctx().clone(); // ← needs a blank line above
```

Because of the more-than-one-line condition, `let x = if a { 1 } else { 2 };` doesn't count.

## blank-before-block

Neither StyleCop nor Roslyn has this rule.
It matches `@stylistic/padding-line-between-statements` from ESLint Stylistic with `{ blankLine: "always", prev: "*", next: "multiline-block-like" }`, except that a comment or attribute directly above the statement exempts it.

A statement that ends with a block and spans more than one line needs a blank line before it.
There are three exceptions: it is the first sibling in its block, it follows a comment, or it follows an `attribute_item`.

It is a violation when statement *B* ends with a block, spans more than one row, and is touching the sibling *A* before it, where *A* is neither a comment nor an `attribute_item`.
The blank line goes above *B*.

```rust
let ctx = ui.ctx().clone();
if ctx.will_discard() { // ← needs a blank line above
    …
}
```

- A comment above *B* describes it, and blank-before-comment already puts a blank line above the comment.
  Only a comment that isn't trailing exempts *B*: pairing skips trailing comments, so `x(); // why` followed by `if … {` is a violation.
- An `attribute_item` above *B* belongs to *B*.
- When *A* also ends with a block and spans more than one row, blank-after-block flags the same line, which is reported once with both rule names.
- As in blank-after-block, `let x = if a { 1 } else { 2 };` doesn't count.

## blank-before-comment

This rule matches SA1515.

A comment needs a blank line before it.
There are three exceptions: it is the first sibling in its block, it follows another comment, or it is a trailing comment.

It is a violation when comment *B* is not trailing, the sibling *A* before it is not a comment, and *B* is touching *A*.
The blank line goes above *B*.

```rust
restore = Restore::To(stored_offset);
// Hides this pass, …   ← needs a blank line above
ctx.request_discard("scroll position restore");
```

Doc comments (`///`) inside a block count as comments for this rule.

## Exempt by construction

These cases need no special handling, because they are never two siblings next to each other in a block:

- the first line after `{` and the last line before `}`
- `match` arms (children of `match_block`, not `block`)
- braces of struct literals, closure arguments, macro calls and patterns
- items at module, `impl` and `trait` level

## Example

In the `document_view` function that led to this tool, exactly eight lines get flagged.
The line numbers count from the `///` line above the function:

- 17 `if let Restore::To(offset) = restore {`, after `let mut area = …;`: blank-before-block
- 21 `// The offset in logical pixels…`, after the `if let Restore::To` block: blank-after-block and blank-before-comment
- 44 `let ctx = ui.ctx().clone();`, after the `match` statement: blank-after-block
- 45 `if ctx.will_discard() {`, after `let ctx = …;`: blank-before-block
- 50 `// Hides this pass…`, after `restore = Restore::To(…);`: blank-before-comment
- 53 `if !ctx.will_discard() {`, after `ctx.request_discard(…);`: blank-before-block
- 58 `if position != tab.scroll.get(tab.mode) {`, after `restore = Restore::Done;`: blank-before-block
- 62 `let shown = ShownView {`, after the `if`/`else if`/`else` chain: blank-after-block

The following are not flagged: the `let (offset, position, stored_offset) = match tab.mode {` statement, because the comment above it comes right before it; the comment that is first in the `if ctx.will_discard()` branch; the line after the `let mut restore = …` method chain (it ends with `)`); and `ui.data_mut(…)` after the struct literal.

## Limitations

- tree-sitter doesn't parse inside macro token trees.
  Code inside `macro_rules!`, `tokio::select!`, `quote!` and similar macros isn't checked.
- Blocks that contain a syntax error (`has_error()`) are skipped, so a half-edited file is never misread.
  None of a skipped block's siblings are compared.
  Blocks nested inside it that have no error themselves are still checked.
- `has_error()` is true for every block that encloses an error, so a skipped block gets a warning only if it is the innermost block around an error: an `ERROR` or missing node whose nearest enclosing `block` is this one.
  The warning gives the line of the block's `{`.
  An error outside every block skips nothing and gives no warning.
- Items at module, `impl` and `trait` level aren't checked in version 1.

## Implementation notes

- The grammar may include the trailing newline in a `line_comment`'s range, which puts its end on the next row.
  Take a node's end row from its last byte that isn't `\n` or `\r`.
- The rules rely on these node kinds: `block`, `match_block`, `line_comment`, `block_comment`, `;`.
  A grammar upgrade that renames one would break the rules without any error, so the tests must cover each kind.
