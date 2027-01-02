# Continuous integration and releases

## Getting started

On [wdunn001/pcbcraft](https://github.com/wdunn001/pcbcraft), push your branch
and open a pull request against `main` (never push to `main`). A branch push
alone does not satisfy review; the green **CI result** check on the pull request
commit is the required proof. Link that Actions run in the pull request body. A
local run of the same commands is optional. Clone and first-run steps:
[getting-started.md](getting-started.md).

## The pipeline (`.github/workflows/ci.yml`)

Every job runs one `cargo xtask` command or one build, so a failure reproduces
with the same command. Every job of a pull request
runs on a GitHub-hosted runner, not on the project's own machines. They are free for a
public repository. GitHub limits how many jobs of one account run at once.

On `main` the light jobs (Lint, Clippy, Licenses, Check (wasm), the E2E gate and Site) are
hosted too, and save the caches pull requests read. The heavy jobs (Unit tests, E2E
shards, Build) use the label `pcbcraft-main-heavy`, and change detection and the final
result use `pcbcraft-main`. Both labels belong to self-hosted runners reserved for
`main`. If those runners are offline, the jobs of `main` queue until they return.
The gate runs on pull requests, on pushes to `main`, in the merge queue and on
manual dispatch. A new push to a pull request cancels its older run. Runs on
`main`, in the merge queue and by hand are never cancelled. Every commit on
`main` keeps its own result. The deploy (see below) waits for it.

A draft pull request runs Changes, Lint and the result job, nothing else. Every other
job waits until the pull request is marked ready, so a change nobody has approved yet
leaves the runners to the ones about to merge. A green draft run is not a full pass. The first job, **Changes**, lists the files the change
touches. When only Markdown, `docs/`, licence files or issue templates changed,
the Rust jobs are skipped on a pull request. Lint still runs.

**Licenses and advisories** runs on a pull request only when a `Cargo.toml`,
`Cargo.lock`, `deny.toml` or `ci.yml` changes. It runs on every run of `main`, the
merge queue and manual dispatch. The nightly "Security advisories" job catches
advisories published without a code change. The unit tests do not wait for this
job; a failure still fails **CI result**.

The two native builds (Linux and Windows x86_64) do not run on pull requests. A
change that only breaks a release link shows on `main`. To check one before the
merge, run the workflow by hand on the branch. The **Site** job runs
when `site/`, `docs/` or `ci.yml` changed. The last job, **CI result**, always
runs, fails if any job failed or was cancelled, and is the one required check.
A skipped job does not fail it.

| Stage | Job | Command | What it enforces |
| --- | --- | --- | --- |
| 0 | Changes | a shell step, then on pull requests `cargo xtask ci-select` | Decides which of the other jobs run and which tests (see below) |
| 1 | Lint | `cargo update --workspace --locked`, then `cargo xtask lint` (add `--json` for a per-step result array), then on pull requests `cargo xtask changeset require` | No committed conflict markers, a current `Cargo.lock`, every workflow file parses and every `needs:` names a job, the CI/CD pipeline contract (`ci-contract`, issue #41), rustfmt, workspace lint policy, crate dependency layers, the documentation standard (`docs check`), the English user guide (`guide-check`), the text catalog (`strings check`), and tooltip text (`tooltips --strict` over the UI crate and the catalog; exemptions in `crates/ui-egui/tooltip-exemptions.txt`). Then the change file rule (see below) |
| 1 | Clippy | `cargo xtask clippy` | Clippy with `-D warnings` on all targets |
| 1 | Licenses and advisories | `cargo xtask deny` | `deny.toml`: licence allow list, RustSec advisories, yanked crates, unknown sources. On pull requests only when dependencies, the policy or `ci.yml` change |
| 2 | Unit tests | `cargo xtask test --without-stories` | The tests of this run with cargo-nextest (profile `ci`, JUnit report uploaded) except the `ui-egui` stories, which the E2E job runs; doctests, the standalone `examples/datasheet-spike` harness (issue #368), and when `Plan::runs_shots_harness` in `xtask/src/ci_select.rs` is true, `pcbcraft-ui-egui` shot harness tests (`--features shots`, `WGPU_BACKEND=vulkan`, one test thread), including `shots::docs` |
| 3 | Check (wasm) | `cargo xtask wasm-check`, `cargo xtask wasm-deps` | The browser crates check for wasm32, wasm clippy blocks `std::time` clocks; the portable crates pass `cargo check` for wasm32 and the shared library revision is reported |
| 3 | Build (wasm) | `cargo xtask wasm-bundle`, `cargo xtask sim-wasm` | A simulation transient runs as wasm under node. Trunk release build with hashed file names, without wasm-opt (see below), then the headless first-frame smoke. Uploads `web-dist` |
| 3 | Build (Linux x86_64) | `cargo build --release --locked -p pcbcraft -p pcbcraft-cli` | The desktop app and CLI link. Runs on `main`, in the merge queue and on manual dispatch. Uploads `linux-x86_64` |
| 3 | Build (Windows x86_64) | `cargo xwin build --release --locked --target x86_64-pc-windows-msvc -p pcbcraft -p pcbcraft-cli` | Cross-compiled on a Linux runner. Runs on `main`, in the merge queue and on manual dispatch, after the unit tests pass. Uploads `windows-x86_64` |
| 4 | E2E shard 1, 2 | `cargo xtask e2e --shard k/n` | The `ui-egui` `a_newcomer_*` stories and the walk of every page, with cargo-nextest (see below) |
| 4 | E2E | `cargo xtask e2e --gate` | Every shard passed, every required slow E2E test ran, and the control coverage gate over their logs. A test over its time budget is a warning |
| - | Time limits | `cargo xtask time-limits` | Every test step within its time limit. Not on pull requests, not part of CI result, and it does not fail the run |
| - | Site | the `npm run` checks in `site/` | Contrast, features, changelog reader, docs map, Astro check, build, links, content security policy, and a browser accessibility check |
| - | CI result | none | The single required check |

The unit tests, the E2E shards and the two wasm jobs wait only for Changes. The
Linux build waits for Lint and Clippy. A Lint or Clippy failure fails **CI
result** whatever the tests say. The jobs run side by side
instead of one stage after the other. The "stage" numbers are a reading order,
not a chain. The wasm work is two jobs (Check and Build) so the dev-profile checks
run while the release bundle compiles. The browser smoke runs once, in Build
(wasm), on the bundle it uploads.

The Rust jobs in `ci.yml` and `nightly.yml` share their setup through the composite
action `.github/actions/rust-setup`: window system packages (`packages` adds more),
a job private cargo home, and the Rust toolchain (`toolchain`, `components`,
`targets`). Change the pinned Rust version there, in `rust-toolchain.toml` (which gives a local
build with rustup the same compiler and lints) and in the workflows that do not
use the action (`cd.yml`, `release.yml`, `build-dist.yml`). Those check out an older commit
or a tag that may not contain the action. Two jobs on one runner
cannot rewrite each other's registry, because each has its own cargo home. The unit and E2E jobs move the build output
to a larger disk when the runner's work folder is small.

### Caches on the runners

The Rust cache key hashes the installed toolchains and every `CARGO_*`, `RUST*` and compiler variable, so two runners that differ in any of them cannot share a cache, and only runs on `main` save one. A hosted runner and a self-hosted one never share: the key differs, and so does the compression, which the Actions cache treats as another cache. So the unit, E2E and web build jobs of a pull request compile their dependencies themselves, and the list of controls touched on `main` is saved by a hosted job because a hosted job looks it up. Every runner container must therefore carry the same set. Set the job and test thread counts nowhere: cargo and the test harness read the container's processor limit. The containers set `PCBCRAFT_ONE_TOOLCHAIN=1`, and the Rust setup action then removes every toolchain but the pinned one.

The containers also compile through sccache, with a size cap, in a directory on the host. Runners reserved for `main` and runners that build pull requests mount different directories, so nothing a pull request compiles reaches a build of `main`. The deploy and coverage jobs set `RUSTC_WRAPPER` to empty and compile from source.

### Duration and cache tracking

Each job in `ci.yml` (except CI result), and each self-hosted job in `nightly.yml`,
ends by writing one line to its step summary: how long it took and whether the Rust
cache was an exact hit (`.github/actions/job-summary`). The time runs from the
job's first step, so it leaves out the queue wait and the cache save after the last
step. "No exact hit" covers both a miss and a partial restore from an older key.

`scripts/ci-job-durations.sh` reports the median duration and median queue wait of
each job over recent runs, from the GitHub Actions API (`gh` signed in, one request
per run read):

```sh
scripts/ci-job-durations.sh                     # last 20 completed CI runs
scripts/ci-job-durations.sh -e push -b main     # runs of main only
scripts/ci-job-durations.sh -w nightly.yml -n 10
```

### Web bundle: with and without wasm-opt

wasm-opt took about half an hour of the pull request job and tells the pull request
nothing: the job exists to show that the app builds for wasm32 and starts. So
`cargo xtask wasm-bundle` builds a quick bundle by default: the `wasm-quick` cargo
profile (no LTO) and wasm-opt off. The result is large and is never shipped.

`cargo xtask wasm-bundle --optimize` (or `PCBCRAFT_WASM_OPT=1`) builds what
`apps/pcbcraft-web/index.html` describes: the `wasm-release` cargo profile (size
tuned, fat LTO, one codegen unit) and wasm-opt. A plain `trunk build --release` in
`apps/pcbcraft-web` does the same, so the deploy workflow needs no change. The
nightly job "Web bundle (optimized)" runs the optimized path every night so it
cannot rot. To change the optimized settings, edit the rust link in `index.html`
and keep the `OPTIMIZED_ATTRS` constant in `xtask/src/main.rs` equal to it: the
quick build swaps that text, and fails with a message when it is not found.

Local equivalents: `cargo xtask lint` for the Lint job. `cargo xtask ci` runs the
layer check, lint policy, rustfmt, Clippy, tests, the wasm check and bundle, and
the two documentation checks. It does not run `deny`, `e2e`, `strings check`, the
site checks or the Windows build. Run those commands on their own when your
change needs them.
The wasm jobs need `trunk`, `node` and the `wasm32-unknown-unknown` target; the
Windows job needs `cargo-xwin`, `clang` and `lld`.

The Windows binary is linked with `/STACK:16777216`, emitted by
`apps/pcbcraft/build.rs`. Windows fixes the main thread's stack at link
time and the MSVC default is 1 MiB. The window runs on that thread. The
app needs more than that to start. `.cargo/config.toml` raises
`RUST_MIN_STACK` to the same figure. That covers test and spawned threads
but never the main thread of a linked executable. The figure is reserved
address space. It is committed a page at a time and costs no memory.

The unit and e2e jobs build far more than the others. Every test binary is
linked. Where the work disk has under 20 GB free, they point
`CARGO_TARGET_DIR` at `/tmp` on the runner. On the container hosts that is
the big overlay rather than the small work mount.

This used to be done by replacing `target` with a symlink. The cache
restore that runs after it writes a real `target` directory and threw the
symlink away. The build went back to the small disk. The linker died of
no space. An environment variable survives the cache restore.

Nothing in CI runs the Windows binary. The job cross-compiles and uploads
it. A failure that only shows when the executable starts on Windows is
therefore not caught here.

Trunk downloads `wasm-opt` (binaryen) on first use, and only for an optimized build. The version is pinned in
`apps/pcbcraft-web/Trunk.toml` under `[tools]`, and the wasm job restores
trunk's tool cache (`~/.cache/trunk`) with `actions/cache`, keyed on that
version, so a run does not depend on the download. Change the pin and the
cache key follows. Any workflow that runs trunk should restore the same cache.

`wasm-deps` compares the `craft-libs` revision in `Cargo.toml` with a sibling
checkout (`../solidcraft`, or the path in `SOLIDCRAFT_DIR`) and prints a warning
when they differ. It skips the comparison quietly when that checkout is absent.

## Time limits do not block

Hosted runners differ in speed, so a wall-clock limit can fail good code. No time
limit blocks a merge:

- A test notes a step over its limit with `pcbcraft_clock::time_limit`. The test
  passes. The test job prints one warning per step, on pull requests and on `main`.
- The E2E gate warns about a page walk or configuration proof test over its budget
  of 90 or 120 seconds (`xtask/src/e2e_budget.rs`). It still fails when a
  required one did not run.
- The job **Time limits** (`cargo xtask time-limits`) reads what the test jobs
  left and fails on every overrun. It runs on `main`, the merge queue and manual
  dispatch. It is not part of **CI result**, and `continue-on-error` keeps the
  run's conclusion unchanged. A red Time limits job is a speed report to follow up.
  It does not run on pull requests, where any failed check holds a merge back.
- A hung test is still stopped, and fails, after ten minutes
  (`terminate-after` in `.config/nextest.toml`; the routing benchmarks have
  fifteen). Waits for a worker or another program inside a test also still fail.
- `cargo xtask bench` and `cargo xtask board3d-bench` fail on their limits.

Write a new limit with `time_limit`, never as an assertion. Whether the code did
the right thing stays an assertion.

## Changelog and release notes

Every pull request adds exactly one change file under `.changes/`, named after its branch (format in `.changes/README.md`). The step "Require a change file" in the Lint job runs `cargo xtask changeset require` on pull requests. It fails a pull request that changes the app, the engine or the site and adds none. It also fails when a change file the pull request adds does not parse. A pull request carrying the `docs-only` label is exempt, as is one that changes documentation only.

The step checks only that a valid file is there. You run the stricter rules yourself with `cargo xtask changeset check`: exactly one change file, the `docs` list names only files the pull request changes, and a user visible change carries a documentation change or a `docs: n/a: <reason>` line of at least 20 characters. A pull request that lists a documentation file it did not change is sent back in review.

The site builds its Changelog page from those files. `site/src/lib/changelog-core.js` reads them, keeps the entries marked `user_visible: true` and sorts them newest first. The date and the pull request number come from the git history of the file, so the site and release jobs check out the full history. Files moved to `.changes/released/` by `cargo xtask changelog --version X` are still listed, so the history stays complete.

The `publish-native` job in `cd.yml` writes the same entries into the notes of the `main-latest` release with `site/scripts/release-notes.mjs`. It lists the entries added since the commit named in the previous notes. `npm run test:changelog` in `site/` tests the reader and the notes.

### xtask stays small

`xtask` depends on no crate of the app beyond the clock and the text catalog, so `cargo xtask <job>` starts quickly in every job. The tasks that need the engine or the file formats live in `xtask/data` (package `xtask-data`): the sample projects, the compliance list check and the registry fixture check. `cargo xtask` runs that program for them.

## Nightly and off the pull request path

These checks do not run per pull request. They run in `nightly.yml`, each with
its own `cargo xtask` command:

- Coverage: `cargo xtask coverage` (see below)
- Accessibility: `cargo xtask a11y` ([accessibility.md](accessibility.md))
- Localization: `cargo xtask i18n`
- Test standards: `cargo xtask test-standards`
- Minimum Rust version: `cargo xtask msrv`
- UI screenshots: `cargo xtask screenshots --out target/screenshots`

### Each test runs once

The `ui-egui` stories (`a_newcomer_*`, the `e2e_audit_walk_*` shards and the configuration-folder proof tests in `e2e/config_proof.rs`) run in the E2E jobs only. The unit job runs every other test of the run, and `cargo xtask test` without the flag still runs everything, which is what to do before a push. The unit job writes the list of every test the run must run, and each test job writes the list of the tests its JUnit report says ran. **CI result** fails unless the lists of tests that ran, taken together, equal that list.

### What a pull request runs

Runs of `main`, the merge queue and manual dispatch run every test and every job. The nightly run measures coverage over every test. A pull request runs what `cargo xtask ci-select` chooses from the files it changes (`xtask/src/ci_select.rs`, which also has the tests of these rules):

| Changed path | What runs |
| --- | --- |
| Documentation except `docs/guide/` and `docs/shots/` | No Rust job |
| `docs/guide/` or `docs/shots/` | The unit job and shot harness (`Plan::guide`). No stories unless something else selects them |
| A manifest, the lock file, `.github/`, `.config/`, `xtask/`, `vendor/`, `examples/`, `assets/`, any path outside a package and `site/` | Everything |
| The `doc`, `geom`, `clock` or `text` crate | Everything |
| Another crate or app | Its tests and those of every package that depends on it. Every story when the app depends on it |
| An integration test file (`tests/*.rs`) | That package's tests |
| A `ui-egui` source file listed in `STORY_MAP` | The story modules listed for it, and the smoke set (`shell`, `audit`, `a11y_gate`, `i18n`) |
| A story file under `ui-egui/src/e2e/` | That module and the smoke set. `mod.rs`, `support.rs` and `audit.rs` run every story |
| Any other `ui-egui` file | Every story |
| `site/` | The Site job, and the `text` and `xtask` tests |

The wasm jobs run only when the change reaches what the web app is built from. Lint and Clippy always run over everything.

When only some stories run, the control coverage gate adds the controls that the last run of `main` touched, saved in the Actions cache. When there is no such list, every story runs. Story modules changed on `main` since that list was made run too. A new control still needs a story in the modules that run.

Add the label `full-ci` to a pull request to run everything from its next push.

A selection can miss a break that a story in another module would have found. It then shows on `main`, where every story runs.

## Coverage gate

`cargo xtask coverage` is the local twin of the `Coverage` job: it needs
`rustup component add llvm-tools` and
`cargo install --locked cargo-llvm-cov --version =0.9.1` (Apache-2.0 OR MIT,
run as a test tool only). It runs the workspace tests with nextest, writes
`target/coverage/lcov.info`, `target/coverage/html/` and `target/coverage/summary.md`
(the per-crate table), and applies two checks:

- **The bar:** workspace line coverage of at least 70% (`gate.minimum_lines` in `ci/coverage.json`). The starting measurement was 85.9%, so the bar is on the whole workspace. The file also supports `"mode": "patch"`, which checks that the lines a pull request adds are covered at the minimum (pass `--base REF`).
- **The ratchet:** no crate may fall more than 0.5 points below its entry in `ci/coverage-baseline.json`. After a change that raises coverage, run `cargo xtask coverage --bless` and commit the new baseline so the gain cannot be lost. Raise the 70% bar in `ci/coverage.json` as the baseline allows.

Line coverage counts instrumented lines only; blank lines and comments are not
in the number. The exclusions are listed with their reasons in
`ci/coverage.json` and nowhere else:

- `xtask/*`: repository automation, including the generator of the showcase example data (the examples in `examples/` are not Rust and are not measured).
- `apps/*/src/main.rs`: binary entry glue. The logic it calls lives in library crates, which are measured.
- `apps/pcbcraft-web/*`: the browser entry point, built for wasm32 only and checked by the WebAssembly job.
- `*/tests/*`, `*/tests.rs` and `crates/ui-egui/src/e2e/*`: test-only code, which is not product code.
- `#[cfg(test)] mod` blocks inside source files: removed by reading the source, because stable Rust cannot mark them for the tool.

A file is never excluded because it is poorly covered. The Coverage job does not
reuse the Tests cache: instrumented builds go to `target/llvm-cov-target` with
different compiler flags, so the job keeps its own cache (written by main).
Expect about 5 minutes of tests plus the instrumented build; a cold build is longer.

## Tests must assert behaviour

Coverage is a floor, not a goal. A test that only executes code to raise the
number is not acceptable and is rejected in review. Every test asserts an
observable result (a returned value, a changed document, a drawn label, an
error), and new code arrives with tests that fail if its behaviour breaks.
Check by breaking the code: change the behaviour on purpose and confirm the
test goes red. Do not lower the bar, the baseline or the exclusions to make a
change pass; add the missing test.

## The e2e gate

`cargo xtask e2e` is the local twin of the `E2E stories and control coverage`
job. After the shards run, the gate reads their JUnit reports. It fails when a
required walk or configuration proof test did not run, and warns when one took
longer than its time budget (see [Time limits do not block](#time-limits-do-not-block)). A control id is its kind plus its label with digits folded to `#`
(`button:Add pad`), or `icon:<id>` for tool-strip icons. The stories log the
controls they press or type into; a walk of every page logs the controls it
paints and hovers each one for a tooltip. A control must show a tooltip and be
touched by at least one `a_newcomer_*` story. Every new control needs a label (or a
`record_icon` id), a tooltip, and a story. The gate fails when a painted control has
no tooltip, no story, or no usable id.

`e2e-exemptions.txt` holds reviewed exceptions, one per line as
`kind | id | reason` (kind `tooltip`, `story` or `name`, an id ending in `*`
matches by prefix). The current list is the first run's backlog, tracked in
#520, and may only shrink: an entry that matches nothing fails the gate.

## Rules the gates enforce

- **Tests return `Result`.** The workspace denies `unwrap_used` and `expect_used` for all targets, tests included. Clippy runs with `--all-targets`. A test returns `Result<(), String>` and uses `?`. It does not call `unwrap` or `expect`.
- **No lint opt-outs.** `cargo xtask lint` fails on any `allow` or `expect` attribute that names `unsafe_code` or one of `unwrap_used`, `expect_used`, `panic`, `unimplemented`, `todo` or `unreachable`. Only `crates/clock` may opt out of the clock ban in `clippy.toml`. Every crate inherits the workspace lints.
- **Fonts.** Text that sits on the drawing asks `role_font` in `crates/ui-egui/src/canvas/text_style.rs` for its font, or `font_mm` when the designer sized it. No painter picks a fixed point size for drawing text.
- **Strings.** User facing text lives in `crates/text/strings/en.json`. `cargo xtask strings check` runs in the Lint job. It rejects duplicate keys and a translation that changes a placeholder or has no English key.
- **Docs check.** `cargo xtask docs check` runs in the Lint job (rules in [doc-standard.md](doc-standard.md)). A `# Dependencies` list in a module header names repo-root paths that exist. A module with no dependencies has no such section. The WCAG map in [accessibility-wcag.md](accessibility-wcag.md) must list 55 Level A and AA rows, every Gap row must link an issue, SC 1.4.12 must stay Accepted limitation, and no other SC may use that status.
- **Guide check.** `cargo xtask guide-check` runs in the Lint job after docs check. It reads `docs/guide/en/` (directives, shots, prose, links), fails when generated reference text is stale (`--write-reference` writes it again) and enforces the `[guide_coverage]` ratchet in `xtask/doc-ratchet.toml`.
- **Guide against the app.** The unit test job runs `docs/shots/guide.scenes` and fails when a page names a control, menu path or shortcut the app does not show. A pull request that changes `docs/guide/` or `docs/shots/` therefore runs the test stages, although other documentation changes skip them.

## Status data (`cargo xtask status-data`)

Writes `site/src/data/status.json` for the website status page: per feature (from
`site/src/data/features.yaml`) its issues and their state, merged pull requests, the
first green CI run after each merge, and the tests that prove it; plus the `ROADMAP.md`
lines. The tracker is `wdunn001/pcbcraft`.

- Offline by default. It reads a cached snapshot, `site/src/data/status-snapshot.json`
  (not committed). `--refresh` rewrites the snapshot with one GitHub API request per 100
  issues and pulls on a cold cache (issues and pulls are paged separately, so each list
  needs at least one request), plus one request each for workflow runs, releases and the
  `main` branch (`GITHUB_TOKEN` is used when set). `--no-network` refuses `--refresh` and reads git
  plus the cached snapshot only.
- A warm cache in `site/src/data/status-cache.json` sends `If-None-Match`; a 304 does not
  count against the rate limit. After the first full pass the generator also sends
  `since=`. The cache only avoids refetching: deleting it still yields the same status.
- If the refresh fails, the last snapshot is reused and the output says `stale: true`.
  The job still exits 0 and writes a warning. A second failure in a row on a snapshot
  older than 7 days exits non-zero so the owner notices.
- The Status data workflow (`.github/workflows/status.yml`) runs on push to `main`, on
  `workflow_dispatch` from `main`, and on the schedule `23 */6 * * *`. A push to `main`
  refreshes the cache. That workflow leaves `deploy` false on push, so its deploy job does
  not run then. The CD workflow (`.github/workflows/cd.yml`) publishes the site and demo
  after CI succeeds on that push. On non-push events the step that decides deploy queries
  completed CI workflow runs for that commit; that query is outside `cargo xtask status-data --refresh`. A scheduled run deploys only when CI for
  that commit succeeded and `status.json` changed, ignoring `generated_at`, or the
  snapshot is older than 24 hours. A manual run deploys only from `main` after CI
  succeeded. Status data and CD share the `cd` concurrency group. The Status data deploy job
  also runs `cargo xtask status-data --refresh` before the site build.
- The Site job on a pull request runs `cargo xtask status-data --check` against a file
  built from the recorded fixture, so the pull request does not need the network.
  `--check` validates `site/src/data/status.schema.json`, the `features.yaml` joins, empty
  issue lists, missing linked issues, maturity and `claim: available` rules, and warns on
  built issues no feature lists. Output built from the recorded fixture sets
  `source.recorded_fixture`, so a missing snapshot issue warns there and still errors on a
  live refresh.
  A number in a feature's `issues:` list names that issue in this tracker, and so
  does a number on the `Issues:` line of a merge from 2026-11-09 (UTC) on. Numbers on earlier
  `Issues:` lines, in merge subjects, ROADMAP.md and `issue:` evidence are read as
  old-tracker numbers first.
- Each refresh writes a job summary: counted requests, `x-ratelimit-remaining`, warning
  count, and the stale flag.
- Merge evidence comes from `git log --first-parent` of the checkout. Issue numbers
  come from an `Issues:` line in the merge body, then `(#N)` in the subject. A snapshot
  pull with the same merge sha fills the numbers when the commit message names none.
  The workflows that run the generator check out the full history and tags.
- CI proof is the first completed green run on the merge commit or a later main commit.
  The runs come from the snapshot. With no recorded runs, nothing counts as Built.
- Releases are the numbered `v*` tags of the checkout (`git tag --list 'v*'` and
  `git merge-base --is-ancestor`); a rolling name such as `main-latest` is not one. With
  no tags, `source.latest_release` is null and nothing is released.
- The ROADMAP timeline replays `git log --format=%H%x09%cs -- ROADMAP.md`, one point
  per day (last commit of the day), counting in-scope lines and checked lines.
- A state is Built only with a merged pull request and a green run; Released only when
  a release tag contains the merge. A feature with no `test:` evidence that matches a
  `#[test]` function is reported as `no-test`.
- Tests use the recorded snapshot in `xtask/tests/fixtures/status/` and never touch the
  network. Rewrite the golden with `STATUS_BLESS=1 cargo test -p xtask status`.
- Pull requests merged before the tracker moved name old issue numbers; the generator
  maps them through each issue's "Migrated from" line.
- The website page `/status/` reads `site/src/data/status.json`. Sample data in
  `site/src/data/status.sample.json` is used only when that file is missing and
  `SITE_STATUS_SAMPLE=1`. The Site job builds the page, then `npm run test:status`
  reads `dist/status/index.html`.

## Seeing UI changes

The nightly job runs `cargo xtask screenshots` under Xvfb and uploads the captures as the
`screenshots` artifact. Locally, `cargo xtask screenshots --out target/screenshots` builds the
app with the `shots` feature and renders every entry of `docs/shots/catalog.toml` outside the
`guide` group. It needs a Vulkan driver but no display. It writes the PNG files and
`shots.json` to the output folder and updates `docs/shots/hashes.toml`. With `--window` it
captures the three views in `WINDOW_SMOKE` in `xtask/src/lib.rs` from a real window, which
needs a display (`--sheet PAGE` opens the schematic view at that page).

Site product images use a different path. After `npm ci` in `site/`, run
`site/scripts/reshoot.sh` from anywhere. It renders every shot in `site/shots.json`
headlessly (`render_the_shot_catalog` in the shot harness, `WGPU_BACKEND=vulkan`, default
output `target/site-shots`), then runs `site/scripts/make-screens.mjs --captures` to rebuild
`site/src/assets/screens/` using the crops in `site/src/data/screens.json`. Pass
`NAME,NAME` to render only those shots. Each shot uses a fresh settings folder and the default
dark theme.

User guide images come from `docs/shots/guide.scenes`, not from the site shot catalog. The
`shots::docs` test drives the window, writes PNGs under `site/src/assets/guide/` when
`PCBCRAFT_DOC_OUT` points there, and checks every control the guide names (same run as CI).
Refresh them with the command in the header of `guide.scenes`:
`PCBCRAFT_DOC_OUT=$PWD/site/src/assets/guide cargo test -p pcbcraft-ui-egui --features shots --lib shots::docs`.
It needs a Vulkan driver but no display.

## Nightly (`nightly.yml`)

At 05:17 UTC, if main changed in the last day (or on manual dispatch), builds
the same platform packages as a tagged release (via `build-dist.yml`) as
workflow artifacts kept 14 days, and runs an advisory scan so new RustSec
advisories surface without a code change.

On the scheduled run only (not manual dispatch), when main changed, the
workflow also publishes a GitHub pre-release. The tag is
`v<workspace-version>-nightly.<YYYYMMDD ET>.<run>.<attempt>` (Eastern date,
matching other Craft suite nightlies). Assets include every nightly archive plus
`SHA256SUMS.txt`. Pre-releases are published with `--latest=false`; they never
replace the latest stable download links from tagged releases.

A published nightly tag is never moved or replaced, so a guide or a launcher can
link straight to one asset of one nightly. A manually dispatched run builds the
packages as workflow artifacts only and does not publish, so running the workflow
by hand adds no entries to the Releases page. Tagged releases stay draft until a
maintainer publishes them by hand; nightly publication never touches a tagged
release.

## Continuous deployment (`cd.yml`)

When the **CI** workflow finishes green on a push to `main`, `cd.yml` runs. It only
trusts push runs of this repository on `main`, never pull request or fork runs. It
can also be started by hand from `main`. Every commit on `main` gets a full CI run
(runs on `main` are never cancelled). A deploy always follows a finished run.
Deploys queue in the `cd` concurrency group and never cancel a deployment in flight.
Both jobs use the exact commit CI tested.

- **Deploy site and demo** (`deploy-site`): runs on a self-hosted runner, as the local deploy step. It builds the Astro site in `site/` (Node 22), runs the site checks (`test:contrast`, `test:features`, `test:docs-map`, `check`, `test:links`, `test:csp`), builds the wasm demo with `trunk build --release --public-url /demo/` (hashed file names, see `apps/pcbcraft-web/Trunk.toml`), then runs `site/scripts/deploy.sh`. The docs pages of the site are generated from `docs/` during the site build.
- **Publish native builds** (`publish-native`): runs on a GitHub hosted runner. It takes the `linux-x86_64` and `windows-x86_64` artifacts of that CI run and replaces the rolling `main-latest` pre-release with `pcbcraft-main-linux-x86_64.tar.gz`, `pcbcraft-main-windows-x86_64.zip` and `SHA256SUMS.txt`. It does nothing when either artifact is missing (a documentation-only run, or artifacts past retention). The pre-release is never marked latest.

### Pointing a runner at a deploy target

No host, path or key is in the repository. On the self-hosted runner that runs the
`deploy-site` job:

1. Copy `site/.env.deploy.example` to a file outside any checkout, readable by the runner
   user, and fill it in (ssh target, remote root, optional `DEPLOY_CHECK_URL`).
2. Set `PCBCRAFT_DEPLOY_ENV` to that file's path, either in the runner's own environment
   (its `.env` file) or as a repository variable of the same name.
3. Use whatever ssh key the runner user already has. The script runs ssh in batch mode and
   takes extra options from `DEPLOY_SSH_OPTS`.

Until step 2 is done the deploy job logs `no deploy target configured`, skips the builds
and ends green.

### What the deploy does

The remote root holds `releases/<UTC time>-<sha>/` directories and a `current` symlink.
`deploy.sh` copies the site into a staging directory, adds the demo under `demo/`, writes a
`demo/_headers` file (hashed files immutable, the entry page revalidated), precompresses
text files for `gzip_static`, writes a checksum manifest, rsyncs the lot into a new release
directory, verifies the manifest on the target, swaps `current` atomically and prunes to the
newest `DEPLOY_KEEP` releases (at least two).

A deploy without a demo bundle, such as the Status data refresh, copies `demo/` from the live
release on the target, with its checksums from the live manifest, and smoke-tests it.
`npm run test:deploy` in `site/` runs `deploy.sh` against a local stub target.

The web app calls outside hosts, so the host of `/demo/` must send the policy in
`apps/pcbcraft-web/content-security-policy.txt`. That header is set in the web server's own
configuration, not by the deploy. The smoke step prints a warning for each host the served policy
leaves out.

The smoke step then needs `DEPLOY_CHECK_URL`: the site root and `/demo/` must answer 200, and
the hashed `*_bg.wasm` and JavaScript the demo page names must resolve, the wasm starting
with the WebAssembly magic bytes. When the smoke fails, `deploy.sh` switches `current` back
to the previous release, removes the failed one and exits non-zero. The web server is
responsible for sending long `Cache-Control` values for hashed files. The smoke prints what
it sees.

### Rolling back

From a checkout on the deploy runner (or any machine with the env file and ssh access):

```
DEPLOY_ENV_FILE=/path/to/env site/scripts/deploy.sh list
DEPLOY_ENV_FILE=/path/to/env \
  site/scripts/deploy.sh rollback
DEPLOY_ENV_FILE=/path/to/env \
  site/scripts/deploy.sh rollback NAME
```

A rollback is one atomic symlink swap and runs the same smoke check afterwards.

## Releases (`release.yml`, `build-dist.yml`)

Maintainer steps, the job order, and the pre-publish checklist live in
[releasing.md](releasing.md). Push a tag `vX.Y.Z` (or `vX.Y.Z-rc.1`) that
matches the workspace version in Cargo.toml. The workflow builds, from clean state:

- Per Linux architecture (`x86_64`, `aarch64`):
  - `pcbcraft-<tag>-linux-<arch>.tar.gz` (FHS tree, also the input of the Flatpak and Snap jobs)
  - `pcbcraft-<tag>-linux-<arch>.AppImage` and `.AppImage.zsync`
  - `pcbcraft-<tag>-linux-<arch>.deb` and `.rpm`
  - `pcbcraft-<tag>-linux-<arch>.flatpak` and `.snap`
- Windows x86_64: `pcbcraft-<tag>-windows-x86_64.msi`, `-windows-x86_64-portable.zip` and the legacy `-windows-x86_64.zip` (loose exes)
- `pcbcraft-<tag>-macos-universal.tar.gz` and `.dmg` (Apple silicon and Intel)
- `pcbcraft-<tag>-web.zip` (trunk build of apps/pcbcraft-web)
- `pcbcraft-<tag>-source.tar.gz` and `-source-vendored.tar.gz` (complete source, MIT OR Apache-2.0)
- `SHA256SUMS.txt` (one line per attached file)

Tagged archives also get version-less copies (for example `pcbcraft-linux-x86_64.tar.gz`,
`pcbcraft-linux-x86_64.AppImage`, `pcbcraft-linux-x86_64.deb`) so
`releases/latest/download/<name>` links keep working. AppImage zsync metadata points at the
version-less `.AppImage.zsync` on the latest release.

The website Download page links only files that exist. `npm run build` in `site/` first runs
`scripts/fetch-releases.mjs`, which writes the release list to `src/data/releases.json`. With a
published stable release the page uses the version-less latest links. Without one it offers the
newest nightly, marked as untested. The site shows a new release from its next build. Deploy jobs
set `RELEASES_REQUIRED=1`, so a failed read stops the deploy. `npm run test:links` fails when the
page lists a file the release does not have.

Everything lands in a DRAFT GitHub Release. A maintainer reviews and publishes
it by hand; nothing publishes automatically. Release notes list commit subjects
since the previous tag.

The nightly and release workflows share `build-dist.yml`, so a nightly run
proves the release packaging works. Each Linux package job installs or starts what it built and runs `--help`: the AppImage directly, the `.deb` on the runner, the `.rpm` in a Fedora container and the Flatpak bundle after a per-user install. Every desktop package is then unpacked by `.github/scripts/check-helpers.sh`, which fails the job when `pcbcraft-cli` is not beside the app. Linux packaging is in `packaging/linux/package.sh`; macOS and the legacy Windows zip use `.github/scripts/package.sh`. Windows MSI and portable zip use `packaging/windows/package.ps1` with WiX sources in `assets/platforms/windows/`. Linux installers are built in `packaging/linux/package.sh` (called from the Linux matrix jobs in `build-dist.yml`). Flatpak and Snap repackage the FHS tarball via `packaging/linux/flatpak-bundle.sh` and `packaging/linux/snap-pack.sh`. Legacy flat Linux tarballs, Windows zip, macOS bundles, and the web zip still come from `.github/scripts/package.sh`.

### Signing

Tagged releases call `build-dist.yml` with `sign: true` (`release.yml` passes `secrets: inherit`).
Nightly runs and pull requests use the default `sign: false`, so they stay unsigned when secrets exist.

Repository secrets read by `build-dist.yml` (values only on step `env`, never inside `run:` scripts):

| Secret | Role |
| --- | --- |
| `WINDOWS_CERTIFICATE` | Base64 PKCS#12 for Authenticode |
| `WINDOWS_CERTIFICATE_PASSWORD` | Password for the Windows PFX |
| `APPLE_CERTIFICATE` | Base64 PKCS#12 Developer ID Application |
| `APPLE_CERTIFICATE_PASSWORD` | Password for the Apple PFX |
| `APPLE_CODESIGN_IDENTITY` | Optional full codesign identity string |
| `APPLE_ID` | Apple ID for notarytool (app-password path) |
| `APPLE_APP_SPECIFIC_PASSWORD` | App-specific password for notarytool |
| `APPLE_TEAM_ID` | Team ID for notarytool |
| `APPLE_NOTARY_KEY` | Base64 App Store Connect API key (`.p8`) |
| `APPLE_NOTARY_KEY_ID` | Key ID for the notary API key |
| `APPLE_NOTARY_ISSUER_ID` | Issuer ID for the notary API key |

When a secret is empty, `.github/scripts/sign-windows.ps1` and `sign-macos.sh` print
`skipped, no certificate` and exit successfully. Signing helpers keep `set +x` and never log secret values.

Windows release exes are signed before zipping (`.github/scripts/sign-windows.ps1`). macOS
binaries are signed during packaging, then the `.dmg` is signed, notarized, stapled and checked
in `sign-macos.sh finish`. The universal `.tar.gz` holds signed binaries only; a tarball cannot
be stapled, so Gatekeeper trust on macOS depends on the notarized `.dmg` or explicit first-open steps.

You cannot reproduce signing or notarization locally without the same paid certificates and Apple
developer access. On a clean Windows VM, download the release zip and run `signtool verify /pa`
on `pcbcraft.exe` and `pcbcraft-cli.exe`. On a clean Mac, run `codesign --verify --deep --strict`
on the `.app`, `spctl --assess --type open` on the `.dmg`, and `xcrun stapler validate` on the
stapled `.dmg`.

`cargo xtask lint` includes a check that every secret above is named here, that `build-dist.yml`
never interpolates secrets inside `run:` blocks, and that signing shell scripts do not enable `set -x`.

### Windows MSI locally (maintainers)

On Windows x86_64 with Rust (MSVC toolchain) and the .NET SDK:

```powershell
dotnet tool install --global wix --version 5.0.2
wix extension add -g WixToolset.UI.wixext/5.0.2 `
  WixToolset.Util.wixext/5.0.2
bash packaging/windows/make-icon.sh icons
# or use committed assets/brand/generated/windows/pcbcraft.ico
pwsh packaging/windows/package.ps1
```

Outputs land in `dist/`. Local MSI builds are unsigned; see [Signing](#signing) for release signing.

### Building Linux installers locally

On Ubuntu 22.04 or similar, after a release build for the host triple:

```bash
export PCBCRAFT_DIST_TAG=v0.0.0-local
export DIST="$PWD/dist"
mkdir -p "$DIST"
cargo build --locked --release -p pcbcraft -p pcbcraft-cli
packaging/linux/package.sh --skip-build
```

Install `nfpm`, `desktop-file-utils`, `appstream`, and `zsync` for deb, rpm, and AppImage zsync output (the script prints a warning if zsync is missing). The first AppImage build downloads `appimagetool` into `target/` when it is not on `PATH`.

To build only the AppImage or only the RPM, pass `--formats appimage` or `--formats rpm` to `packaging/linux/package.sh`.

Flatpak and Snap need extra host tooling and match what CI runs:

- Flatpak: build the FHS tarball (`packaging/linux/package.sh --skip-build --formats tar`), then `packaging/linux/flatpak-bundle.sh dist/pcbcraft-$PCBCRAFT_DIST_TAG-linux-$(uname -m).tar.gz` (needs `flatpak`, `flatpak-builder`, and `librsvg2-common`). The script installs the bundle and runs `--help`; `--no-test` skips that.
- Snap: same tarball, then `packaging/linux/snap-pack.sh` (needs `snapcraft`; CI uses `--destructive-mode` on Ubuntu 24.04).

CI does not upload to Flathub or the Snap Store; store listing and upload need owner secrets and are out of scope. Bundles are release artifacts only.

## Security posture

- Every action is pinned to a commit SHA with the version in a comment. Dependabot opens weekly updates for actions and Cargo (egui, eframe and craft-ui are excluded and bumped by hand).
- The workflow default is `permissions: {}`; each job asks for `contents: read`. The release draft job and the nightly pre-release publish job have `contents: write`.
- Checkouts do not persist credentials. Untrusted values (tag names, inputs) reach shell steps through `env`, never inline.
- Release signing secrets and verification commands are documented under [Signing](#signing).

## Limits

Release packaging, signing and hosted web bundles are maintainer decisions listed
below. Fork branch pushes do not publish artifacts unless a maintainer cuts a tag.

## Brand icons

The logo masters and every platform icon live in `assets/brand/`. Run `assets/brand/build.sh` (needs docker) to regenerate the masters, the Linux hicolor PNGs and scalable SVG, the Windows `.ico`, the macOS `.icns` and the web icons in `assets/brand/generated/`. Commit the result; packaging and the app embed the committed files and need no rasteriser.

## See also

- [releasing.md](releasing.md) for tagging, draft review, and publish
- [getting-started.md](getting-started.md) for branch and proof workflow
- [CONTRIBUTING.md](../CONTRIBUTING.md) for the full delivery pipeline

## Open decisions for the maintainers

- Code signing and notarization: paid Windows and Apple certificates must be stored as the repository secrets listed under [Signing](#signing). Until they exist, release builds skip signing and platforms may warn on first launch.
- Package formats: Linux AppImage, deb, rpm, Flatpak, and Snap ship from CI; Windows MSI and portable zip ship from CI. Other formats remain open.
- Where the web bundle is hosted (Pages or another host) and whether tags publish it.
- Whether to put Tests, Coverage, E2E, strings, localization or screenshots back on the gate later.
