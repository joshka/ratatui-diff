# Agent Guidance

`ratatui-diff` is a reusable, backend-independent diff library. Host applications own terminal
events, filesystem access, repository operations, and review workflows.

Read [Rust conventions](docs/rust-conventions.md), [documentation](docs/documentation.md), and
[Rustdoc contracts](docs/rustdoc.md) when changing their respective surfaces. Use
[architecture](docs/architecture.md) for ownership, [testing](docs/testing.md) for evidence,
[compatibility](docs/compatibility.md) for dependency/MSRV changes, and
[releasing](docs/releasing.md) for publication, and the [docs site](docs/docs-site.md) for the user
guide at joshka.net/ratatui-diff. Deferred capabilities live in the
[roadmap](docs/roadmap.md).

Use jj, with a new described change for each independent review unit. Never create worktrees. Run
focused checks while iterating and `just check` before handoff. Fix warnings at their source. Use
nightly rustfmt and rumdl: prose wraps at 100 columns and tables remain aligned. Record reusable
maintainer feedback in its owning guide; keep this file as the map.

For visible changes, show labeled Betamax before/after images in commentary, the final handoff, and
the PR. Follow the
[visual evidence workflow](docs/testing.md#visual-evidence-during-development-and-review).

## GitHub Actions

GitHub Actions are locked in `.github/workflows/actions.lock`. After changing any `uses:`, run
`gh actions-lock` and commit both files. See `docs/github-actions.md`. Never edit or delete the
lockfile by hand.
