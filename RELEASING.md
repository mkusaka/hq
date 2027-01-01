# Releasing rhq

Pushing a `vMAJOR.MINOR.PATCH` tag runs the [release workflow](.github/workflows/release.yml). It uploads the tagged source to a draft GitHub Release, builds bottles for Apple Silicon on macOS Sequoia and Tahoe, publishes the release, generates `Formula/rhq.rb` from the published assets, and dispatches `update-formula` to [mkusaka/homebrew-tap](https://github.com/mkusaka/homebrew-tap). The tap workflow creates or updates the formula and pushes directly to `main`; no PR is required. On other platforms, including Intel Macs, the formula builds from source using Homebrew's Rust and the committed `Cargo.lock`. Releases are immutable, so `v0.0.1` cannot gain bottles; they start with the next version.

## One-time setup

In `mkusaka/rhq`, open **Settings → Environments**, create `homebrew-tap`, and add the environment secret `HOMEBREW_TAP_TOKEN`. Use a fine-grained GitHub personal access token scoped to **`mkusaka/homebrew-tap` only**, with repository **Contents: Read and write** for `repository_dispatch`. The release workflow uses the built-in `GITHUB_TOKEN` for the `rhq` release itself.

## Cut a release

Update `Cargo.toml` and `Cargo.lock` before tagging. Start from a clean, up-to-date `main` with passing CI:

```sh
tag=v0.0.4
git tag -a "$tag" -m "rhq ${tag#v}"
git push origin "refs/tags/$tag"
```

Check the **Release** run in `mkusaka/rhq` and the **Update Formula** run in `mkusaka/homebrew-tap`. A successful dispatch only means GitHub accepted the event; check the tap run for the actual push. If an update fails, fix the issue and rerun the release workflow for that tag. It computes the formula checksums from the existing published assets on retries. Do not replace a published asset; cut a new version for source changes.

## Verify the tap

```sh
brew tap mkusaka/tap
brew update
brew trust --formula mkusaka/tap/rhq  # Homebrew 6 or newer
brew fetch mkusaka/tap/rhq
brew install mkusaka/tap/rhq  # use `brew upgrade` if already installed; should pour a bottle
brew test mkusaka/tap/rhq
"$(brew --prefix mkusaka/tap/rhq)/bin/rhq" --version
```

On the first release, add `rhq` and `brew install mkusaka/tap/rhq` to the tap README separately. The automatic update only writes the formula.
