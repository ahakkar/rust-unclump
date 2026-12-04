# Release

A release publishes a new version of the crate on crates.io and tags it in git, so each published version can be traced to the commit it was built from.
The user makes every release.
When asked, the agent opens the version bump PR and gives the commands, but it doesn't publish or tag.

## Steps

1. A PR bumps `version` in `Cargo.toml` and in `Cargo.lock`, and the user merges it.
   `cargo build` updates the version in `Cargo.lock` after `Cargo.toml` changes.

2. On an up-to-date `main` with a clean working tree, the user runs `cargo publish --dry-run` and then `cargo publish`, with their own crates.io token.

   ```sh
   git switch main
   git pull --ff-only
   git status --short   # prints nothing
   cargo publish --dry-run
   cargo publish
   ```

   `cargo publish` refuses to publish from a dirty working tree, and the step doesn't override that with `--allow-dirty`.

3. The user makes an annotated tag `v<version>`, for example `v0.1.0`, on the commit that `.cargo_vcs_info.json` in the published crate names ([below](#finding-the-published-commit)), and pushes it.

   ```sh
   git fetch origin
   git tag -a v<version> -m "unclump <version>" <commit>
   git push origin v<version>
   ```

## Finding the published commit

`cargo publish` writes `.cargo_vcs_info.json` into the `.crate` file.
Its `git.sha1` is the commit the crate was built from.
Without a `dirty` flag, the crate is exactly that commit.
To read it from the crate on crates.io:

```sh
curl -sSfL https://crates.io/api/v1/crates/unclump/<version>/download \
  | tar -xzO unclump-<version>/.cargo_vcs_info.json
```

The tag goes on that commit, even if `main` has moved on since.
If the file has a `dirty` flag, the crate doesn't match any commit exactly, and the tag gets a note below.

## Tags are never moved

A tag is never moved or deleted once it has been pushed, in line with the rule never to force anything.
Other clones and tools may already have fetched it, and a moved tag would make the same name mean two different commits.
A tag on the wrong commit stays where it is and gets a note in this chapter, below.

## Tag notes

None so far.
