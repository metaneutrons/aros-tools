# Native SDK control data

The transpiler embeds the target catalogue in
`crates/aros-common/config/aros-targets.toml` and the SDK configuration,
probe sources and policy templates in `crates/aros-common/config/sdk-control/`.
Run `aros-transpiler --print-sdk-control` to read schema 1 without a checkout.
The bundle carries the original TOML and template JSON text and a map of
relative asset names to UTF-8 content.

The aros-toolchains producer combines this bundle with a clean pinned AROS
checkout. It emits a separate directory containing the catalogue, per-profile
contracts, SDK assets and a digest manifest. Select this directory with
`--native-producer` or `AROS_NATIVE_PRODUCER`. Supply the independently
approved contract digest with `--native-consumer-contract-sha256`. A local
export alone cannot establish trust in that digest.

Only `aros-targets.toml` and the `sdk-control/` input namespace resolve under
the producer. Native recipes and configuration sources remain under AROS.
Both the initial read and physical source replay use the selected owner.
CMake tracks both sets of files for reconfiguration.

## Provenance and scope

The initial policies, Make fragments and C/C++ probes derive from
`compiler/sdk/` and `arch/riscv-esp32p4/native-sdk/` in AROS-NX
`d658d3cf38bb4f0e57b27fb6227a8b2a459a05c8`. The built-in catalogue retains
OpenSBI without assigning it an SDK contract. The SDK profiles cover PC
x86-64, Raspberry Pi ARM and AArch64, the Guition distribution and both fixed-panel P4 profiles.

The port to metaneutrons/AROS next changes these inputs.

- Mesa and TARGET_HOSTTESTS come from the pinned source. LLVM uses 23.1.0.
- The fetch input is `scripts/fetch.sh`. Only P4 uses the native
  `arch/riscv-esp32p4/boot/kobj-romtag.ld` script.
- Guition compiler flags come from the native board selection. The historical
  D1001 configuration and media assumptions are excluded.
- STACK_MODULE_RTLIBS is local to AROSTCP's stack.cfg. MetaMake does not
  import that file as a project global. The explicit absence preserves the
  unresolved marker from tools/MetaMake/var.c. GNU Make still evaluates the
  local conditional. The contract binds stack.cfg.
- The native RISC-V Exec recipe no longer declares the historical optional
  MetaMake edges. The template retains the recipe digest without those exemptions.

## Source-owned SDK products

The common profile binds ECHO and the configured empty ROM optimization
flags. The embedded Make projections bind RM from the host configuration.
The SDK supplies an empty initial `INCLUDE_FILES` list, matching the
expansion of the unassigned variable under isolated GNU Make. An explicit
list, a local assignment or an unresolved include still needs its own proof.

- Architecture include flags can follow an explicit handwritten virtual edge.
  The source effect, declaration and output keep their original identities.
  An object route needs its own proof. A role-first lane also requires the
  primary CPU directory and a separate matching client edge.
- Finite fetched header lists require an unambiguous extraction directory,
  a declared directory rule, and a literal copy command.
- An SDK text owner can write a literal pkg-config file or derive a header
  from its adjacent template using numeric first-match substitutions.
  The latter needs matching order-only and MetaMake fetch prerequisites.
- An obsolete archive member check is confined to the declaring module's
  normal and relative client archives. The runner checks both paths before
  removal and forces a rebuild if the literal member marker is present.

The tests in `crates/aros-transpiler/tests/sdk_literal_reference.rs` use the
selected AROS recipes with a temporary extraction tree. They compare Make
and CMake output, exercise both archive repairs and reject symlink escapes.

SDK consumer validation does not qualify firmware, boot media, runtime ABI or
a signed release. The signed compiler pipeline still needs a separately
authenticated producer binding before it can consume these exports.

## Character data and SDK headers

Upstream commit `46b7022a6e` moved the character tables out of the C
runtime build. The SDK inventory binds the stdc recipe, the charset
library recipe and interface definition, and its public header. The
`compiler-stdc` target requires `workbench-libs-charset-includes`, which
must reach `includes-copy` and stage `libraries/charset.h`. The current
SDK profiles declare no host C generator for this path. Historical
generator contracts retain their original admission rules.

The runtime target `workbench-locale-charsets-quick` owns the mapping
tables, Unicode data and preferences. Testing those products requires
a separate native locale build with a known UnicodeData input.

## Qualification boundaries

The fork now declares the PC Exec and arossupport header selectors,
the GNU atomic selector, the TIFF pkg-config owner and the libssh
object aggregate. The x86-64 cgfx recipe uses the empty assembly
default. The [SDK contract](sdk-artifact-contract-v2.md) describes the
independent object, dependency and archive checks.

Source inventory preparation is a prerequisite for materializing archive
inputs. Complete graph publication, SDK builds and application links each
require their own evidence. An SDK selection alone cannot qualify a flash layout. Native boot qualification requires an independent build
contract that identifies the kernel, BSP and media layout.

Native KOBJ rules require an absolute `AROS_SOURCE_DIR`. The engine seals
this root and `CMAKE_BINARY_DIR` into each link configuration. A linker
script, object or file dependency must stay within its assigned tree
both before and after symlink resolution. The build rechecks these paths
even when the previous KOBJ is current. Generated inputs still require
an explicit producer in the build tree. Run `NativeKobjTest.cmake` with
separate source and build directories to exercise this contract.

## Guition combined application

Use `esp32p4-guition` as the primary qualification target. The distribution
and the two fixed-panel targets each have their own schema 2 build binding.
Use the profile's `native_build_contract` under the producer and its
independently approved SHA-256 from the `build_contracts` map. Pass
`--native-profile`, `--native-contract-sha256` and the target selectors.
Adding `--validate-native-build-only` checks the binding and reports the
encoded partition table digest without publishing a compilation graph.
The consumer digest and the build digest are distinct.

The distribution builds in a fresh directory with
`make P4_PROFILE=guition kernel-distribution-esp32p4-riscv`. The Make preset
selects GPIO0-reset wiring, automatic JD9165 detection, Wi-Fi, 16 MiB A/B
flash and the SD desktop. The same combined `aros-esp32p4.bin` fits either
5 MiB OTA slot. Check the linked Wi-Fi package inside the application
segments. The separate `aros-desktop-sd.img` is a writable 64 MiB disk
with a FAT32 partition starting at sector 2048. Recovery stays in flash.

Leave `AROS_TEST_P4_BOARD` unset for this distribution. Also run the
individual `jc1060p470c-v1` and `jc1060p470c-v2` selections. Each uses its
own digest pair, fixed panel, `P4_WIFI=0` and `P4_SYSTEM_VOLUME=flash`.
Use separate build trees. The fixed-panel target is
`kernel-package-esp32p4-ab`. Hardware qualification of automatic detection
requires the same distribution binary on both panels.

Use the clean checkout as `AROS_TEST_P4_SOURCE` and its revision as
`AROS_TEST_P4_SOURCE_EXPECTED_HEAD`. Set `AROS_TEST_NATIVE_PRODUCER` to
the separate producer directory and supply the reviewed per-profile
`AROS_TEST_NATIVE_CONSUMER_SHA256` and `AROS_TEST_NATIVE_CONTRACT_SHA256`.
For the CLI export test, set `AROS_TEST_SOURCE_ROOT` to that same checkout
and `AROS_TEST_REVISION` to the same full commit ID.
Run the opt-in `p4_source_consumer`, `sdk_smp_header` and
`native_source_contract` tests. The CMake probe
`engine/tests/GuitionMediaTest.cmake` takes the same build pin via
`AROS_NATIVE_BUILD_CONTRACT_SHA256`, plus `AROS_SOURCE_DIR`,
`AROS_NATIVE_PRODUCER`, `AROS_TRANSPILER_BIN` and `AROS_TARGET_PROFILE`.
For the physical media test supply `AROS_TEST_NATIVE_MEDIA_SD` for the
distribution in addition to the bootloader, vendor table, app and BSP.

For embedded layouts the transpiler resolves the active Make rules for
the package, binary object and ELF link. The package path must match one
registered producer. The object follows the ordered KOBJs and precedes
the resolved archives and compiler runtime. Changing the package, recipe
or objcopy tool invalidates the object. The link still requires the source
linker script and the native verifier still checks SRAM residency.

Run the opt-in `selected_p4_embedded_link` test with each digest pair.
`engine/tests/NativeCoreTest.cmake` exercises package replacement and a
no-change rebuild with a synthetic ELF. Provide clang, ld.lld and an
ELF-capable llvm-objcopy or GNU objcopy on PATH.

The linker keeps the package input section `.p4_bsp` between `__p4_bsp_start` and
`__p4_bsp_end`. Check this interval against the original package, verify
the embedded bytes and the application hash with ESP-IDF tools, and
compare the table digest with the IDF partition generator at offset
`0x20000`. Each OTA slot accepts the same combined application. The
recovery volume has AROS type `0x41`. It holds no separate BSP partition.

The native A/B bootloader requires the pinned IDF patch, rollback support
and the board's A/B defaults. Schema 1 split-media assembly rejects this
layout. A successful native build does not qualify CMake graph closure,
a hardware boot, OTA switching or rollback.

For native core verification, point `AROS_CROSS_TOOLCHAIN_ROOT` at the
installed package containing its own verified `toolchain-manifest.json`.
A byte-verified development prefix with only `toolchain-local.json` cannot
supply this evidence. Never copy a manifest from a different installation.

The bound Make configuration supplies the Release optimization default
through `OPTIMIZATION_CFLAGS`. A single supported optimization flag takes
precedence over the CMake default. Per-recipe flags remain local. GNU
RISC-V core links preserve the input ABI attributes in a non-loadable
section before the platform script processes discarded sections. Verify
the resulting ELF and check the size of the complete application image
including its embedded package against the source-defined slot limit.
