# Upstream AROS as the only source

Status: planned on 2026-12-07; U2 to U7 done, U1 measured except for the compiler
and SDK build on the current revision (2026-12-31). Gaps 11 and 16 are open.
The sections below describe the state measured on 2026-12-07.

## Outcome

`aros-tools` and `aros-toolchains` build, qualify and publish deterministic
cross-compilers and Developer SDKs from a pristine checkout of
[upstream AROS](https://github.com/aros-development-team/AROS). AROS-NX is no
longer a source, a pin, a CI dependency or a documented workflow. The
checkout is never modified; everything the tools need beyond it is owned by
`aros-tools` (engine and recipe data) or `aros-toolchains` (producer pins and
policy).

The release goal does not change. A toolchain release remains admitted only
by the V2 path, and independent builds must be byte-identical. Determinism is
not relaxed to reach a first upstream release.

## Measured baseline

Upstream `master` at `f3d8ad15e5` (2026-12-07) with `aros` 0.6.17 on macOS
ARM64, fresh recursive checkout, `--offline`:

1. `aros build -p pc-x86_64` stops before configuring because the checkout has
   no `aros-toolchains.lock.toml` (AR0602).
2. With an explicit v0.1.4 toolchain (`--toolchain-dir`), CMake configures the
   SDK header bootstrap and then stops at `host-sfdc: audited input manifest
   is unavailable`, because `tools/sfdc/sfdc-host.inputs` exists only in
   AROS-NX.
3. `aros-transpiler` with the full target profile refuses every GNU profile
   with 21 to 22 AT0004 capability errors (Mesa, GRUB, AHI, WirelessManager,
   AOM), because those closed capabilities only admit LLVM profiles. The LLVM
   pc-x86_64 profile stops earlier at AT0003: upstream changed the
   `workbench/libs/llvm` recipe.
4. `aros info` offers the embedded presets `pc-x86_64`, `rpi-aarch64`,
   `arm-raspi` and `opensbi-riscv64`. Upstream has `arch/riscv64-sbi` and the
   `esp32p4-riscv` configure target. The `rv32-esp32p4` profile exists only in
   AROS-NX's `aros-targets.toml`.

The aros-toolchains V2 path is source-agnostic except for its inputs. SDK run
[46124448302](https://github.com/metaneutrons/aros-toolchains/actions/runs/46124448302)
built all nine SDK generations from the signed compiler run and stopped only
in evidence selection, which epic #569 addresses.

The qualified AROS-NX pin `777552199e` is based on upstream `a5f7f1739b`
(2026-10-07); upstream is 1,512 commits ahead of it.

## What AROS-NX supplies today

Every item has a new owner. Nothing is copied into the user's checkout.

| Class | AROS-NX files | New owner |
| --- | --- | --- |
| Engine input manifests | `tools/sfdc/sfdc-host.inputs`, `tools/ADFlib/adflib-configure.inputs`, `workbench/devs/AHI/ahi-build.inputs`, `workbench/network/WirelessManager/wirelessmanager-configure.inputs`, the Mesa, nouveau, softpipe, i915, vc4 and v3d `*.sources` inventories | `aros-tools` engine data, keyed by the exact upstream input digests and failing closed on drift |
| Engine support files | `config/kobj-romtag.ld`, `config/make-root-tools.mk`, `config/cmake/AROSImportedHostTargets.cmake`, vendored `compiler/boost` headers | `aros-tools` engine data, or replaced where upstream already provides an equivalent |
| Target and lock metadata | `aros-targets.toml`, `aros-toolchains.lock.toml` | embedded target defaults in `aros-tools` (adding `rv32-esp32p4` and following upstream's riscv64 rename); the toolchain lock is supplied explicitly by the consumer or selected with `aros toolchain select`, outside the source tree |
| SDK export contracts | `compiler/sdk/**`, `arch/riscv-esp32p4/native-sdk/**` (consumer and MetaMake contracts, `export.py`, probes) | `aros-tools` SDK generation; probes and consumer contracts become producer-owned data in `aros-toolchains` |
| Crosstools recipe changes | `tools/crosstools/{gnu,llvm}` release layout, checksum and srcdir scripts, mmakefile and patch changes for reproducible builds | upstream AROS pull requests where generic; until merged, a versioned, digest-bound recipe overlay applied by `aros toolchain build` to a private copy |
| Product CI scripts | `scripts/ci/install-build-prerequisites.sh`, `locked_product_sources.py`, `product-sources.plan.json`, preflight tests | `aros-toolchains` (host prerequisites, locked third-party sources, source preflight) |
| Source semantics | `configure.in`, `config/*.tmpl`, `tools/genmodule` changes | upstream pull requests; the engine must accept upstream's current semantics |

## Milestones

### U1: Inventory against upstream master

Run every `aros` stage the producer uses against upstream `master` for the
release matrix (hosts linux-x86_64, linux-aarch64, macos-aarch64; profiles
pc-x86_64, rpi-aarch64, arm-raspi, rv32-esp32p4) with GCC 16.2.0 and
binutils 2.47. Record each stop with its diagnostic, the missing input
and its class from the table above. Configure and transpile first; compiler
and SDK builds follow once their third-party source archives are approved.

Acceptance: a complete gap list per stage and profile, each entry with a
class and owner; no guessed entries.

#### Inventory of 2026-12-31

Upstream `master` at `b75c35803a` (437 commits after the qualified
`f3d8ad15e5`), `aros-tools` 0.6.29, macOS ARM64. The seven combinations are
pc-x86_64, rpi-aarch64 and arm-raspi with GNU and LLVM, and rv32-esp32p4 with
GNU. To see what follows a stop, a throwaway copy removed the known stops one
after the other.

| Stage | Result |
| --- | --- |
| `toolchain producer recipe` | passes for all five producer groups |
| `toolchain plan` | passes for all seven combinations; reports only the open executor attestation and unset work directories |
| Transpile | stops for all seven combinations, see gaps 1 to 4; nothing further once these are removed |
| `aros build` before configuration | stops for all GNU combinations, see gaps 5 and 6 |
| Configure and kernel build | passes for all seven combinations since the gaps below were closed: a fresh configuration, then `kernel.resource` and `exec.library`, with the v0.4.0 packages (LLVM 23.1.0, GCC 16.2.0) |
| Compiler and SDK build | not measured on this revision; release v0.4.0 has compilers for all seven combinations on all three hosts and their SDKs, built from `ffe26671f1` |

| # | Combinations | Diagnostic | Cause | Class | Owner |
| --- | --- | --- | --- | --- | --- |
| 1 | all | AT0003, unsupported host data batch in `workbench/locale/charsets` | upstream `9c6b70d2b8` added a rule that fetches a missing ports file | source semantics | `aros-tools`, fixed with this inventory |
| 2 | all | AT0004, option block of `datatypes-heic-linklibs-aom` | upstream `8dd1802e6c` added `-DENABLE_DOCS=OFF`; the block is compared as a whole | closed capability | `aros-tools`, fixed; the options are read from the recipe |
| 3 | LLVM | AT0004, recipe drift in `workbench/libs/llvm/mmakefile.src` | the fingerprint covers a fork recipe with target RTTI and `llvm-version.cfg`; upstream has neither | closed capability; source semantics | `aros-tools`, fixed; the recipe is read, only the component inventory stays tied to LLVM 23.1.0 |
| 4 | GNU | AT0004 for AOM, ADFlib, WirelessManager and AHI, on pc-x86_64 also for GRUB | these capabilities admit LLVM profiles only | closed capability | `aros-tools`, fixed; the target ABI decides, not the compiler family |
| 5 | GNU on pc-x86_64, rpi-aarch64, arm-raspi | AR0602, the target triple differs | the embedded targets name the LLVM family only | target metadata | `aros-tools`, fixed with the presets `pc-x86_64-gnu`, `rpi-aarch64-gnu` and `arm-raspi-gnu` |
| 6 | rv32-esp32p4 | AR0602, both a native build and a consumer contract | the embedded target names both; neither contract file exists in upstream | target metadata | `aros-tools`, fixed with the preset `esp32p4` |
| 7 | rv32-esp32p4 | `No supported ESP32-P4 board profile was selected` while compiling `kernel-kernel` | the recipes include `board/board.mk`; the transpiler read such a settings file only for ports and for presets with a build contract, and reported `$(P4_BOARD_CPPFLAGS)` as skipped. Behind it, lanes named only in a platform rule were not attached, and the Exec SMP setting came from a build contract only | source semantics; engine | `aros-tools`, fixed; settings files, platform rules and `configure.in` are read |
| 8 | all with Mesa | `implicit declaration of function 'lrintf'` while compiling `mesa3d-linklib-compiler` | the engine passed every include directory of a recipe both as `-iquote` and as `-I`; the `#include_next` in Mesa's `math.h` then found the same file again, with GCC and with clang. Behind it, C++ was compiled as freestanding, and the import map of the Gallium core was tied to the calls clang makes | engine; closed capability | `aros-tools`, fixed |
| 9 | arm-raspi with GCC | `uses VFP register arguments, libgcc.a does not` while linking `vc4gallium.hidd` | GCC selects its runtime by `-marm` and the byte order as well; the engine passed neither | target metadata | `aros-tools`, fixed; `ISA_ARM_FLAGS` of `configure.in` |
| 10 | arm-raspi, rv32-esp32p4 | `'z1' is not a relative library` while compiling `mesa3dgl.library` | the zlib recipe tests `ROM_OPTIMIZATION_CFLAGS`, which `configure.in` sets for m68k only; the transpiler did not know the value and dropped `z1.library` | source semantics | `aros-tools`, fixed |
| 11 | rv32-esp32p4 | `nothing provides .../boot/aros-esp32p4.bin` for `kernel-bsp-image-esp32p4-riscv` | the recipe of the kernel links the core image with handwritten rules (`core.elf`, then `objcopy`) that are not modelled; the modules themselves build | source semantics | `aros-tools`, open |
| 12 | all with Mesa or BFS | `errno.h` without the POSIX names in libssh and lavapipe, `unknown type name 'uint32_t'` in BFS | once include directories led the search, a port that names `$(AROS_INCLUDES)` got the plain C headers first; directories named with `-iquote` only were passed as `-I` as well | engine; source semantics | `aros-tools`, fixed |
| 13 | Raspberry Pi | the boot stops before `dos.library`: undefined `sdcard_Udelay` and others in `sdcard.device` | a source list composed of other lists lost the files of those lists; the driver also defines one function twice, which `LDFLAGS` allows on aarch64 | source semantics; engine | `aros-tools`, fixed |
| 14 | pc-x86_64 with LLVM on macOS | the configure script of `grub2-aros` fails | the recipe passes `-Wa,--32` and lets clang call the linker of the build host | engine | `aros-tools`, fixed in the compiler of configure packages |
| 15 | pc-x86_64, rpi-aarch64 with LLVM | none; found by comparing the switches | the engine passed neither the code model nor `-mno-red-zone` of `configure.in` | target metadata | `aros-tools`, fixed |
| 16 | Raspberry Pi | the kernel image needs `kernel_resource.o`, `exec_library.o` and `task_resource.o` from `AROS_RPI_CORE_KOBJ_DIR` | the recipe links `core.elf` with a handwritten rule that was not modelled; the board preset that named the Pi model was lost with AROS-NX | source semantics; engine | `aros-tools`, fixed |
| 17 | arm-raspi with LLVM | the kernel image does not boot to the shell. The bootstrap reports `Unknown relocation 4`; without that entry the kernel starts and stops with "Stack extends out of range" after `usb2otg.device` | clang leaves `R_ARM_LDR_PC_G0` for a load inside one section, which GNU `as` resolves; the cause of the stack alert is not known | compiler difference | open |
| 18 | arm-raspi with LLVM | `LoopStrengthReduce.cpp` of LLVM 23.1.0 does not compile: `std::max` with `unsigned long` and `unsigned int` | `SmallBitVector::size_type` is `uintptr_t`, which AROS defines as `unsigned long`, while `size_t` is `unsigned int` on arm | port source | open |

Two results were started in QEMU with the LLVM 23.1.0 packages, both built on
macOS from `next` or `b75c35803a`:

- pc-x86_64: the complete system builds, except for the example `demo1` of
  codesets, which does not compile with clang. The boot ISO reaches the Wanderer
  desktop.
- rpi-aarch64: the kernel image and the ROM package boot on `raspi4b` and
  `raspi3b` into a shell. The system volume came from an AROS nightly.

Some steps are read only after the ports are unpacked, during the configuration
of a real build. On rpi-aarch64 with LLVM these stopped there as well and are
fixed with gaps 2 and 3:

- A search path below the ports directory that no fetch of the recipe owns made
  the whole `mesa3d-linklib-galliumvm` declaration disappear.
- The Mesa recipes call `$(FLEX)`, and edit a generated file with `sed -i`.
- The patch of the LLVM archive is rooted above the CMake project.

The AOM library then builds on upstream for rpi-aarch64 with LLVM.

The transpile and preset checks do not read the build host, so gaps 1 to 6 were
expected on Linux too; this run did not repeat them there. The Linux hosts are
covered by the v0.4.0 release for `ffe26671f1` only.

### U2: Source-independent engine data

Move the engine input manifests and support files into `aros-tools`, bound to
the digests of the upstream files they describe. Add the upstream recipe
capabilities that 1,512 commits introduced (for example new source layouts),
following the versioned-capability rule of the September migration. Remove
the requirement for a source-side toolchain lock.

Acceptance: `aros build` configures and transpiles upstream `master` for all
four profiles; altered-input counterprobes fail closed.

### U3: Toolchain recipes

Build each compiler from upstream's crosstools recipes through
`aros toolchain build`. Offer the generic reproducibility fixes upstream and
carry them meanwhile as a digest-bound overlay. Prove A/B byte identity
locally (m6, picard) before any hosted run.

Acceptance: A/B-identical compiler packages for every lane in the matrix on
local runners; overlay entries each map to an upstream pull request.

### U4: SDK generation

Generate the SDKs without source-side export scripts. Consumer contracts and
probes move to `aros-toolchains`; the export logic moves to `aros-tools`.

Acceptance: identical SDK digests on two hosts for each profile, and the
probes compile and link against each SDK.

### U5: Producer switch

Point every `aros-toolchains` workflow, pin and contract at upstream AROS:
`AROS_SOURCE_REPOSITORY`, the source commit pins, `upstream_commit` and
`source_commit` fields, host prerequisites, locked third-party sources and
the source preflight. Retire the separate `upstream-aros` checkout, which
becomes the only checkout.

Acceptance: a `qualify-v2` run on upstream passes; a `qualify-v2-full` run
and an rc follow only with explicit approval.

Progress on 2026-12-08: aros-tools 0.6.18 is the locked runtime
(aros-toolchains#183), the V1 produce path is gone (aros-toolchains#184), and
a compiler-only selection no longer loads the compatibility ports lock, whose
`zlib.tar.gz` collided with the upstream source closure (aros-toolchains#185).
The first gnu-rv32 compiler run on upstream (aros-toolchains run 48120705029)
built GCC 16.2.0 on all six lanes, then failed the package gate (AX0601):
`libgcc.a`, `libstdc++.a`, `gmp.h`, `mkheaders.conf`, the fixed headers and
`libdep.so` still contain build prefixes. Upstream's `tools/crosstools/gnu`
does not pass the prefix maps to target libraries and build dependencies,
and it has no neutral-prefix staging. AROS-NX solved this in its relocatable
GNU release recipes (AROS-NX commits fc63183b38 and 2ea71a8656). Those changes,
or an equivalent owned by aros-tools, are the next step before any compiler
group can pass.

### U7: LLVM as an additional family (after the first GNU release)

Add LLVM groups for pc-x86_64, rpi-aarch64 and arm-raspi beside the GNU
groups, built from upstream's `--with-toolchain=llvm` recipes. U2 to U5 keep
the compiler family a matrix dimension (target defaults, SDK contracts,
producer groups), so this milestone adds data and qualification rather than
restructuring. Starting points: the engine's existing LLVM capabilities, the
LLVM 23 determinism fixes proven in V2, and upstream's changed
`workbench/libs/llvm` recipe (AT0003 in the baseline).

Acceptance: A/B-identical LLVM compiler packages and SDKs for the three
profiles, released alongside the GNU groups.

### U6: Retire AROS-NX

Remove the AROS-NX workflow page, CLI wording and the "AROS-NX" names in the
engine's messages; close AROS-NX#120 and epic #526; archive AROS-NX with a
pointer to upstream.

Acceptance: no remaining reference to AROS-NX in either repository, except
dated historical evidence.

## Decisions

- Upstream `master`, pinned to an exact commit per producer release.
- One compiler family and version for every target: GCC 16.2.0 with
  binutils 2.47, selected through upstream's `--with-gcc-version` and
  `--with-binutils-version`. Upstream's literal defaults (GCC 6.5.0 for arm
  and aarch64, 10.5.0 for x86_64) are not used; GCC 16.2.0 is the version
  upstream maintains for riscv and aarch64. The LLVM groups of the V2 matrix
  are replaced by GNU groups, so engine capabilities that exist only for LLVM
  profiles (Mesa, GRUB, AHI, WirelessManager, AOM) need GNU variants in U2.
- The compiler family stays a matrix dimension everywhere. LLVM returns as an
  additional family in U7, after the first GNU release.
- Determinism stays a release gate. Local runners are a second witness.
- The checkout stays pristine. Overlays live in private copies and are bound
  to the upstream file digests they replace.
- Epic #569 (split qualification evidence) continues; it is independent of
  the source.

## Risks

- Upstream moves quickly. Pins are exact; drift is detected by digests, not
  by tolerating changes.
- Upstream may decline a recipe fix. The overlay then stays and is documented
  as a permanent producer patch.
- The rv32-esp32p4 SDK depends on upstream's ESP32-P4 port state, which open
  pull requests still change.
