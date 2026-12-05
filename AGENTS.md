# unclump

Command-line checker for Rust source that requires blank lines before and after multi-line statements ending with a block and before section comments, and can insert them with `--fix`. Built on tree-sitter, stable Rust, edition 2024. The specification is in `doc/`.

## Files

- `README.md`: short description of the repository, for human readers.
- `LICENSE`: the MIT licence. `Cargo.toml` names it in `license`.
- `doc/`: the specification and source of truth. `doc/README.md` lists the chapters: rules, command line (with code layout and required tests), dependencies, usage and release. The backlog is GitHub issues, not a file.
- `src/lib.rs`: `check` and `fix`, no I/O.
- `src/tests.rs`: the unit tests of `lib.rs`, with the Rust source as strings, as `doc/cli.md` › Tests lists.
- `src/main.rs`: argument parsing, directory search, output, exit codes and the safe write, using only `std`.
- `src/main/tests.rs`: the unit tests of `main.rs`, with files in a temporary directory.
- `script/`: check scripts. Run them from the repository root.
- `.rumdl.toml`: the rumdl settings for the Markdown check of `doc/`.
- `.github/ISSUE_TEMPLATE/` and `.github/pull_request_template.md`: issue and PR templates.
- `.github/VULNERABILITY_REPORT.yml`: the form for private vulnerability reports, in issue-form syntax.
- `.github/dependabot.yml`: weekly Dependabot PRs for the crates and the GitHub Actions (`doc/dependencies.md` › Updates).
- `.github/CODEOWNERS`: requests a review from @ahakkar on every PR, Dependabot's included.
- `.github/workflows/ci.yml`: CI on pushes to `main` and on PRs. The `rust` job builds and runs the tests with coverage in one step, then runs the format and line length checks, unclump on its own `src/` (`cargo run --locked -- src/`) and clippy, and skips them until `Cargo.toml` exists. The `spec` job runs `rumdl check` on the Markdown in `doc/`. Tool versions are pinned in its `env`.
- CodeQL default setup: scans the Rust code and the GitHub Actions workflows on pushes to `main` and on PRs. It is a repository setting with no file in the repo and no `uses:` line, so it's not a dependency under Dependencies below. Its alerts are on the Security tab.
- `.githook/pre-commit` and `.claude/hook/format-rust.sh`: format Rust files on commit and after Claude Code edits them. The pre-commit hook also runs `cargo run -q --locked -- --fix` on the staged `.rs` files in `src/` and stages the result.

## Commands

- Build: `cargo build`
- Run: `cargo run -- [--fix] [PATH ...]`
- Test: `cargo test`
- Coverage: `script/coverage.sh` runs the tests with cargo-llvm-cov and fails when line coverage of `src/` is under 90 %. `src/main.rs` is left out, because it only does argument parsing, file I/O and output. Extra arguments go to `cargo llvm-cov`: `script/coverage.sh --html` writes a report with each file's uncovered lines to `target/llvm-cov/html/index.html`. Branch coverage isn't measured for now, because it needs nightly Rust.
- Format: `cargo fmt` (90-character width from `rustfmt.toml`). Check: `cargo fmt --check`
- Line length check: `script/check-line-length.sh` (every tracked `.rs` file in `src/`, or the files given). rustfmt can't break comments and strings, so shorten those by hand.
- Lint: `cargo clippy --all-targets -- -D warnings`
- Markdown check: `rumdl check` checks the Markdown in `doc/` with the settings in `.rumdl.toml`, and `rumdl fmt` fixes what it can. It reports a line with more than one sentence but doesn't split it. After editing Markdown in `doc/`, run `rumdl fmt`, then `rumdl check`, and split any reported lines by hand.
- Release builds: don't build release binaries or run `cargo install` unless the user asks. Debug builds (`cargo build`, `cargo test`) are enough for checking work.

## Workflow

- Spec first: work follows the spec in `doc/`. If a planned change disagrees with it, a spec issue changes the spec first, and the later issues build on the changed spec. Or, one issue and PR can do both in separate commits: the spec change first, then the code that builds on it. If the spec and the built code disagree outside the issue's scope, report it instead of changing either.
- Explicit request only: work on an issue (branch, commits, push, PR) only when the user asks for that issue by number, for example with the `do-issue` skill or "do issue 12". That request covers its one branch, its commits, the push and one PR, nothing more. When it is done, don't pick up the next issue, and don't commit, push or open a PR for anything else, until the user asks again.
- Issues: the agent keeps the GitHub issue backlog with `gh`. Each issue is one slice or feature and names its spec sections and acceptance criteria. Bugs are issues too. Every issue belongs to a milestone.
- Branches: one branch per issue, named `<type>/<short-name>` (for example `feat/check-rules`, `fix/crlf-insert`). Never commit to `main` directly.
- Worktrees: a git worktree goes in `.claude/worktrees/<short-name>`, where `<short-name>` is the branch name without its `<type>/` prefix, for example `.claude/worktrees/check-rules` for `feat/check-rules`. `.gitignore` ignores that folder, and Claude Code's worktree tool uses it too. Never put a worktree in the scratchpad, `/tmp` or anywhere else outside the repository: a reboot or cleanup can delete it with its uncommitted work and leave a stale entry in `git worktree list`. The worktree checks out the issue's branch, not a detached HEAD: `git worktree add -b <type>/<short-name> .claude/worktrees/<short-name> main` makes the branch from an up-to-date `main`, and `git worktree add .claude/worktrees/<short-name> <type>/<short-name>` checks out a branch that already exists. Remove a worktree (`git worktree remove`) only when the user asks, for example after its PR is merged.
- Pull requests: the agent opens the PR with `Closes #<n>` and assigns it to @ahakkar as reviewer and assignee (`gh pr create --reviewer ahakkar --assignee ahakkar`). The user reviews it and merges it to `main` with a squash merge. The agent never merges.
- Review comments: when a commit fixes a PR review comment, push it, reply to the comment with the commit that fixes it, and resolve the thread. Leave comments that aren't fixed open.
- `main` always builds and passes its tests.
- Commit messages: `<area>: <what changed>` in lower case, for example `rules: add blank-before-comment`.
- Never force anything. Never rewrite git history and never force a change: no `git push --force` or `--force-with-lease`, no rebase, amend or reset of pushed commits, no `filter-repo` or similar, no `--no-verify`, and no bypassing branch protection or checks. If something can only be done by forcing it, stop and ask the user.
- Never run `git clean`. It permanently deletes untracked files (and ignored ones with `-x`), with no way to get them back. To drop a file, delete it by name after checking what it is.
- Questions: every question to the user is an actual question, phrased as one and ending in a question mark. Anything else is a note or a proposal, and is called that.

## Dependencies

Dependencies are crates (`[dependencies]`, `[dev-dependencies]` and `[build-dependencies]` in `Cargo.toml`, with their versions in `Cargo.lock`), tools installed with `cargo install`, Rust toolchains, components and targets (rustup), system tools (anything from `dnf` and so on) and GitHub Actions (`uses:` in `.github/workflows/`). The allowed crates are listed in `doc/dependencies.md`.

- Propose first: before any new dependency, version bump or removal, propose it to the user with the reason, the alternatives considered (including no new dependency) and its licence. Then wait for the user's confirmation.
- The user changes them: the user does every install, upgrade and removal. The agent never runs `cargo add`, `cargo remove`, `cargo update`, `cargo install`, `rustup` commands that install, update or remove anything, `dnf`, `pip`, `npm` or similar, and never adds or changes dependency entries in `Cargo.toml` or workflow `uses:` lines.
- Dependabot: a Dependabot PR is the proposal, and the user's merge is the confirmation. The agent never bumps anything itself, also not to make a Dependabot PR pass. A bump that needs code changes gets its own issue.
- Fetching is allowed: `cargo build`, `cargo test` and `cargo fetch` only download what `Cargo.toml` and `Cargo.lock` already declare.
- Existing tooling stays: rustfmt, clippy, cargo-llvm-cov, the check scripts, the hooks and CI stay as they are unless the user agrees to change them.

## Conventions

- Line length: only Rust files in `src/` have a limit, 90 characters (`rustfmt.toml` and `script/check-line-length.sh`). Other files, such as Markdown, scripts and config, have none.
- Markdown in `doc/` has one sentence per line, so diffs stay small.
- Unit tests go in their own file, as in rustc: the source file declares only `#[cfg(test)] mod tests;`, and the tests are in the `tests.rs` that module path points to, `src/tests.rs` for `src/lib.rs` and `src/<module>/tests.rs` for `src/<module>.rs`. No inline `mod tests { … }` blocks.
- Folder names are singular (`doc/`, `script/`). Names that a tool fixes stay as they are, for example `.github/workflows/`, `.github/ISSUE_TEMPLATE/`, `.claude/worktrees/` and `target/`.
- Doc comments: document a `pub` item with `///` when its name and signature leave something out (side effects, what `None` means, errors, panics, the spec section behind it). Skip trivial items. Comment private code only to explain why.
- No `unwrap()` or `expect()` outside tests without a comment giving the reason.
- No `unsafe` code.
- No real person names. Real people's names must never be used or mentioned anywhere in the project: files, code, tests, docs, commit messages, branch names, and all of GitHub (issues, pull requests, comments and reviews). Examples and test data use `Matti Meikäläinen` or `Maija Meikäläinen`, the common Finnish example names, which are allowed. GitHub usernames are allowed. If you find any other real person's name, stop all work right away and tell the user where the name is. Don't remove or change the name yourself.
