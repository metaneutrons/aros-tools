# Shared managed-build parallelism budget

Tracking: [issue #313](https://github.com/metaneutrons/aros-tools/issues/313).
This work is separate from the active 0.6.1 release candidate.

## Required outcome

One managed build must not multiply its requested resource budget at each nested
scheduler. Preserve the issue's original acceptance: explicit/absent jobs and
user environment policy, nested CMake/Make/other producer process-boundary tests,
an unchanged-source bounded LLVM native build, and matching CLI/Astro semantics.
Historical exit 137 is not asserted to prove an out-of-memory cause.

## Measured baseline

Initial Tools baseline: `feb0d84183ed26d7adf5288b2ec571ab15cccd5f`.
Source baseline: `636f85ab8256983f9470ce92236abdbb303a2b62`.
The CLI supplies outer parallelism; the native producer also sets
`CMAKE_BUILD_PARALLEL_LEVEL`. Neither establishes a shared global pool.
External CMake producers, Meson, recursive Make, configure-build runners and
GRUB build runners need explicit ownership in the implementation inventory.
Fixed nested `-j4` arguments and stripped jobserver environment cannot be ignored.

The isolated eleven-worker fixture in
`crates/aros-cmake-engine/engine/tests/nested-build-budget` measured:

- GNU Make 4.4.1 FIFO, Ninja 1.13.2 and CMake 4.4.4: inherited shared budget 3,
  observed peak 3, all workers complete, runner/build exit 0.
- Changing only nested CMake to explicit `--parallel 3`: peak 5, all workers
  complete and build exit 0; the measuring runner rejects this with expected
  exit 42.

This is feasibility evidence for those exact tools, not production integration,
Meson coverage or support for older versions.

## Design constraints and implementation sequence

1. Define one effective root policy for explicit CLI jobs, absent jobs, explicit
   CMake parallel environment, and an inherited Make jobserver. An environment
   policy must not be silently replaced. Validate malformed/conflicting inputs
   before launching work, with a documented resolution rule.
2. Inventory every admitted nested scheduler. Select shared-token participation
   only where it is actually supported and preserves the parent's implicit job
   slot. Do not pass a child explicit job count that creates a second pool.
   Ninja FIFO support requires newer tools than the currently admitted minimum;
   do not silently raise GNU Make/Ninja requirements.
3. Implement and test a compatible older-tool path. Serializing known child
   schedulers is a candidate conservative fallback, not yet accepted evidence of
   a global bound. It must include all admitted nested producers and their
   explicit arguments; arbitrary descendants cannot be claimed covered by only
   changing the root environment. Measure the utilization tradeoff.
4. Prove failure, interruption, timeout, token return and owned-process cleanup.
   No process may wait for an extra token while retaining the only implicit slot
   needed for its child to progress. Do not close unrelated descriptors or alter
   global configuration, daemons, cache locks or advisory lock inodes.
5. Wire the selected policy through the CLI and native producer paths, then
   qualify the real bounded LLVM build and update both documentation surfaces.

The exact root precedence and older-tool mechanism remain implementation
decisions, not established behavior. A per-child limit of N is not renamed a
global fix. A version-gated fast path must not disguise an unbounded fallback.

## Verification cost and integration

Use synthetic process overlap and controlled oversubscription counter-probes
before expensive source work. Extend coverage to Meson, supported older tools,
environment overrides and failure cleanup. Reserve the real LLVM build for the
completed candidate. Keep this branch separate from issue #353, and do not
integrate future work before 0.6.1 publication closure. The agreed exception to
automatic per-PR rebasing does not waive actual protection or affected integrated
tree checks.

No new compiler/SDK CI diagnostic is authorized. Issue #313 owns current execution
state and remains open until the original acceptance scope is proven.
