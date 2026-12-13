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
x86-64, Raspberry Pi ARM and AArch64, and both Guition P4 panel revisions.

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
require their own evidence. The Guition SDK profiles do not specify a
flash layout. Native boot qualification requires an independent build
contract that identifies the kernel, BSP and media layout.
