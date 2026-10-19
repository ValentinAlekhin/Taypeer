---
name: taypeer-dev
description: Select and run Taypeer development checks, builds and application workflows through its Python CLI. Use for verification and developer tooling in this repository; specialized design and native QA rules remain with their owners.
---

# Taypeer development CLI

The examples run from the repository root. The CLI resolves the checkout from
its own path, so an absolute script path also works from another directory.
On the owner's machine use `rtk proxy python3 …`. Bare invocation and `--help`
show help without running work. Put global `--dry-run` before the command to
inspect its subprocesses without executing them or requiring their tools:

```sh
rtk proxy python3 scripts/dev.py --dry-run check full
```

Choose checks explicitly from the changed behavior. There is no automatic Git
change detector and no default full run. Apply the architecture skill before
changes; use the Rust, design and platform QA skills when their scope applies.

## Choose checks

| Change | Checks |
| --- | --- |
| Markdown, instructions or prose in a skill | `check docs` |
| LikeC4 model or architecture tooling | `check arch`; add `check docs` for Markdown changes and inspect affected views |
| FIG or design source/assets | `design build`, `design verify`, `design export`; inspect affected PNGs with [taypeer-design](../taypeer-design/SKILL.md) |
| Development tools, command orchestration or CI | `check tools` runs root Python tests; also run affected backend tests/commands. Executable tooling changes require `check full` |
| Local Rust change | `check rust --package NAME` plus relevant behavior tests; select affected consumer packages explicitly |
| Desktop UI | Rust checks plus `check desktop --suite appview`; use `ui compare` for appearance under [taypeer-ui-testing](../taypeer-ui-testing/SKILL.md) |
| Fuzz workspace, parser or storage/trust changes covered by the corpus | `check fuzz` in addition to affected Rust packages |
| Android | `android host` and targeted `android test`/`android visual` with [taypeer-android-testing](../taypeer-android-testing/SKILL.md) |
| Production Linux package | `build linux`, then `check linux-package [PATH]`; native acceptance remains separate |

`check rust` without `--package` checks the Rust workspace. Repeated `--package`
selects exactly those packages; their reverse dependencies are not tested
automatically. `check desktop`
accepts `--suite all` (default), `components`, `appview` or `smoke`; the Rust
component tests do not replace PNG review. Run direct focused Cargo tests when
their filter is more useful than a whole suite.

Run `check full` in CI and after changes to shared dependencies, toolchain,
Rust contracts between components or executable developer tooling. For other
changes select the relevant rows; combine them when a task spans areas.
Documentation or FIG edits alone do not require a full run. The full check
retains the common architecture/docs/tools/Rust/fuzz/desktop/release/smoke
checks; Android, OpenPencil, privileged security stands and native acceptance
remain explicit. `sh scripts/check.sh` is a compatibility entry for `check full`.
Report the selected suites, results and remaining acceptance gaps. A successful
build, smoke or emulator suite does not establish native or security acceptance.

## Build and run

```sh
rtk proxy python3 scripts/dev.py build desktop
rtk proxy python3 scripts/dev.py build desktop --release
rtk proxy python3 scripts/dev.py run desktop -- --profile /tmp/taypeer-public-profile
rtk proxy python3 scripts/dev.py build macos
rtk proxy python3 scripts/dev.py run macos
rtk proxy python3 scripts/dev.py build linux
rtk proxy python3 scripts/dev.py run linux
```

`desktop` uses Cargo; `build macos` creates the signed development bundle and
requires an existing local signing identity; `run macos` opens that built bundle.
`linux` uses the Nix package. See
[macOS runbook](../../../docs/demo.md) and [Linux runbook](../../../docs/linux.md)
for platform requirements. Running the application can use the ordinary user
profile; pass an explicit public test profile when testing synthetic data.

`arch dev`, `arch build` and `arch format` wrap the pinned pnpm commands.
`design …`, `android …` and `ui compare …` forward to their existing workflow
owners; use their `--help` and retain their arguments and safety guards.
Android still requires explicit `--serial`/`--avd`; the CLI does not grant
`--authorize-public-biometry` or select a device on the agent's behalf.
Design publication still needs the live document ID and manual-edit checks.

## Cache and special operations

Use `cache report` for a preview and `cache check` before and after heavy
builds. The 25 GiB threshold is an advisory maintenance signal. Only the
coordinator runs `cache clean`, after stopping builds and QA and preventing
new ones until cleanup finishes. Keep the shared `target/`; do not create
per-agent Cargo output directories.

The CLI does not automatically install dependencies, create signing identities,
generate frozen fixtures or run privileged power-cut tests. These remain explicit
scripts: [signing setup](../../../scripts/setup-macos-signing.sh),
[PUBLIC corpus generation](../../../scripts/create-compatibility-corpus.sh) and
[power-cut stand](../../../scripts/check-power-cut.sh). Follow their prerequisites;
never make them implicit preparation for checks or ordinary builds.
