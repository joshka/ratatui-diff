# Releasing

Release-plz prepares version/changelog PRs and publishes after review and merge. The release job
first calls reusable CI for the main revision, then uses the `crates-io` environment and OIDC. No
crates.io token is stored in project configuration. Hosted prerequisites must be checked separately
before authorizing publication.

## Required evidence

The `CI / required` aggregate fails unless formatting, Linux/Windows/MSRV tests, stable/beta Clippy,
documentation/package checks, policy checks, semver checks, and terminal acceptance all succeed.
macOS tests are [optional](github-actions.md#how-ci-gates-merges). Tests include all features, doc
tests, and default-disabled builds. Terminal acceptance downloads Betamax 0.6.0 with a verified
digest, runs the viewer scenarios, rebuilds with `syntax`, and runs its interaction tape. Failure
diagnostics upload with `always()`. See [testing](testing.md).

Release PRs created with `GITHUB_TOKEN` do not trigger ordinary pull-request workflows. The release
workflow explicitly dispatches `ci.yml` on the returned PR branch. Verify the successful check
belongs to the current PR head before merging; a dispatch request alone is not passing evidence. Run
`just check`, `just msrv`, and package validation as described in the testing guide, and record
which checks CI covers and which are pending. Performance measurements are evidence with scoped
fixtures, not absolute shared-runner release gates; see [performance](performance.md).

Syntax is optional but distributable assets add obligations: retain `LICENSE-syntax-assets.txt`,
check default-disabled and enabled packages, and review the documented native Oniguruma build
requirement for `syntax` and narrow dependency-audit exception. See
[syntax styling](syntax-styling.md).

## Hosted readiness audit

Read-only GitHub API and crates.io inspection on October 9, 2026 found the following; a recheck on
October 17, 2026 found the same state. Recheck before release; these observations are not permanent
guarantees or authorization to change settings.

| Prerequisite                      | Verified state                                                                  | Required follow-up                                                                                                          |
| --------------------------------- | ------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| Public repository and main branch | `joshka/ratatui-diff`, default branch `main`                                    | Confirm release revision and version                                                                                        |
| Required check protection         | Rulesets API returned `[]`; main protection API returned “Branch not protected” | Require `CI / required` through a main ruleset or protection                                                                |
| Auto-merge                        | Repository API reports `allow_auto_merge: false`                                | Enable if using the planned auto-merge flow                                                                                 |
| `crates-io` environment           | Exists; no protection rules or deployment branch policy; admin bypass enabled   | Configure reviewed protection and branch restrictions                                                                       |
| Trusted publisher                 | Workflow has `id-token: write` and environment `crates-io`                      | Verify crates.io owner-side publisher matches repository, `release-plz.yml`, and environment; not verified by GitHub config |
| Private vulnerability reporting   | API reports enabled                                                             | Keep enabled                                                                                                                |
| Published baseline                | Registry script returned `0.0.0`                                                | Inspect the published crate and intended first substantive release; do not treat this as an absent baseline                 |
| README media bootstrap            | `media-v1` release includes unified/split/whitespace PNG images and viewer GIF  | Verify displayed URLs and images before changing README                                                                     |

The repository workflow and media release are configured, but branch and environment protection
remain pending. This audit did not publish a crate, change hosted settings, or test trusted
publishing credentials. An authenticated crates.io owner must verify the publisher configuration.

## Release media

README shows static screenshots so readers control their pace. They are the documentation site's
figures at `https://www.joshka.net/ratatui-diff/assets/`, so they match the current look without a
README change. Published crates link to the same URLs: don't rename or remove `hero.png`,
`inline-syntax.png`, `split.png`, or `tour.gif`. The older `media-v1` release stays for the README
of crates published before this change. Keep tapes and original textual fixtures tracked.

Subsequent releases call the media workflow with release-plz's tag, check out that tag, generate
media, and upload it there. Capture failure leaves a published crate intact; repair by rerunning the
media workflow for the existing tag. Pin Betamax, theme, dimensions, and deterministic inputs. The
release capture uses 1440×720 pixels, 22-pixel JetBrains Mono, and Aardvark Ink. The optional GIF
holds each view for five seconds and hides transitions; captions explain features independently of
key bindings.

The [documentation site](docs-site.md) commits no generated images: its workflow replays the tapes
against the viewer built from the same revision and deploys every push to `main`. A future
ratatui.rs link is outside this repository.
