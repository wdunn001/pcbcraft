# Releasing PCBCraft

Maintainers cut a release by pushing a version tag. GitHub Actions builds every
platform package into a **draft** release; a human reviews the draft and publishes
it. Nothing goes live until that publish step. Artifact names and formats are
listed in [ci.md](ci.md); this page is the job order and checklist.

## Before you tag

1. Bump the workspace `version` in `Cargo.toml` on `main` and merge it with a green **CI result** on that commit.
2. Choose a tag `vX.Y.Z` or `vX.Y.Z-rc.1` that matches that version (the `verify` job rejects a mismatch).
3. The `draft` job generates release notes from commit subjects since the previous tag. Read and edit them on the draft release before you publish.

## Start the build

On the commit you want to ship:

```sh
git tag v0.1.0
git push origin v0.1.0
```

The [Release workflow](../.github/workflows/release.yml) runs on every `v*` tag push.

To rebuild an existing tag without moving it, use **Actions → Release → Run workflow** and pass the tag name (`workflow_dispatch`).

## Jobs in `release.yml`

Run order follows `needs:` links in the workflow file.

| Order | Job id | Workflow name | What it does |
| --- | --- | --- | --- |
| 1 | `verify` | Verify tag | Reads the tag (from the push or dispatch input), checks out that ref, and fails if the tag is not `vX.Y.Z` (optional suffix) or does not match `Cargo.toml`. |
| 2 | `dist` | Distributables | Calls [build-dist.yml](../.github/workflows/build-dist.yml) at the tag with signing enabled. Builds Linux (x86_64 and aarch64) packages, Windows MSI and zip outputs, macOS universal tarball and dmg, and the web zip. Uploads artifacts named `dist-*`. |
| 3 | `source` | Source archives | Builds `pcbcraft-<tag>-source.tar.gz` and `pcbcraft-<tag>-source-vendored.tar.gz`, uploads `dist-source`. |
| 4 | `draft` | Draft GitHub Release | Downloads all `dist-*` artifacts, adds version-less copies for permanent latest URLs, writes `SHA256SUMS.txt`, assembles `notes.md`, and runs `gh release create --draft` for the tag. |

The `draft` job needs `verify`, `dist`, and `source` to finish. A prerelease tag (suffix after the semver) is created as a GitHub prerelease.

## Pre-publish checklist (on the draft page)

Use the draft release page and the Actions run for the tag. Every item should be checkable before you click **Publish release**.

- **Version:** Tag name matches the workspace version (the `verify` job already enforced this; confirm on the draft title).
- **CI:** **CI result** was green on the tagged commit on `main` (open the commit on GitHub and check the required check).
- **Artifacts:** Every expected file is attached (Linux per arch, Windows, macOS, web zip, both source archives). Compare against the list in [ci.md](ci.md).
- **Checksums:** `SHA256SUMS.txt` is present. Verify at least one archive locally with `sha256sum -c SHA256SUMS.txt` (or equivalent) after download.
- **Notes:** Read the generated release notes; edit on the draft if needed before publish.
- **Signing:** Confirm whether Windows and macOS builds were signed in CI (repository signing secrets). Unsigned builds are expected until certificates are configured; see [ci.md](ci.md) and issue #100.

## Publish

When the checklist passes, open the draft release and choose **Publish release**. Package manager bumps (WinGet, Homebrew) are separate automation and are not part of this workflow until the owner records package ids and tokens on issue #107.

## When a tag build fails

1. Open the failed **Release** run for the tag on Actions and read the first failing job (`verify`, a `build-dist` matrix job, `source`, or `draft`).
2. Fix the problem on `main`, merge with green CI, delete the remote tag if it must move (`git push origin :refs/tags/vX.Y.Z`), retag the fixed commit, and push the tag again.
3. If the tag is correct but packaging failed transiently, use **Run workflow** with the same tag after the fix is on that commit (you may need to delete and recreate the tag so it points at the fix).

Old draft releases for a tag can be removed from the Releases page before re-running.

## See also

- [ci.md](ci.md) for CI jobs, artifact names, local packaging commands, and signing posture
- [CONTRIBUTING.md](../CONTRIBUTING.md) for the pull request and integration pipeline