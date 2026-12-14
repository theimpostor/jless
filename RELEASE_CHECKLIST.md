## Release checklist

1. Update the version in `Cargo.toml` and run `cargo build` to refresh `Cargo.lock`.
2. Move the unreleased changes in [CHANGELOG.md](./CHANGELOG.md) under the
   new version and release date.
3. Run `cargo fmt --all --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings`,
   `cargo test --locked`, and `cargo test --locked --all-features`.
4. Commit the changes. Once CI passes, tag the release as `vX.Y.Z` and push
   the tag to the fork.
5. Download the Linux and macOS archives from the release workflow. Test
   the binaries, then attach the archives and release notes to the GitHub release.
