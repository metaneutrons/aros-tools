# AROS MetaMake transpiler contracts

The transpiler follows upstream MetaMake declarations and must not silently
freeze third-party packages or ordinary repository files at locally selected
bytes.

## Pin policy

- `%fetch` keeps the upstream archive name, version, URL, suffix, patch and
  optional checksum declaration. A checksum is an exact, source-authored
  `filename=sha256:<digest>` contract. The transpiler only carries it into
  CMake; it never discovers, computes or adds one. When multiple suffixes are
  candidates, every concrete archive filename must be declared so fallback
  cannot silently weaken verification.
- Repository scripts and patches are direct build dependencies. Editing one
  invalidates the corresponding generated output or fetch result; it does not
  require updating a second checksum.
- Checked input manifests are path-only capability source closures. CMake
  calculates live per-file hashes during configuration, watches every listed
  input and passes the resulting snapshot to the runner only to detect changes
  between configuration and execution. Ordinary source edits never require a
  checked-in digest update.
- A fixed fingerprint is permitted only for an opaque recipe fragment or
  source inventory that the transpiler expands into a hard-coded job graph.
  The complete allowlist and rationale are in
  `capability-fingerprints.pins`. Fingerprint drift is fatal and tells the user
  that the capability and transpiler must be reviewed and updated.
- A component that CMake downloads directly without an upstream `%fetch`
  integrity mechanism must retain a supply-chain checksum. Currently this is
  the closed GRUB 2.12/2.16 source downloads in
  `crates/aros-cmake-engine/engine/GrubSourceLock.cmake`. This is
  not an `aros-cli` package pin.
- Released host and cross toolchains use separate, explicit release locks.
  Those locks are part of the reproducible distribution contract and are not
  transpiler capability fingerprints.

Never update a capability fingerprint merely to make a build pass. First
reduce the fingerprint to the smallest opaque input, review the semantic
change, update the hard-coded jobs if necessary, and exercise all supported
target profiles.

## Failure policy

Filesystem traversal, fetch discovery, MetaMake parsing and recognised
capability drift are fatal. Parallel failures are collected, sorted and
deduplicated so one invocation reports the complete deterministic set. Fatal
diagnostics carry stable `AT0001`–`AT0009` codes, a typed stage and severity,
an optional source location and an actionable hint. `--diagnostic-format json`
emits the versioned `aros-tool-diagnostics-v1` document on stderr; progress and
local logs cannot contaminate that stream. `AT0008` identifies invalid command
invocations and `AT0009` identifies observability failures. A capability deliberately excluded
from another supported architecture is not drift; an owned declaration whose
recipe no longer matches is. Ownership is decided by typed parser paths, never
by searching rendered diagnostic text.

Coverage gaps outside a recognised capability remain reports beside the
generated CMake graph. `generated_targets.coverage.json` indexes every report,
including zero-count reports, under stable `AT1001`–`AT1034` codes and explicit
`info` or `warning` severity. This is deliberately not a hidden baseline:
counts are current observations, not accepted-count pins. Gaps must remain
visible until they are either modelled or promoted to a release gate.

The CMake graph, source inventory, spec-switch manifest, coverage index and all
reports are rendered and fsynced into sibling staging files before any current
artifact is replaced. Replacement is one rollback-capable transaction and the
CMake graph is its last commit marker. A staging, replacement, report-removal
or directory-sync error is fatal and restores the previous generation when
rollback succeeds. Tests inject both a staging failure and a mid-commit
failure. The embedded fingerprint registry also has a non-panicking startup
validation gate before any source scanning begins.

## Generator recipes and option files

The Python recipe collector expands `$^` in first-occurrence order, omits
order-only prerequisites and indexes that list from one for `$(word N,$^)`.
An unproven index rejects the recipe. A direct redirect to `$@` and the
sequence `> $@.tmp && mv -f $@.tmp $@` use the same atomic stdout runner.
The engine checks every declared output of a direct generator. A zero exit
status with a missing output fails the build.

A companion named in a failure cleanup must be passed to the generator
and have its own recipe-free dependency on the primary output in the same
directory. An existing generator owner keeps its outputs. Parsing a rule
alone does not select it for execution.

Local directory variables in `make.opts` includes are resolved at the
include line. Literal appends to one compiler flag variable can be folded
into that line, preserving subsequent assignments and source positions.
Native configurations retain their separate sealed include scope. A cold
port tree cannot prove the absence of a nested directory. Supply the
materialised port directory with `--ports-dir` to evaluate such conditions.

## Local logging

Logging uses the shared AROS observability implementation and is disabled by
default. Enabling it requires an explicit local file:

```console
aros-transpiler --log-level info --log-format jsonl \
  --log-file build/aros-transpiler.jsonl
```

Levels are `off`, `error`, `warn`, `info`, `debug`, and `trace`; formats are
`human` and `jsonl`. The environment equivalents are
`AROS_TRANSPILER_LOG_LEVEL`, `AROS_TRANSPILER_LOG_FORMAT`, and
`AROS_TRANSPILER_LOG_FILE`. JSONL records use `aros-transpiler-log-v1` and omit
ambient timestamps and host identity so local logs remain explicit
observations, not inputs to deterministic artifacts.

## Separate producer exports

Pass `--native-producer <directory>` with the native profile and the
independently obtained `--native-contract-sha256` or
`--native-consumer-contract-sha256`. CMake takes the canonical directory
in `AROS_NATIVE_PRODUCER` together with the corresponding absolute contract
path and digest. The directory must be disjoint from the AROS checkout.
Both inventory and graph export use the same selection. The producer owns
the profile document and contract JSON. Make inputs stay in the checkout.
A missing profile, ambiguous name, digest mismatch or changed input fails
selection. No producer files are copied to AROS.

## Producer-bound source tests

The native checkout supplies source files. A separate producer export directory
supplies `aros-targets.toml` and the relative contract paths declared by each
profile. Set `AROS_TEST_NATIVE_PRODUCER` to that directory. The loader checks
the export against the independently pinned digest, selected ABI and actual
checkout inputs. Missing exports fail the corresponding qualification tests.

Run the Guition checks once per SMP board. Select `jc1060p470c-v1` or
`jc1060p470c-v2` with `AROS_TEST_P4_BOARD` and use the matching
`AROS_TEST_NATIVE_CONTRACT_SHA256`. The ARM SoftFloat SDK comparison reads
the `arm-raspi` consumer export and `AROS_TEST_ARM_CONTRACT_SHA256`. The
independent little-endian and big-endian comparisons still run separately.

The common and media tests use the same Guition selection. Set
`AROS_TEST_P4_SOURCE` and `AROS_TEST_NATIVE_MEDIA_SOURCE` to the verified
checkout, and `AROS_TEST_P4_SOURCE_EXPECTED_HEAD` to the independently
checked fork revision. Supply the consumer digest in
`AROS_TEST_NATIVE_CONSUMER_SHA256` and the media input digest in
`AROS_TEST_NATIVE_MEDIA_CONTRACT_SHA256`. The latter must match the selected
build contract. The media tests additionally require the fresh vendor
bootloader, its independent digest, and the vendor partition table.
Only the profile and contract documents belong to the producer directory.
Source inputs, including the partition CSV and geometry, are measured in
the checkout. An export alone cannot qualify a board.
