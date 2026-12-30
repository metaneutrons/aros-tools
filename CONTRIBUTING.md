# Contributing to aros-tools

`aros-tools` accepts focused changes that preserve compatibility with pristine
upstream AROS. A pull request is ready for review only when its behavior, failure contract, tests and user
documentation agree.

For ongoing implementation work, use the project issues as the live execution
record. The producer plan owns acceptance criteria and links to verified
milestone evidence.

## Development environment

The supported Rust toolchain is pinned in `rust-toolchain.toml`. The canonical
development-runtime contract additionally requires Python 3.11 or newer (with
`tomllib`) and Node.js 24 or newer with npm. Install Git, CMake, Ninja,
actionlint, ShellCheck, `jq`, GnuPG (`gpg` and `gpgv`), `dpkg-deb`, `gzip`,
`tar`, `ar`, curl and a SHA-256 implementation as well. The quality gate checks
these prerequisites before starting an expensive build; versions live in
`contracts/development-runtimes-v1.toml`, not in this prose.
Native GNU lifecycle fixtures also require GNU Make 4.0 or newer, bison, flex,
patch and pkg-config. On macOS, Homebrew's `make` formula provides `gmake`;
Apple's Make 3.81 is rejected. CI installs these test prerequisites explicitly
rather than relying on a particular runner image.
Source-value parity fixtures require GNU sed as an independent test oracle;
install Homebrew's `gnu-sed` on macOS (`gsed`). Native extraction itself does
not execute sed or depend on it.
Source-contract tests need the immutable upstream AROS revision named in
`contracts/aros-source-v1.toml`; do not substitute a moving branch or infer a
neighboring checkout.

Install the pinned audit helpers once and run the canonical iteration gate. The
script resolves the repository root itself, so it is safe to invoke from a
subdirectory:

```sh
cargo install cargo-audit --version 0.22.2 --locked
cargo install cargo-deny --version 0.20.2 --locked
cargo install cargo-machete --version 0.9.2 --locked
# Also install the platform tools listed above from your package manager.
scripts/check-workspace.sh
```

`scripts/check-workspace.sh` is the workspace-gate SSOT. Its default `check`
mode runs quality and portable tests: formatting, architecture, Actions/APT/
governance/release-policy fixtures, actionlint, ShellCheck, locked strict Clippy,
rustdoc, audit, deny and machete, followed by the closed source-independent
Rust suite. It does **not** run the source-coupled Rust suite, Astro build or
real CMake/GRUB product fixtures. `check` and `portable-test` reject a configured
`AROS_TEST_SOURCE_ROOT` instead of silently treating partial coverage as full.
The previous full default remains available only through explicit `all`.

### Test stages and integration checkpoints

| When | Gate | Evidence and limits |
| --- | --- | --- |
| Editing a focused crate | `cargo test -p <crate> --locked` | Fast regression feedback; not the workspace gate. |
| Ordinary local iteration / before pushing | `scripts/check-workspace.sh` | Quality + portable Rust; no source checkout or product build. |
| Source/transpiler behavior changes and PR source lane | `AROS_TEST_SOURCE_ROOT=... scripts/check-workspace.sh source-test` | Full locked Rust suite against the current source checkout. No CMake fixtures. |
| Documentation changes | `scripts/check-workspace.sh docs` | Locked npm/Astro build, generated links and deployment dry-run. |
| PR and `main` CI on Linux x86-64, or explicit integration run | `AROS_TEST_SOURCE_ROOT=... scripts/check-workspace.sh test` | Full Rust suite + every host-compatible self-contained root CMake fixture. Package-qualified fixtures are reported separately. |
| GNU compiler-package fixture after extraction | `AROS_TEST_SOURCE_ROOT=... AROS_TEST_GNU_SOURCE_PRESET=... AROS_TEST_GNU_TOOLCHAIN_ROOT=... AROS_TEST_AROS=... scripts/check-workspace.sh gnu-package-test` | Runs only the GNU RV32 compiler-role fixture against the already extracted schema-v2 package. It does not run Cargo or install/extract the package. |
| Feature/milestone acceptance or release candidate | `AROS_TEST_SOURCE_ROOT=... scripts/check-workspace.sh all` | Quality + docs + integration; requires the host coverage below. |

Every pull request retains commit hygiene, the stable Linux x86-64 check,
quality gate and documentation build. Documentation (`README.md`,
`CONTRIBUTING.md`, `docs/**`, `docs-site/**`) and workflow/release policy
(`.github/workflows/**`, `scripts/release/**`, `scripts/release-please/**`,
and the two host-planner Python files) use that Linux lane's source-independent
`portable-test`. The Linux quality gate still executes the policy regressions,
workflow lint and release contracts. Every other change — including an
unknown path, contract, dependency, other script or Rust change — uses
the active three native hosts, which run `portable-test`. A separate Linux job,
`Tests against AROS source`, runs `test` for these changes: the full Rust suite
and every compatible CMake fixture against the pinned AROS revision. It is a
required check. Documentation and policy pull requests skip it, which GitHub
counts as passed. The planner is fail-closed: an empty, malformed or
unclassified change list selects all three active hosts and this job.

The source job also runs on every push to `main`. **Workspace CI → Run workflow** defaults to the active Linux
x86-64/Linux ARM64/macOS ARM64 matrix and makes the cheaper Linux-only scope an
explicit operator choice. A weekly three-host sweep detects runner and
toolchain drift. macOS Intel is not an `aros-tools` native release target.
Thus repeated documentation and workflow-policy edits do not consume macOS
capacity or queue time, while native executable changes retain coverage.
Mixed changes receive the most conservative applicable scope. The separate tools
release/package qualification runs only for immutable tags or an explicit
Release qualification dispatch; ordinary PRs validate the
release policy in the Linux quality gate without rebuilding distributable
archives.

Before merging changes to the CMake engine, source translation, AROS source
contract, fetch/build runner boundaries or this gate itself, run `test` once
on the final implementation candidate; use the explicit CI dispatch for its
Linux coverage and a local Darwin/arm64 run where GRUB is affected. This is an
integration checkpoint, not a command to repeat after each edit. Complete
cross-cutting feature/milestone acceptance and release-candidate qualification
require both Linux x86-64 and Darwin/arm64 evidence on the same candidate tree
and qualified source. Record exact identities, commands, hosts, result and
omissions in the PR or milestone issue. Any later executable/test/contract
change invalidates that candidate evidence; a docs-only change does not require
rebuilding GRUB. A failed checkpoint blocks acceptance/promotion; fix and rerun
it rather than accepting a green partial stage.

The real GRUB fixture builds PC, EFI64 and EFI32 host tools **only on
Darwin/arm64**; Linux explicitly reports that host-qualified omission. A green
Linux CI run alone is therefore not the complete macOS/GRUB evidence. The
builder's preferred and controlled fallback Python selection is documented in
[GRUB host Python selection](docs/grub-host-python.md); a fallback warning is
not a substitute for real product or release qualification. The
explicit `test`/`all` gate discovers every root-level self-contained
`*Test.cmake`. It reports package-qualified fixtures separately; they run only
through their documented package-specific gate. `clang`, `cmake` and
`ninja` are required; the native-core fixture also needs `ld.lld`, and the
module source-group fixture needs a host compiler that builds Objective-C
(`gobjc` on Debian and Ubuntu). The local invocation is:

```sh
AROS_TEST_SOURCE_ROOT=/absolute/path/to/upstream/AROS \
  scripts/check-workspace.sh all
```

This policy schedules existing tests; it does not grant release authority,
replace toolchain A/B/compatibility checks, change pins or waive a failing
required check. The weekly host sweep is coverage evidence, not release
evidence.

`AROS_TEST_SOURCE_ROOT` enables the otherwise skipped real
`aros source init` → `aros source sync` → `aros-transpiler` integration case.
The configured source is read-only input: the test creates and removes only its
own temporary checkout. The real sync regression proves rejection without branch
mutation for the full Mesa 26/RISC-V manifest, then a successful fast-forward
with an explicitly reduced three-profile test fixture. It does not qualify
whole-source synchronization of the current four-profile NX manifest.
Workspace tests normally find all six required real
build-tool executables in the Cargo target directory; set
`AROS_TEST_TOOLS_DIR` explicitly when testing prebuilt binaries from another
directory.

The package-qualified GNU engine fixture is invoked with
`scripts/check-workspace.sh gnu-package-test` after its compiler package has
already been extracted. Set `AROS_TEST_SOURCE_ROOT` to the canonical Git root,
`AROS_TEST_GNU_SOURCE_PRESET` to the selected source preset,
`AROS_TEST_GNU_TOOLCHAIN_ROOT` to that package root, and `AROS_TEST_AROS` to the
canonical executable CLI path. The gate runs `aros toolchain verify --preset
<preset> --local <package-root>` from the selected source root before and after
the fixture. That CLI verifies the schema-v2 manifest, full tree inventory and
GNU executable layout; the fixture selector also requires the GNU RV32
`rv32imafc` baseline and `ilp32f` ABI, resolves C/C++/archive/ranlib from the
verified `toolchain-tools.json`, and selects the target-triple `readelf` only
when its regular executable bytes match the measured manifest inventory. The
fixture checks CMake compiler-role behavior for this extracted package; it
does not qualify SDK generation or the complete source SDK.
Nested readelf/configure/build/counter output is captured to separate scratch
files and size-checked at 1 MiB per stream before CMake reads it; the fixture
process tree also inherits an 8 MiB per-file limit.
The producer caller is responsible for supplying its privately owned,
already-extracted `execution/first` package root; this mode neither extracts
nor copies the package. Its pre/post verification detects persistent package
drift, not privileged concurrent mutation. Publisher/source authenticity and
immutable-asset verification remain separate authorities and are not proven by
this compiler-role fixture.

```sh
AROS_TEST_SOURCE_ROOT=/absolute/path/to/upstream/AROS \
AROS_TEST_GNU_SOURCE_PRESET=source-preset \
AROS_TEST_GNU_TOOLCHAIN_ROOT=/absolute/path/to/extracted/gnu-package \
AROS_TEST_AROS=/absolute/path/to/aros \
  scripts/check-workspace.sh gnu-package-test
```

For native package changes, run the differential test on two independent
builds from the same source revision, target profile and compiler release.
Use the actual packages embedded in the two core ELFs.

```sh
AROS_TEST_METAMAKE_CORE=/reference/core.elf \
AROS_TEST_METAMAKE_PACKAGE=/reference/board.pkg \
AROS_TEST_CMAKE_CORE=/candidate/core.elf \
AROS_TEST_CMAKE_PACKAGE=/candidate/board.pkg \
  scripts/check-workspace.sh native-parity-test
```

The test checks member order, ELF identity, load permissions, resident entry
placement, symbol definitions, allocated sections and relocation inventories.
It validates the binary input symbol range before normalizing the input path.
Load sizes, allocated section sizes and alignment must match. Resident
version labels must agree after excluding the build date. Exported symbol
addresses, sizes, relocation offsets and addends must match.
Retain the separate native-core, media, size and board checks.

The current source must match `[integration]` in `contracts/aros-source-v1.toml`
(or `[source]` in an older contract without that table). The `[source]` and
`[producer]` pins remain the paired identities of the qualified toolchain
producer; advancing development integration does not retarget that release.
The gate uses the same tree for the Mesa 26 capability probes.

CI runs `portable-test` on every lane and `test` once, on Linux x86-64, against
the pinned commit. The checkout needs its submodules, and the Make reference
tests need GNU Make 4 as `gmake` or `make`; macOS ships 3.81. An engine fixture
that needs a finished build, an SDK or a producer export names its variables in
an `# External inputs:` line. Without them the gate lists the fixture as not
run; set the variables to run it.

Build the documentation with the checked-in JavaScript lockfile:

```sh
cd docs-site
npm ci --ignore-scripts
python3 ../scripts/check-docs-audit.py
npm run build
```

The documentation audit still rejects high and critical vulnerabilities. The
only temporary exception is the public advisory
[GHSA-fc5q-39xc-vjpf](https://github.com/advisories/GHSA-fc5q-39xc-vjpf)
(`picomatch`, ReDoS, affected `<=4.0.7`), approved by the maintainer on
17 November 2026 for the pinned, static documentation build through
1 December 2026 (22:00 UTC). No fixed `picomatch` release exists, and the
vulnerability propagates to every package that depends on it. Its exact
dependency chain, lockfile identities, configuration hashes and expiry are
recorded in `contracts/docs-audit-exception-v1.json`. The gate runs a fresh npm
audit and rejects additional advisories, changed dependencies or configuration,
malformed reports and use after expiry. This is not an exemption for SSR, an
application runtime or another repository. Replace the affected dependency when
a verified fix is available, then remove the exception; do not extend it
implicitly.

## Reproducing build dates

Set `SOURCE_DATE_EPOCH` to the source commit time in Unix seconds before
configuring a fresh build tree. For example, use
`export SOURCE_DATE_EPOCH=$(git -C "$AROS_TEST_SOURCE_ROOT" show -s --format=%ct)`.
CMake caches that value as `AROS_SOURCE_DATE_EPOCH`. To change an existing
tree, pass `-DAROS_SOURCE_DATE_EPOCH=<seconds>` at configure time. The
engine uses UTC for its dates, C and C++ compiler launchers and the reference
genmodule clock. Explicit module dates still win. Without a pinned epoch
the default is the local build date. Matching dates alone do not guarantee
identical binaries across different toolchains or compiler flags.

## Design rules

- Keep `aros-cli` an orchestrator. Specialized behavior belongs in its existing
  crate and is invoked through the shared process and observability boundaries.
- Treat the selected AROS tree, target profiles and toolchain locks as explicit
  inputs. Do not guess a sibling checkout, silently select a host compiler or
  introduce an undocumented dependency pin.
- Validate before mutating. Publish files through same-filesystem staging and
  atomic replacement, and preserve an existing valid destination on failure.
- Never report success after dropping an error. Every user-facing failure must
  return a non-zero status and one stable `aros-tool-diagnostics-v1` document.
- Add a process-boundary regression test for CLI parsing, exit status, JSON
  diagnostics and destructive or publication behavior.
- Keep pristine-upstream behavior independent of any one fork of AROS.
- Do not add automated-assistant authorship, `Co-Authored-By` trailers or
  generated-by marketing to commits, source files or generated artifacts.

The automated architecture gate enforces dependency direction, module size,
module documentation and subprocess boundaries. A passing gate is necessary,
not a substitute for explaining a new contract in the pull request.

## Architecture and delivery plans

Cross-repository changes need a versioned plan with ownership, compatibility
boundaries, milestones and evidence-based acceptance criteria. Keep design
decisions in the repository and execution status in linked issues/PRs; planned
capabilities must not be documented as already shipped.

- [Public CLI contract plan](docs/public-cli-contract-plan.md): command semantics,
  diagnostics, discoverability and continuous source-aligned Astro documentation;
  its [audit baseline](docs/public-cli-audit.md) distinguishes measured findings
  from proposed capabilities.
- [Cache management plan](docs/cache-management-plan.md): proposed resource-based
  CLI, typed cache ownership, missing capabilities and CACHE milestone gates.
- [Toolchain producer integration plan](docs/toolchain-producer-plan.md):
  native producer design, staged migration and TCP-M0 through TCP-M7 gates.
  Its [M0 contract](docs/toolchain-producer-contract.md) and
  [baseline evidence](docs/toolchain-producer-baseline.md) distinguish specified
  interfaces from implemented and qualified behavior.
- [CMake engine migration](docs/cmake-engine-migration.md): implemented
  ownership changes, measured evidence and the remaining source boundary.
- [Boot media initiative plan](docs/boot-media-plan.md): portable media
  profiles, native build closure, image composition and platform-specific
  qualification gates.
- [Declarative boards and RISC-V integration](docs/riscv-board-integration-plan.md):
  board-registry migration, RV32/P4 and RV64 compiler contracts, native P4
  artifacts and the dependency on BM5's Titan hardware acceptance.

## Commits and pull requests

Use a Conventional Commit pull-request title because squash merge makes that
title the commit from which Release Please derives SemVer and the changelog.
CI reruns this check whenever the title changes. Typical prefixes are `feat:`,
`fix:`, `docs:`, `test:`,
`refactor:`, `perf:`, `build:` and `ci:`. Mark an incompatible public contract
with a `BREAKING CHANGE:` footer.

Keep commits functional: production code, regression tests and the directly
affected documentation belong together. A pull request should state:

1. the user-visible problem and affected contract;
2. why the selected boundary owns the fix;
3. the exact tests and platforms exercised; and
4. any compatibility or migration consequence.

Do not mix generated files, unrelated formatting or dependency churn into a
behavioral change. Security-sensitive findings must follow `SECURITY.md` rather
than a public issue.

## Updating the AROS source contract

The `[integration]` commit may move on its own to a newer upstream commit once
`scripts/check-workspace.sh test` passes against it. Change the other tables of
`contracts/aros-source-v1.toml` only after the referenced upstream AROS commit
and the pinned `aros-toolchains` producer commit select the same
immutable source revision. `scripts/validate-source-contract.py` and CI verify that
relationship. Include the producer qualification evidence in the pull request.

## Release changes

Do not create, move or delete a release tag from a feature branch. Release
Please owns version and changelog pull requests; the separately protected,
annotated tag only starts qualification after that pull request is merged.
Follow `RELEASING.md` for the complete promotion and recovery contract.
