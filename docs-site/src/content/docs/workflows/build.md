---
title: Build AROS
description: Build an AROS target from upstream source, choose components, and inspect the resulting PC boot evidence.
---

Start with [the installed tools](/aros-tools/getting-started/installation/),
the [host prerequisites](/aros-tools/getting-started/prerequisites/), and an
[AROS checkout](/aros-tools/workflows/source/). The checkout supplies the source
and its MetaMake recipes; the tools supply the target defaults and the CMake
engine.

:::note[Confirmed so far]
Complete builds are confirmed for `pc-x86_64` with an LLVM cross-toolchain, on
the `next` branch of [`metaneutrons/AROS`](https://github.com/metaneutrons/AROS),
which is upstream plus pull requests in preparation. Those builds configured
the CMake engine directly; a complete run through `aros build` is not shown yet,
and neither are complete builds of the other three profiles.
:::

## Select source and compiler

```sh
aros source init ~/Source/AROS
cd ~/Source/AROS
aros info
aros toolchain verify --preset pc-x86_64 --local /absolute/path/to/toolchain
```

For a tested source revision, pass its exact commit with `--ref`; this leaves
HEAD detached. The tools' current development pin is the `[integration]` table in
[`contracts/aros-source-v1.toml`](https://github.com/metaneutrons/aros-tools/blob/main/contracts/aros-source-v1.toml).

A checkout with an `aros-toolchains.lock.toml` selects a released compiler
instead. Install it with `aros setup --preset pc-x86_64` and omit
`--toolchain-dir` below.

## Build

```sh
aros build --preset pc-x86_64 --toolchain-dir /absolute/path/to/toolchain
```

The build materializes its engine in `build/pc-x86_64/cmake-engine`,
configures the generated graph, and invokes Ninja. It verifies the six required
build helpers before configuring. The examples below leave out
`--toolchain-dir`; add it to each `aros build` when the checkout has no lock.

Useful variations:

```sh
aros build --preset pc-x86_64 --target kernel-exec --jobs 8
aros build --preset pc-x86_64 --debug
aros build --preset pc-x86_64 --offline --require-fetch-checksums
```

A named target must exist in that source's generated graph.
Strict fetch policy can stop on upstream recipes that have no checksum
declarations; it does not fill them in.

`--engine-dir DIR` is an explicit developer override. The ordinary build
uses the engine embedded in the tools, even if the source checkout contains
another CMake directory.

The default build follows MetaMake's `AROS` dependency closure. A source tree
may declare alternative modules with the same runtime name: only the selected
provider writes that SYS path. Unselected alternatives remain explicit targets
with private outputs under `gen/manual-modules/`. Two selected providers for
one runtime path are a configuration error, not a last-writer-wins choice.

## Check a PC boot

Install `qemu-system-x86_64` first, then run:

```sh
aros test --preset pc-x86_64 --timeout 20
```

Each invocation retains a private evidence directory under
`build/pc-x86_64/boot-check`. The result is based on positive milestones,
serial failures and exception evidence, not simply on QEMU's exit status.
`--packages` includes built packages; otherwise those modules are not tested.

The checker expects the PC bootstrap/kernel layout and uses the x86 emulator.
Use [board workflows](/aros-tools/workflows/boards/) and actual UART evidence
for physical targets.

## Limit parallel jobs

`--jobs N` limits the complete build. Nested builds, for example LLVM or a
package with its own makefile, draw from the same N jobs:

```sh
aros build --preset pc-x86_64 --jobs 4
```

Without `--jobs`, `CMAKE_BUILD_PARALLEL_LEVEL` sets the limit, and without
that variable the build uses one job per processor. `--jobs` takes precedence
if both are given. When `make` starts `aros build` and offers its own named-pipe
jobserver, the build joins that one unless you set a limit yourself.

The common limit uses the GNU Make jobserver and needs Ninja 1.13 or newer.
With an older Ninja, `aros build` says so. The outer build then runs up to N
jobs and only one nested build runs at a time, with up to N jobs of its own. A
nested make older than 4.4 cannot join and runs one job at a time.

## Create a BIOS-bootable PC ISO

Install `xorriso` and run from a clean AROS checkout:

```sh
AROS_LLVMPIPE_RUNTIME_PROBE=0 \
  aros build --preset pc-x86_64 --target boot-iso --jobs 4 --compiler-cache off
```

The `boot-iso` target depends on the native `AROS` SYS producer and the
audited GRUB host assets. It stages their output, verifies the required
bootstrap and kernel modules, records the complete staged tree in
`build/pc-x86_64/media-build-receipt.json`, and verifies the El Torito catalog
before publishing `build/pc-x86_64/aros-x86_64-pc.iso`. A successful build
does not establish that the ISO boots. UEFI boot is not claimed.

Test the generated ISO through BIOS/GRUB rather than the direct-kernel loader:

```sh
aros test --preset pc-x86_64 --iso build/pc-x86_64/aros-x86_64-pc.iso \
  --timeout 45 --memory 1024 --evidence build/pc-x86_64/iso-check
```

The CLI boots a verified, read-only ISO snapshot and retains its digest and
serial/exception logs. ISO mode rejects `--packages` and
`--module`; without `--iso`, `aros test` remains the direct-kernel check.
The fresh native build and QEMU user-mode boot were qualified on macOS ARM64;
see the [exact inputs and ISO evidence](https://github.com/metaneutrons/aros-tools/blob/main/docs/qualifications/bm3-pc-bios.md).
For the separate experimental GLSL/JIT proof, see
[native llvmpipe development](/aros-tools/contributing/development/#exercise-the-native-pc-llvmpipe-path).

## Rebuild or synchronize

Ordinary `build` reuses the configured build directory.
`build --clean --preset pc-x86_64` removes it first, including retained
evidence. `aros clean --preset pc-x86_64` only cleans that preset;
`aros clean --all` removes the whole checkout build tree. Add `--dry-run` to
either form to inspect the exact directory first.

For source updates, follow [source synchronization](/aros-tools/workflows/source/#synchronize-upstream).
It requires a clean tree, including ignored build outputs.
