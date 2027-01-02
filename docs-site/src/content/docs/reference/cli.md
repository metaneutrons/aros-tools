---
title: Command reference
description: Public aros commands, their boundaries, and the canonical option reference.
---

The executable is `aros`. The tables below cover the current
[command model](https://github.com/metaneutrons/aros-tools/blob/main/crates/aros-cli/src/main.rs)
and [handlers](https://github.com/metaneutrons/aros-tools/blob/main/crates/aros-cli/src/commands.rs).
Use `aros <command> --help` for the option list of your installed version.

**Checkout required** means run from within the intended AROS source tree.
Discovery searches upward; it does not select a neighboring repository.

## Global options

| Option | Values / behavior |
| --- | --- |
| `--diagnostic-format` | `human` (default) or `json`; errors go to stderr |
| `--log-level` | `off` (default), `error`, `warn`, `info`, `debug`, `trace` |
| `--log-format` | `human` (default) or `jsonl` |
| `--log-file PATH` | Explicit local log destination |

A non-`off` log level requires a file. In the frontend, supplying only a file
enables `info`; an explicit `--log-level off` or `AROS_LOG_LEVEL=off` disables
logging and creates no file. A command-line level overrides the environment.
[Environment variables](/aros-tools/reference/configuration/#environment-variables)
and [component logging differences](/aros-tools/reference/diagnostics/) are
documented separately.

## Complete public CLI inventory

Every visible frontend leaf command is listed below. The source-derived
[generated CLI contract](/aros-tools/reference/cli-contract/) records its
current options, defaults, values, environment bindings, and parser-level
conflicts. Both references are checked against the built CLI, so exposing a
command or changing a public argument requires an intentional documentation
update. The hidden `__metamake-fetch` lifecycle bridge is deliberately excluded.

### Setup, source and product workflow

| Command | Effect and boundary |
| --- | --- |
| `aros setup` | Install the declared host compiler, or a selected/all cross-toolchains when a preset is supplied |
| `aros host-compiler install` | Install the managed host LLVM compiler |
| `aros build-tools build` | Build the CMake helper suite from the explicitly selected tools workspace |
| `aros build-tools check` | Verify the required CMake helper suite and version agreement |
| `aros source init` | Clone and configure a new AROS checkout atomically |
| `aros source sync` | Validate and fast-forward a clean attached checkout from its reviewed upstream |
| `aros install` | Publish one verified, extracted eight-program native suite atomically |
| `aros build` | Configure the embedded CMake engine and build one target preset |
| `aros clean` | Preview or remove exactly one selected preset, or explicitly the checkout's complete `build/` directory |
| `aros test` | Run the PC x86 QEMU boot checker and retain its evidence |
| `aros cache status` | Passively report the bounded cache-family roots and compiler backend observations |
| `aros cache compiler status` | Passively project compiler backend availability without starting a backend |
| `aros cache compiler prepare` | Claim an empty private root for one local-only compiler-cache backend |
| `aros cache compiler stats` | Query statistics only through one prepared AROS-owned local compiler-cache namespace |
| `aros cache compiler reset-stats` | Preview or token-confirm reset of backend counters in one prepared local namespace |
| `aros cache compiler clear` | Preview or token-confirm clear of one prepared AROS-owned local compiler-cache namespace |
| `aros cache archives status` | Passively observe the shared compiler-archive cache root |
| `aros cache archives list` | List one selected host or cross-toolchain archive without hashing bytes |
| `aros cache archives fetch` | Acquire and verify one selected archive without extracting or installing it |
| `aros cache archives verify` | Verify one selected archive's declared byte identity only |
| `aros cache archives keep` | Retain one selected archive under a named no-clobber reference |
| `aros cache archives release` | Preview or token-confirm release of one named archive retention reference |
| `aros cache archives remove` | Preview or token-confirm removal of one exact selected archive |
| `aros cache cargo status` | Passively observe one explicit Cargo vendor-cache parent root |
| `aros cache cargo list` | Resolve one exact Cargo generation selection, then read its receipt without hashing its vendor tree |
| `aros cache cargo fetch` | Populate or strictly reuse one selected immutable Cargo vendor generation |
| `aros cache cargo verify` | Fully validate one selected Cargo vendor generation against its lockfile and receipt |
| `aros cache cargo keep` | Retain one selected verified Cargo vendor generation under a named no-clobber reference |
| `aros cache cargo release` | Preview or token-confirm release of one named Cargo retention reference |
| `aros cache cargo remove` | Preview or token-confirm removal of one exact Cargo vendor generation |
| `aros cache genmf status` | Passively observe one explicit GenMF cache parent root |
| `aros cache genmf list` | Select current GenMF inputs and list immutable-generation metadata without reading expansions |
| `aros cache genmf verify` | Fully validate immutable GenMF expansions selected by current source inputs |
| `aros cache genmf refresh` | Regenerate current references and prove every existing immutable generation matches |
| `aros cache genmf keep` | Retain every verified generation in the exact current GenMF selection |
| `aros cache genmf release` | Preview or token-confirm release of one named GenMF retention reference |
| `aros cache genmf remove` | Preview or token-confirm removal of one current input-selected immutable generation |
| `aros cache sources status` | Passively observe one explicitly selected source-cache root |
| `aros cache sources list` | List selector-declared source entries without hashing payload bytes |
| `aros cache sources fetch` | Populate missing reviewed source objects without replacing existing ones |
| `aros cache sources verify` | Measure selected source objects and verify every declared lock identity |
| `aros cache sources keep` | Retain one fully verified reviewed source closure under a named reference |
| `aros cache sources release` | Preview or token-confirm release of one named source retention reference |
| `aros cache sources remove` | Preview or token-confirm removal of one role-selected source object |
| `aros golden capture` | Capture a reviewed transpiler-output baseline |
| `aros golden verify` | Compare recorded transpiler output with a baseline, or update it explicitly |
| `aros completions` | Generate a deterministic Bash, Zsh, or Fish completion script from the visible command model |
| `aros info` | Report the discovered checkout, host and toolchain state |

### Released-toolchain consumer and local-store controls

| Command | Effect and boundary |
| --- | --- |
| `aros toolchain plan` | Read-only inspection of explicit native-producer inputs; experimental |
| `aros toolchain build` | Build one controlled local native candidate; experimental and local-only |
| `aros toolchain install` | Install the lock-selected host/profile artifact or verify an explicit local prefix |
| `aros toolchain list` | List the lock entries applicable to the current host |
| `aros toolchain inventory` | Read-only bounded scan of store metadata without downloading or executing a toolchain |
| `aros toolchain import` | Preview then import one verified local prefix into the owned managed store |
| `aros toolchain register` | Preview then record a non-owning receipt for one verified external prefix |
| `aros toolchain select` | Preview then atomically select one complete released lock for this checkout |
| `aros toolchain remove` | Preview then remove one exact, unreferenced owned import only |
| `aros toolchain gc` | Preview then reclaim eligible unreferenced owned imports only |
| `aros toolchain verify` | Verify an installed or explicit local cross-toolchain for one preset |
| `aros toolchain path` | Print the verified cross-toolchain prefix for one preset |

### Developer SDK artifacts and management

| Command | Effect and boundary |
| --- | --- |
| `aros sdk verify-source` | Bind an independently selected SDK identity to its clean committed checkout, engine-free projection and sealed source ABI contract; no build or writes |
| `aros sdk build` | Verify source, generate and link its SDK, package that generation and optionally export complete local execution evidence |
| `aros sdk package` | Package a source-produced Developer tree against an explicit source/ABI identity and inventory digest; local only |
| `aros sdk verify-package` | Read back all local package members and payload bytes against independent archive, tree and identity selections |
| `aros sdk verify-generation` | Read back the selected compiler, SDK package, generation record and complete portable link evidence without executing builds; not job authentication or release admission |
| `aros sdk sbom` | Verify one local SDK package and write deterministic SPDX metadata to an absent file outside that package; no release admission |
| `aros sdk extract` | Verify then extract into one absent directory and recheck the payload; not managed installation |
| `aros sdk download` | Acquire the exact lock-selected archive and manifest, then verify the complete payload without installation |
| `aros sdk install` | Install or fully verify reuse of one lock-selected SDK in the content-addressed store |
| `aros sdk list` | List bounded store metadata without hashing or executing payloads; integrity remains unchecked |
| `aros sdk select` | Preview one project lock; apply only with the exact confirmation token after full SDK verification |
| `aros sdk verify` | Fully verify the exact lock-selected installed SDK; never repair corrupt files |
| `aros sdk path` | Print the fully verified installed SDK path for application build tools |

SDK identity is target/ABI-specific, not build-host-specific. Local packaging,
package verification and extraction require independent identity/tree digests
and an absolute `--forbidden-prefix` to scan for build-path leakage.

Compiler and SDK artifacts share the `aros-toolchains` release model; SDK
product versions remain separate. This is not a claim of a published SDK or
Vanilla runtime ABI compatibility.

`verify-source` requires `--identity FILE --identity-sha256 SHA256`,
`--source-dir DIR`, `--materialized-source-dir DIR` and `--source-preset NAME`.
The original must be clean with initialized submodules. The projection must
match raw Git contents with only top-level `cmake/` omitted. Commit/tree bind
the original; `content_sha256` binds that normalized projection. Contract digest,
target triple and all ABI facts must match the source's sealed declaration:
GNU native-consumer-v2 or the generic SDK-consumer contract. The source preset
must name exactly one of these; a failed declaration never triggers fallback.
This command does not generate an SDK, prove execution or authorize packaging
or publication. Its JSON assurance is
`local-source-binding-not-execution-or-release-admission`.

`build` uses the same source/identity selectors plus explicit compiler-package,
native execution and output inputs. Its generation epoch comes from the verified
SDK identity; there is no separate `--consumer-source-date-epoch`, candidate-root
or SDK tree-digest selector. Generation requires a family-v2 compiler matching
the source preset's compiler profile: GNU for a native-consumer-v2 contract,
LLVM for a generic SDK-consumer-v1 contract. Mixed selections are rejected
before compatibility preparation.
LLVM library validation supports original/relocated C/C++ links and
source-selected CMake SDK roots, with independent retained readback.
Its opt-in six-phase SDK executor records source-bound v6 evidence and exports
closed LLVM link proofs for rootless readback. These proofs check the selected
commands and retained bytes; they do not authenticate CI jobs or SDK packages.
LLVM generation records additionally bind the source-derived CMake SDK binding.
Local generation and link validation are not CI or release qualification.
`--generation-record FILE`, `--output-dir DIR` and
repeatable `--sdk-forbidden-prefix DIR` are required. The record and package
destinations must be absent and disjoint from source and execution inputs.
The six compatibility phases and four ordinary original/relocated C/C++ links
must pass before packaging. Source changes or stale retained evidence fail.
The command does not sign, publish or authenticate execution; its assurance is
`local-generation-binding-not-release-admission`.

External SDK selection requires `--release-lock FILE --lock-sha256 SHA256`. Commands do
not discover a latest release or trust a downloaded lock as its own authority.
`install --archive FILE` verifies a local archive instead of downloading;
it conflicts with `--cache` and `--offline`. Otherwise download/install may
acquire missing locked bytes over HTTPS; `--offline` forbids network access.
Existing poisoned cache entries and corrupt installations are rejected,
not replaced. The default store is `AROS_HOME/sdks`; `--store` and `--cache`
accept explicit absolute roots. `list` does not create an absent store.

`select --project-lock FILE` previews a portable, version-controlled application
lock without writing it. Add `--apply TOKEN` from that exact preview to publish
the selection. One lock selects one target/ABI; multi-target projects use
separate files. The SDK must already be installed. Changed inputs, malformed
existing locks and target/ABI replacements are rejected.

Download, install, verify and path accept either `--project-lock FILE` or the external
`--release-lock FILE --lock-sha256 SHA256` pair, never both. A project lock is
explicit local application configuration, not publisher authentication.
This lets a fresh application checkout install its checked-in SDK selection.
Download/install never rewrite that file or select a different SDK implicitly.

The installed SDK is an application-build input, not the AROS source build's
SDK generation directory. `path` does not change CMake generation settings.
These commands neither build the SDK nor publish a
release. Hash consistency is not publisher authentication.
The [SDK artifact contract](https://github.com/metaneutrons/aros-tools/blob/main/docs/sdk-artifact-contract-v2.md)
defines the format, project selection and remaining release boundary.

### Native producer control plane

These commands are maintainer-only, explicit local stages. They have no
forge authority: none creates a tag, GitHub release, attestation or package
manager publication. Their exact required options come from the installed
`aros toolchain producer <command> --help`; the local candidate workflow uses
the safe entry stages and explains the required checkout/cache separation.

| Command | Effect and boundary |
| --- | --- |
| `aros toolchain producer overlay` | Generate, or with `--check` verify, the source overlay from the branches named in `toolchains/source-overlays/overlays.toml` |
| `aros toolchain producer recipe` | Construct one non-overwriting recipe from committed source, producer and tools inputs |
| `aros toolchain producer environment` | Write a deterministic build-environment receipt |
| `aros toolchain producer profile` | Read one recipe-bound profile; paired source selectors additionally inspect the committed SDK policy |
| `aros toolchain producer host-preflight` | Probe one profile's native tools and isolated lock-owned Python imports from a prepared cache; no configure, compiler build or release qualification |
| `aros toolchain producer release-plan` | Derive every family-v2 group and host/profile lane from the digest-selected input collection; read-only, no build or qualification |
| `aros toolchain producer materialize-engine-free-source` | Materialize an audited compatibility snapshot without the source-tree engine |
| `aros toolchain producer package` | Create one deterministic local package set from a completed candidate |
| `aros toolchain producer verify-package` | Read back and verify one complete local package set |
| `aros toolchain producer compare` | Compare two complete package sets byte-for-byte and write a receipt |
| `aros toolchain producer repackage` | Repackage a retained, evidence-bound package twice under a closed recovery request |
| `aros toolchain producer validate-recovery` | Re-evaluate recovery eligibility against one isolated release inventory |
| `aros toolchain producer record-qualification` | Record complete qualification claims; explicit `--release-format family-v2` derives every lane from selected bytes and writes one absent output |
| `aros toolchain producer prepare-recovery` | Create a closed recovery request from externally verified qualification facts |
| `aros toolchain producer index` | Advance a complete local release inventory through an explicit index stage |
| `aros toolchain producer compatibility-host-tools` | Print the measured command roles required for native compatibility |
| `aros toolchain producer compatibility` | Execute six package-compatibility phases; GNU consumer-v2 additionally requires ordinary C/C++ SDK links and relocation. `--evidence-dir` exports local evidence, not authenticated origin |
| `aros toolchain producer verify-release-evidence` | Read back every family-v2 A/B package and compatibility lane against independent selections; byte consistency only, not authenticated execution |
| `aros toolchain producer verify-qualification` | Bind complete family-v2 qualification claims to all measured release evidence; byte consistency only, not signature or execution authentication |
| `aros toolchain producer verify-recovery` | Reacquire complete family-v2 qualification and check recovery observations; read-only, no authentication or recovery execution |
| `aros toolchain producer dispatcher-select` | Select the sealed start transport for the protected dispatcher from independently observed provider state; read-only, no authority |
| `aros toolchain producer dispatcher-claim` | Authenticate the signed start, then upload the canonical claim once as the sole asset of the exact empty private draft; one attempt, never retried or replaced |
| `aros toolchain producer dispatcher-verify-claim` | Verify the signed start while exactly one selected claim asset exists on the private draft; read-only, not native or dispatch authority |
| `aros toolchain producer dispatcher-dispatch` | Send the one native dispatch at the immutable tag ref and write its binding subject; never retried, one attempt only |
| `aros toolchain producer dispatcher-verify-binding` | Authenticate the dispatcher's signature of a native-run binding; read-only, not consumption or qualification |

For an SDK-selected `family-v2` index, `--lane-inputs` must also provide a
complete `sdks` map with each product's independent tree/archive SHA-256 and
archive size. The index stages verify SDK packages and include their metadata
in the shared checksum and attestation inventory. SDK publication remains
unqualified until generation and owning-job provenance are authenticated.

The local `package`, `verify-package` and `compatibility` commands accept the optional
`--package-format legacy-v1|family-v2`. When omitted, LLVM keeps its historical
schema-v1 package format and GNU uses compiler-family schema v2. Explicit
`family-v2` enables local LLVM schema-v2 packaging and compatibility extraction;
`legacy-v1` is rejected for
GNU. This format selector does not change release-index, publication,
qualification, or recovery capability.

For a finished-build-bound local package, add `--build-result FILE`,
`--build-result-sha256 SHA` and `--build-work-dir DIR` with explicit
`--package-format family-v2`. The SHA selects the exact build-result file bytes.
The command checks the complete retained phase chain and candidate, not just
the collectors. Guarded JSON output includes the joined result/receipt/raw-tree
and package-tree digests. These options do not authenticate a build or qualify
a release; ordinary packaging remains available without them.

To read back that export on another host, `verify-package` accepts
`--package-measurement FILE`, `--package-measurement-sha256 SHA`,
`--executor-contract-sha256 SHA` and `--executor-binary-sha256 SHA` together,
with explicit `--package-format family-v2`. Select these digests from the
authenticated original owner, not from the export being checked. The result
joins retained build receipts to measured package bytes without opening old
runner paths. It does not authenticate jobs, signatures or release admission.

`producer index` independently selects `--release-format legacy-v1|family-v2`.
The default V1 path requires `--source-lock-filename`. V2 requires independent
`--lane-inputs` and an external `--subject-manifest`; its final stage also
requires the original `--subject-manifest-sha256`. Indexing verifies local bytes,
not signer identity or publication eligibility.

`producer release-plan` reads `toolchain-release-inputs-v2.json` and every
referenced recipe, source lock and profile document from `--directory`.
`--inputs-sha256` must match the independently selected collection bytes.
JSON contains the complete group and host/profile lane set; runner labels and
A/B scheduling remain workflow policy. No archive, index, compiler execution
or signature is required or qualified by this input projection.

`producer profile --source-dir DIR --source-preset NAME` derives the SDK-link
requirement from the clean source revision selected by its recipe. The source
preset must select the requested compiler profile. Consumer-v2 requires ordinary
SDK links; missing or malformed declared contracts fail rather than disabling
the gate. JSON adds `source_policy` with the exact source and contract hashes.
Without both options the command does not inspect source policy and emits no
policy result. This is a read-only input projection, not execution or release
authentication.

`producer verify-release-evidence` requires the complete final family-v2
inventory, an external closed lane selection and independently retained raw
digests for the selection, input collection, index and subject manifest. It
checks every selected A/B package and compatibility report/log/ELF closure,
without executing builds or modifying files. Its result is not release admission.
SDK-bearing inputs also require the exact `sdk_generations` host/profile matrix,
with generation records, four-link evidence and cross-host SDK package equality.
LLVM SDK-style compiler compatibility selects `lanes[asset].llvm_sdk_id` explicitly;
the product must reference that compiler group/profile in the bound release inputs.
The reader never infers this identity from a report.
Recording, qualification verification and recovery require that same matrix;
none accepts a compiler-only selection for an SDK-bearing release.

`producer verify-qualification` adds `--qualification-evidence`,
`--qualification-sha256`, `--policy` and `--policy-sha256` to those arguments.
It requires complete V2 coverage and joins report claims to raw measured files,
including the final checksum, subject-list and provenance bytes.
SDK generation claims bind each product/compiler-profile/host tuple and its
generation, compatibility and link-receipt digests to reacquired bytes. A positive
run attempt is required but not authenticated here. The command is read-only;
signatures, job/artifact origin and publication authorization remain separate.

`producer verify-recovery` additionally requires `--recovery-request` and
`--recovery-request-sha256`. The closed V2 request binds the qualification
digest and exact external run-attempt, tag, signer and fresh-handoff
observations. It checks all original bytes again and rejects expired evidence
and non-absent packaging handoff observations. Replay permits only a
compatibility-harness failure, not an actual compatibility failure; compiler
and comparison failures are ineligible. The protected workflow must authenticate
these observations. The command executes no recovery; historical
`prepare-recovery` and `validate-recovery` remain V1-only.

The five `producer dispatcher-*` commands belong to the protected release
dispatcher of the V2 chain and run against the live GitHub provider with the job
token. `dispatcher-select`, `dispatcher-verify-claim` and
`dispatcher-verify-binding` only read. `dispatcher-claim` uploads the claim once.
`dispatcher-dispatch` first creates the exclusive consumption marker and then
makes the single native `workflow_dispatch`; each is attempted once; an unconfirmed or unknown
answer stops without a retry. Each command writes only to an exclusive file
below a mode-0700 directory and states what it does not authenticate.

`producer repackage --release-format family-v2` executes local packaging-only
recovery for one exact indexed `--asset`. It uses the complete `verify-recovery`
selection, with `--release-dir` instead of `--directory` and
`--source-release-id` instead of `--release-id`. Add two absent extraction
directories, two absent package directories and an absent `--comparison-output`.
All five destinations must have existing nonsymlink parents and remain outside
each other, every selected input/evidence path and every declared forbidden
build root, including existing aliases. The original complete
qualification is checked before and after packaging; the two new package sets
must be byte-identical. These are not new compiler A/B builds. No signing,
network or publication occurs; externally authenticated observations are still
required. Omitted format and explicit `legacy-v1` retain the V1 contract;
V1 package/context flags cannot be mixed with the V2 selection.

`producer record-qualification --release-format family-v2` derives claims from
that complete byte selection. Use `--release-dir` instead of `--directory`,
add the explicit source-run/tag/signer/time fields and a positive
`--source-run-attempt`. The absent absolute `--output` must be outside every
selected root and input path; its parent must already exist without symlinks.
One atomic no-clobber write follows complete validation. The result is byte
consistency, not authentication. Omitting the format retains V1 recording;
V1 report-root flags and V2 selection flags cannot be mixed.

Compatibility verifies the complete package set independently into both fresh
relocation roots using the selected format. It never detects a different format
from a filename or retries a rejected package under another format. LLVM
family-v2 execution emits a package-bound schema-v4 receipt; legacy LLVM v1
keeps its schema-v2 receipt and GNU keeps schema v3. A receipt alone does not
authorize publication or recovery.
For family-v2 packages, the command also reads back the retained reports,
ordered logs and standalone ELF outputs against expectations derived before
execution. Missing, extra or altered evidence fails the command.

The six-phase `compatibility` adapter accepts LLVM and GNU packages. GNU requires
`--source-preset`, an explicit declaration in the measured consumer source's
`aros-targets.toml`; its `toolchain_profile`, CPU, platform and compiler family
must match the package. Source selectors remain separate from compiler profiles.
New source-v2 SDK builds also require `--consumer-source-date-epoch SECONDS`;
select it for the SDK source, independently of the compiler recipe. CMake and
upstream Make receive the explicit value as `SOURCE_DATE_EPOCH`. The recorded
environment digest binds it; no wall-clock or shell default is used. Supply the
same epoch in the SDK package identity. Zero is valid; values above
8,589,934,591 are rejected.
LLVM retains its legacy adapter and rejects `--source-preset`. GNU's v3 compatibility
receipt is local evidence, not release admission. Complete V2 byte read-back
is available; authenticated producer and recovery execution integration remain
unqualified.

Native compatibility consumes the prepared source cache offline in both CMake
and upstream Make. `compatibility-host-tools` includes the archive inspection
and SHA-256 tools; resolve and measure every listed role. A missing source or
tool fails the gate rather than falling back to the runner's PATH or network.


### Physical-board workflow

| Command | Effect and boundary |
| --- | --- |
| `aros board init` | Print or explicitly create a typed model-specific profile template |
| `aros board scan` | Find USB CDC-ECM adapters eligible for local profile pairing |
| `aros board doctor` | Inspect a profile, host prerequisites and built artifacts without mutating hardware |
| `aros board build` | Build the selected board profile's CMake target with its locked toolchain |
| `aros board deploy` | Preview or explicitly stage one verified boot bundle into a local TFTP root |
| `aros board serve` | Run restricted DHCP and read-only TFTP, or inspect the plan without sockets |
| `aros board sd image` | Validate a pinned boot bundle and explicitly create a raw removable-media image |
| `aros board sd scan` | List safe removable disks and optionally generate artifact-bound write tokens |
| `aros board sd unmount` | Preview or explicitly unmount one opaque scanned disk identity |
| `aros board sd write` | Preview or explicitly write a verified image with an exact opaque token |
| `aros board console` | Launch or preview an external serial terminal; no UART driver is embedded |

## Composed image artifacts (experimental)

| Command | Effect |
| --- | --- |
| `aros image build` | Plan a reviewed FAT32 or BIOS ISO profile; compose into a new artifact directory with `--apply` |
| `aros image prepare` | Build and independently verify source-selected external bootloader and partition-table inputs offline; no complete flash image or device write |
| `aros image fetch` | Download the locked external files of a profile and check size and SHA-256 |
| `aros image receipt` | Measure CMake-produced files and complete trees against a clean source checkout and installed toolchain |
| `aros image inspect` | Read back a composed image from `--artifact DIR` and show measured facts |
| `aros image verify` | Check the artifact inventory, SHA256SUMS, image filesystem, embedded files and boot metadata |

All image commands accept `--format human|json`. `prepare` requires an explicit
source root and native preset plus a closed, SHA-256-bound local input document.
It creates a fresh retained preparation below a private `--work-parent`, never
adopts an old vendor build, and does not fetch inputs. See
[native media inputs](/aros-tools/reference/native-media-inputs/).
The composition and artifact-inspection commands can run without a current
AROS working directory; source-bound receipts still require their checkout.
`build` requires `--profile ID --build-root DIR --receipt FILE --output DIR`.
It selects an exact ID from the built-in reviewed registry and requires a
versioned CMake or legacy build receipt. Where the profile declares external
inputs, `--external-root LOCK_ID=DIR` names a directory that has them at their
place on the medium, as `aros image fetch --profile ID --output DIR` writes it.
`--external LOCK_ID:FILE_ID=PATH` names one file and wins over the directory. The
reviewed locks are built in; `--lock ID=FILE` passes one as a file. `fetch` keeps
a file that is there already and refuses one with other bytes; with `--offline`
it only checks. The planner verifies the locks and remeasures
every input. A bound v2/v3 CMake receipt additionally requires `--source-root DIR`
and `--toolchain-root DIR`: the CLI rechecks the clean Git commit/tree, release
manifest and complete installed toolchain inventory before publication. A v1
receipt remains supported but has no source/toolchain binding and cannot be
upgraded by merely passing these flags. `--apply` composes and independently
verifies a new artifact. The manifest distinguishes these origin states;
neither is an authenticated attestation or a successful board boot. No image
command writes a device. ISO composition uses `xorriso` and requires it on the
host. The `pc-bios-iso` profile requires a bound receipt for the complete SYS
tree, including empty directories, plus explicit bootstrap and GRUB inputs.
The composer checks capacity, file placement and the El Torito entry; image
verification alone does not prove a guest boot. For the native PC path,
`aros build --preset pc-x86_64 --target boot-iso` builds the SYS/GRUB dependency
graph, emits a v3 tree receipt and uses this composer. See the
[build workflow](/aros-tools/workflows/build/) for prerequisites and outputs.
Image verification and guest readiness are separate checks. The native PC BIOS
path has a [fresh-build and QEMU qualification](https://github.com/metaneutrons/aros-tools/blob/main/docs/qualifications/bm3-pc-bios.md);
this does not qualify physical-board media or UEFI.
For the Pi 4 and the Pi 5 family, the target `boot-sd` composes an SD card with
the complete system. See the [board workflow](/aros-tools/workflows/boards/).
`aros board sd image` retains its existing v1 bundle behavior.

## Operating system packages (experimental)

| Command | Effect |
| --- | --- |
| `aros package origins` | List the recipe, the fetched archive and the needed libraries of every file of a built system tree as JSON |
| `aros package stage` | Assign every file of a built system tree to a package; write `package.toml` and `files.json` for nxpk |
| `aros package pack` | Pack and sign staged packages with the nxpk program given by `--nxpk` |

Both commands create a new `--output` directory and refuse an existing one. They
do not need a current AROS working directory. `stage` requires `--tree`,
`--source-root`, `--toolchain-root` and `--package-version`; `--slices FILE`
replaces the built-in rules and `--previous DIR` reports changes. `pack` requires
`--staged`, `--tree`, `--nxpk` and `--key`. See
[operating system packages](/aros-tools/workflows/os-packages/).

## Source and repository

| Command | Checkout | Behavior |
| --- | --- | --- |
| `source init PATH` | No | Clone into a new destination; `--upstream URL`, `--fork URL`, optional `--ref REF` |
| `source sync` | Required | Validate a candidate and fast-forward a clean attached branch; `--upstream URL`, `--branch BRANCH`, `--no-transpile` |
| `info` | Optional | Report host/state paths and any discovered target/toolchain contracts; `--format human\|json` |
| `install --source-bin DIR --prefix DIR` | No | Publish exactly eight pre-verified executable files without replacing existing programs |

`source init --ref` requires a full branch/tag ref or exact commit OID and
leaves HEAD detached, even for a branch ref. Omit it to use the clone's default
branch. `source sync --branch` takes a branch name **without** `refs/heads/`
and defaults to `master`. Both default to canonical upstream AROS unless
explicitly changed. Only sync reads `AROS_UPSTREAM_URL`.

Sync requires clean recursive submodules and checks ignored files as well.
It never implicitly merges divergent history.
See [source workflows](/aros-tools/workflows/source/).

Every user-supplied relative filesystem path is interpreted from the directory
where `aros` was invoked. Checkout-relative defaults, including `golden`'s
`build/` baseline root, remain checkout-relative; producer recipe members and
board-config members keep the origins documented by their owning contracts.
`aros` never changes its process working directory during repository discovery.

## Explicit cleanup

`aros clean` requires one scope: `--preset NAME` selects that preset's build
directory, while `--all` selects only the checkout's `build/` directory. They
are mutually exclusive. Add `--dry-run` to print the exact directory without
removing anything. Cleanup never includes archives, logs outside that build
tree, or installed toolchains.

Migration: older unreleased revisions accepted bare `aros clean` and selected
the whole build tree implicitly. Current `aros` rejects an omitted scope before
repository or filesystem work. Replace an intentional whole-tree cleanup with
`aros clean --all`; use `aros clean --preset NAME` for one selected build.

The native installer requires an existing absolute prefix and an input
directory containing exactly the eight expected regular executable files. It
checks their inventory, modes, sizes, and snapshotted bytes before publishing;
release identity, version matching, and provenance verification are upstream
release-preparation responsibilities. A Cargo output directory contains
additional files and is **not** an `install --source-bin` input. Use PATH for a
source build or the verified archive installation procedure.

## Toolchains and helpers

Consumer toolchain/host-compiler commands require an AROS checkout, except
store inventory and explicit local management (`import`, `register`, `remove`, `gc`). The experimental native producer instead
requires three explicit source roots and works from any directory.

| Command | Inputs and effect |
| --- | --- |
| `setup` | No preset: install the managed host compiler; `--preset NAME`: install that target; `--all`: attempt every configured target |
| `host-compiler install` | Managed host LLVM installation; supports `--force`, `--offline` |
| `toolchain install` | Requires `--preset NAME`; supports `--force`, `--offline`, `--local DIR` |
| `toolchain list` | Show lock entries for the current host; `--format human\|json` |
| `toolchain inventory` | Read-only metadata scan of the installed store; checkout optional; supports absolute `--store DIR`, bounded `--max-entries N`, and `--format human\|json` |
| `toolchain import` | Checkout optional; preview then token-confirmed bounded, no-follow import of a manifest-verified local prefix into a no-clobber managed envelope; supports absolute `--source DIR`, optional `--store DIR`, `--apply TOKEN`, and `--format human\|json` |
| `toolchain register` | Checkout optional; preview then token-confirmed bounded validation and non-owning receipt for an external local prefix; supports absolute `--source DIR`, optional `--store DIR`, `--apply TOKEN`, and `--format human\|json` |
| `toolchain select` | Requires an AROS checkout; preview then token-confirmed atomic selection of one complete TOML v1 release lock plus a derived non-authoritative project-reference receipt; supports absolute `--release-lock FILE`, optional `--store DIR`, `--apply TOKEN`, and `--format human\|json` |
| `toolchain remove` | Checkout optional; preview then token-confirmed removal of one exact, owned managed import only from a private single-user store; requires `--managed-id SHA256`, optional `--store DIR`, `--apply TOKEN`, and `--format human\|json` |
| `toolchain gc` | Checkout optional; preview then token-confirmed reclamation of eligible owned imports only from a private single-user store; supports optional `--store DIR`, `--apply TOKEN`, and `--format human\|json` |
| `toolchain verify` | Requires `--preset NAME`; optionally verify `--local DIR` |
| `toolchain path` | Requires `--preset NAME`; print the verified prefix; optionally `--local DIR` |
| `toolchain plan` | Experimental read-only producer inspection; explicit roots and recipe, no checkout discovery or build |
| `toolchain build` | Experimental controlled local native candidate; explicit roots, prepared and verified cache inputs, fresh isolated snapshots and bounded cancellation |
| `toolchain producer` | Low-level native producer operations for exact recipe, cache, package, comparison, compatibility and recovery inputs; maintainer-only, never a publication shortcut |
| `build-tools build` | Build helpers from the explicitly selected tools source workspace; checkout optional |
| `build-tools check` | Probe the six mandatory CMake helpers and their versions; checkout optional |

`setup` also accepts `--force` and `--offline`. Its `--local DIR`
requires `--preset` and conflicts with `--all`.
`--force` refreshes an archive cache, not an installed tree.

For helper source builds set `AROS_TOOLS_SOURCE_DIR` to the tools checkout.
Installed suites normally need only `build-tools check`.
See [toolchain workflows](/aros-tools/workflows/toolchains/).

### Structured inspection

`aros info --format json` emits the versioned `aros-info-v1` document. It
separates observed host-compiler status (`verified`, `unverified`, or
`invalid`), state paths, embedded CMake-engine identity, optional compiler
cache discovery, and checkout availability. Outside a checkout,
`checkout.state` is `unavailable` and checkout-specific fields are `null` or
empty; the command does not create a state directory.

`aros toolchain list --format json` emits `aros-toolchain-list-v1`. It lists
only lock artifacts for the current host. Each entry records its profile,
triple, lock enablement, and two deliberately separate observations:
`status` is `disabled`, `available`, or `installed`; `verification` is
`unavailable`, `metadata-only`, or `verified`. `available` and
`metadata-only` mean that the lock describes an enabled artifact but no
complete local installation was verified. Neither inspection command downloads,
installs, or executes a compiler.

### Shell completions

Generate a script for one supported shell and load it using that shell's normal
completion mechanism:

```sh
aros completions bash > aros.bash
aros completions zsh > _aros
aros completions fish > aros.fish
```

The scripts are generated from the same visible command model as `--help` and
contain visible subcommands, options, and positional enum values. They never
expose the internal `__metamake-fetch` bridge. Generation is pure: it neither
discovers a checkout nor accesses the network, state store, cache, or log
destination. Regenerate the script after upgrading `aros` rather than editing
it by hand.

### Experimental producer inspection and local candidate build

```sh
aros toolchain plan --preset pc-x86_64 \
  --recipe /work/recipe.json --source-dir /work/AROS \
  --producer-dir /work/aros-toolchains --tools-dir /work/collector-tools \
  --format json
```

All five selections (`preset`, `recipe`, `source-dir`, `producer-dir`,
`tools-dir`) are mandatory. The roots must match the recipe's exact Git
commits/trees. `tools-dir` selects the recipe's collector source, not necessarily
the current frontend's source. A trusted Git supporting `--no-lazy-fetch` and
locally prepared Git objects are required; inspection never fetches them.
Use regular recipe/input files without symlink ancestors.

Optional `--work-dir`, `--output-dir`, `--cache-dir`, positive `--jobs` and
positive `--timeout-seconds` describe a native build; omitted values stay null.
No directories are created, no locks reserved and no cache contents scanned.
Native planning and execution have one fixed input policy: they accept only a
prepared, verified cache and never fetch. There is deliberately no native
`--offline` flag or environment override to select a second mode.
`--format human|json` controls stdout independently of `--diagnostic-format`.
As with other commands, explicit `--log-file` can write the selected log;
keep that optional destination outside source roots.

Inspection checks recipe self-consistency, selected committed profile/lock/patch
identities, root overlap and the raw worktree/index of all three checkouts and
their recursive submodules, **not build readiness**. Dirty, ignored, untracked,
missing, wrong-mode or uninitialized material is rejected. Even empty
untracked directories count; keep build/cache directories outside the roots.
Raw symlink targets are compared without following them. Git filters and index
flags cannot hide changes, and inspection never cleans the checkouts.
The native lifecycle requires a committed producer declaration at
`toolchains/producer-executor-v1.toml`. It binds the selected contract, tools
commit, source lock and profile matrix to the recipe. Without that exact
declaration, native inspection returns AX0202 and never guesses historical
producer state. With it, `readiness` is `ready` only when all build roots and
positive resource budgets are present; cache verification and root reservation
still happen at build time. Every local result has `qualification: local-only`:
there is no origin attestation or release authorization. The prepared-cache-only
policy describes the controlled no-network input boundary, not a proven OS
sandbox. Exit 0 means inspection
completed; inspect `readiness` and `findings`. Invalid inputs exit 1 with no
result on stdout.

Declaration schema 1 selects one lock/profile pair. Schema 2 can declare
multiple compiler groups at the same execution-protocol pathname. All groups
are hash checked and parsed; the recipe digests and `--preset` must select
exactly one group. Duplicate profile names or damaged unselected inputs fail.
No additional CLI selector or fallback is used.

The native lifecycle is explicit about all material it controls:

```sh
aros toolchain build --preset pc-x86_64 \
  --recipe /work/recipe.json --source-dir /work/AROS \
  --producer-dir /work/aros-toolchains --tools-dir /work/aros-tools \
  --work-dir /work/toolchain-run --output-dir /work/toolchain-candidate \
  --cache-dir /work/source-cache --jobs 8 --timeout-seconds 21600 \
  --release-id local-pc-2026-09-06 --format json
```

`toolchain build` rechecks every selection, verifies the prepared cache, and
reserves fresh non-overlapping work/output leaves. It snapshots committed source,
producer and tools material, prepares private locked Python/Cargo environments,
then runs unchanged AROS `configure` and source-owned
`crosstools`. A hidden Rust MetaMake bridge supplies only declared cache
payloads and records exact source use before calling the upstream helper. The
same lifecycle builds the vendored `aros-collect`, installs the collector aliases
and writes a canonical receipt after each completed phase. The child environment
has explicit PATH, HOME, TMPDIR, locale, timezone, Git and Cargo offline
settings. Ctrl-C and the whole-operation deadline terminate and reap process
groups; retained material is never adopted or deleted. The command has no
online mode; it does not publish, tag, package or authorize a release.

There is no backend switch or legacy fallback. The sole recovery boundary is
`--resume-from compiler`: it revalidates retained ownership, predecessor
receipts, snapshots, cache inputs, and measured compiler outputs before running
only the collector phase. Completed builds also record a separate complete-tree
`finished-candidate.json`; collector-only result outputs are not the whole
compiler inventory. Generic receipt reuse, release admission, and real
host/profile qualification remain separate capabilities.

For the required checkout layout, cache bootstrap, resource boundary and
failure handling, follow the [native producer workflow](/aros-tools/workflows/toolchain-producer/).
It is intentionally separate from the released-toolchain consumer guide.

## Build and inspect a product

| Command | Checkout | Behavior |
| --- | --- | --- |
| `build` | Required | Configure the embedded CMake engine and build with Ninja |
| `clean` | Required | Remove `build/<preset>` with `--preset`; otherwise remove all of `build/` |
| `test` | Required | Run the PC x86 QEMU boot checker against the selected build directory |
| `cache status` | No | Read bounded root/backend metadata without creating state, contacting a network, or running a backend |
| `cache compiler status` | No | Read compiler backend paths and configuration-variable provenance without querying a backend |
| `cache compiler prepare` | No | Claim an empty private root for exactly one backend; it refuses foreign state and writes generated local configuration and an ownership marker |
| `cache compiler stats` | No | Query one prepared local backend under a shared lifecycle lease; backend statistics may materialize local metadata |
| `cache compiler reset-stats` | No | Preview reset of one prepared local backend; `--apply TOKEN` takes an exclusive lease and resets counters without selecting compiler outputs for deletion |
| `cache compiler clear` | No | Preview the bounded data tree of one prepared local backend; `--apply TOKEN` takes an exclusive lease and clears only that namespace |
| `cache archives status` | No | Passively observe the shared archive-cache root without enumerating archive objects |
| `cache archives list` | No | Read direct metadata for one project-selected archive without hashing or downloading it |
| `cache archives fetch` | No | Acquire one project-selected archive; it does not extract or install it |
| `cache archives verify` | No | Hash one project-selected archive and check only declared size/SHA-256 identity |
| `cache archives keep` | No | Hash and retain one project-selected archive under a named reference; no download or deletion |
| `cache archives release` | No | Preview one named retention receipt; `--apply TOKEN` releases it without deleting archive bytes |
| `cache archives remove` | No | Hash and preview one exact project-selected archive, then require its short-lived token before deletion |
| `cache cargo status` | No | Passively observe one explicit Cargo cache root without selecting a generation |
| `cache cargo list` | No | Prove one selected generation through bounded Git and Cargo-version probes, then read its receipt without hashing vendor payloads |
| `cache cargo fetch` | No | Create or revalidate one immutable Cargo vendor generation through the selected pinned Cargo executable |
| `cache cargo verify` | No | Rehash a selected vendor tree and verify its lockfile/template/receipt binding |
| `cache cargo keep` | No | Revalidate and retain one selected vendor generation under a named reference; no Cargo invocation or deletion |
| `cache cargo release` | No | Preview one named Cargo retention receipt; `--apply TOKEN` releases it without deleting generation data |
| `cache cargo remove` | No | Preview one exact immutable vendor generation, then require its short-lived token before deletion |
| `cache genmf status` | No | Passively observe one explicit GenMF cache parent root without selecting source inputs |
| `cache genmf list` | No | Hash selected current source inputs and probe the selected Python version, then list final-generation metadata without reading expansion payloads |
| `cache genmf verify` | No | Hash selected inputs, probe the selected Python version, and hash immutable expansion generations without invoking GenMF or changing cache state |
| `cache genmf refresh` | No | Run upstream GenMF in a private Python environment, publish only missing complete generations, and reject byte mismatches |
| `cache genmf keep` | No | Revalidate and retain every exact current GenMF expansion under one named reference; no generation or deletion occurs |
| `cache genmf release` | No | Preview one named GenMF retention receipt; `--apply TOKEN` releases it without deleting expansion data |
| `cache genmf remove` | No | Preview one exact source-input-selected immutable generation, then require its short-lived token before deletion |
| `cache sources status` | No | Passively observe one explicit source-cache root without selecting or hashing an object |
| `cache sources list` | No | List one reviewed source selector's direct entries without hashing or downloading payloads |
| `cache sources fetch` | No | Acquire missing selected objects, then measure the closed request; this is the explicit network boundary |
| `cache sources verify` | No | Measure every selected cached object; strict declarations must match their lock |
| `cache sources keep` | No | Revalidate and retain every exact object in one reviewed source closure under a named reference; no download or deletion |
| `cache sources release` | No | Preview one named source retention receipt; `--apply TOKEN` releases it without deleting source bytes |
| `cache sources remove` | No | Preview one direct object selected by a reviewed semantic role, then require its short-lived token before deletion |
| `golden capture` | Required | Run recorded transpiler invocations twice and capture baselines |
| `golden verify` | Required | Compare with baselines; `--update` replaces them |

Compiler-cache operations are exclusively nested under `aros cache compiler`.
`status` is passive; `stats` queries one prepared backend and can start its
private sccache server. `reset-stats` and `clear` are separate preview-first
mutations: each requires the exact short-lived token returned by its preview.
No legacy `aros ccache` alias exists.

## Cache inspection

`aros cache status` is checkout-independent and passive. It reports the
configured archive-cache root, the status of that root itself, and the explicit
boundaries of source, Cargo, and GenMF cache families that require a caller-
selected root. It does not enumerate content, verify bytes, follow a
root symlink, create state, acquire a lock, access the network, or start a
backend process. Use `--format human|json` for normal stdout.

`aros cache compiler status` reports both supported backends and accepts
`--backend auto|sccache|ccache`; `auto` selects sccache first when its
executable is available, then ccache. The report never silently substitutes a
backend chosen explicitly. It records recognized environment variable names
but redacts their values and does not infer local, remote, or mixed storage
from an unqueried backend configuration. `--dir DIR` passively observes one
explicit absolute candidate root; it never configures the backend to use that
directory. See [cache inspection](/aros-tools/workflows/cache/)
for the complete safety boundary and current capability limits.

`aros cache compiler prepare --backend sccache|ccache [--dir DIR]` is the only
command that establishes compiler-cache ownership. Without `--dir`, it selects
the backend's `AROS_HOME/cache/compiler/v1/` candidate. An explicit `DIR` must
be absolute, private, and empty (or absent); existing cache bytes are never
adopted. It generates a local-only configuration, data directory and ownership
marker. The same invocation later revalidates that marker instead of
overwriting it. For sccache, the resulting `<namespace>/server.sock` path must
be at most 103 bytes, the cross-host Unix-domain-socket limit. Use a shorter
`AROS_HOME` or explicit `--dir` when the CLI reports that constraint.

`aros cache compiler stats --backend sccache|ccache [--dir DIR]` queries only
that prepared namespace and holds a shared lifecycle lease. Backend statistics
can create local metadata or start the namespace's private sccache server, so
this is deliberately not a passive status command. `reset-stats` and `clear`
are preview-first: invoke either without `--apply` to obtain a token valid for
five minutes, inspect the selected root (and, for `clear`, the bounded measured
data tree), then return the exact token using `--apply TOKEN`. Apply takes the
same namespace's exclusive lifecycle lease. Reset asks the backend to reset
counters only. ccache clear uses ccache's own controlled clear command;
sccache clear stops only its private Unix-domain server, proves that its exact
socket no longer accepts connections, descriptor-unlinks a stale socket name,
then descriptor-removes the measured owned `data/` tree before recreating that
empty directory. Foreign, remote, ambient, unprepared, changed, oversized, or
symlinked storage is refused. `stats` and token-confirmed mutations require
ccache 4.14.0 or later, or sccache 0.17.0 or later; passive status and namespace
preparation do not invoke a backend and have no version requirement.

`aros cache archives` manages only downloaded host/compiler archive bytes,
never their installed payloads. `status` remains passive. `list`, `fetch`,
`verify`, `keep`, and `remove` require `--project DIR` plus exactly one archive
purpose:
`--host-compiler`, or `--toolchain --preset NAME`. `--host HOST` makes a
cross-host prefetch explicit without executing a foreign binary. Archive
verification is intentionally limited to declared size and SHA-256; extraction,
payload-tree, receipt, provenance, and attestation checks remain installation
responsibilities. `keep --name NAME` creates an immutable retention reference;
`release --name NAME` is preview-first and accepts `--apply TOKEN` only after
a short-lived exact-receipt preview; applying it removes that reference only.
`remove` is likewise preview-first and accepts `--apply TOKEN` only after a
short-lived exact-object preview.
See [cache inspection](/aros-tools/workflows/cache/) for offline, refresh, and
lifecycle semantics.

`aros cache cargo` manages only immutable producer Cargo vendor generations,
not a global Cargo home or collector build output. `status --dir DIR` is a
passive root observation. `list`, `fetch`, and `verify` require explicit
`--producer-dir`, `--tools-dir`, and `--dir`; `--cargo FILE` optionally replaces
the absolute Cargo resolved from `PATH`. The selection binds the producer Rust
pin, clean tools Git tree, manifest, lockfile and Cargo identity. `list` reads
only its receipt; `fetch` is the bounded Cargo-resolution boundary and
publishes only a complete, checksum-validated object; `verify` hashes the
vendor tree and checks the receipt. `keep --name NAME` repeats that
verification while holding the exclusive lifecycle lock, then publishes an
immutable named reference. `release --dir DIR --name NAME` is preview-first
and accepts `--apply TOKEN`; applying it removes only that reference. `remove`
is preview-first and accepts `--apply TOKEN` only after a short-lived
exact-generation preview. The native producer holds a shared lease
while copying the revalidated object into its private runtime before invoking
Cargo with `--locked --offline`. See [cache inspection](/aros-tools/workflows/cache/)
for exact layout, isolation, and offline semantics.

`aros cache sources` never guesses a cache root or a source closure. Every
operation needs an explicit absolute `--dir` and exactly one reviewed selector:
`--source-lock FILE`, `--compatibility-ports-lock FILE`, or
`--source-fetch-plan FILE`. `status` only observes the root. `list` performs a
metadata-only direct-child projection. `verify` takes private no-follow
snapshots and measures every selected object. `fetch` is the only source-cache
network boundary: it verifies every existing object in the selected closure
before considering transport, downloads only a missing object, and never
refreshes, replaces or repairs a cache entry.

`keep` verifies the whole selected closure while holding deterministic
exclusive lifecycle leases, then records every object beneath one immutable
named reference. `release` first shows an exact short-lived receipt preview
and deletes that reference only with its `--apply TOKEN`. `remove` requires the
same selector plus one semantic `--role`; it shows an exact short-lived preview
first and accepts `--apply TOKEN` only if retention, content identity, and
active reader/writer leases still permit removal. A native producer holds a
shared lease over its complete source-lock closure through its upstream
Configure and MetaMake consumption window.

A product source-fetch plan uses the schema
`aros-cache-source-fetch-plan-v1`. Each entry has a stable role, one direct
cache filename, ordered credential-free HTTPS mirror candidates, an explicit
`archive` or `patch` representation, a reviewed normalization policy, and
either an exact `sha256`/`size` identity or an explicit `unverified`
declaration with a finite `max_size`. A `patch` additionally has a required
`patch` object that binds its optional relative `subdirectory` and ordered,
restricted patch options. An unverified entry requires `fetch --allow-unverified`;
successful fetch or verify output labels its locally
measured digest as `measured_unpinned`, never as an upstream lock. Producer
source locks and compatibility-port locks are always strict.

Product and board builds accept the same explicit launcher policy:

```sh
aros build --compiler-cache auto
aros build --compiler-cache off
aros cache compiler prepare --backend ccache --dir /work/cache/aros-ccache
aros board build --profile rpi4-usb --compiler-cache ccache \
  --compiler-cache-dir /work/cache/aros-ccache --offline
```

`auto` selects the first available prepared AROS-owned namespace: `sccache`,
then `ccache`. If no prepared namespace has an available backend, it selects
`off` without starting a backend. This selection also applies with `--offline`:
a prepared local namespace remains eligible. An explicit backend requires a
prepared default namespace. `--compiler-cache-dir DIR` selects another prepared
namespace and is valid only with `sccache` or `ccache`. The frontend removes
every ambient `SCCACHE_*` and `CCACHE_*` setting, then passes the exact absolute
launcher and generated local environment to CMake for C and C++. CMake never
performs a second `PATH` search. CMake has no supported language-specific
compiler-launcher interface for ASM, so assembly remains a direct deterministic
invocation.

`build` options:

| Option | Meaning |
| --- | --- |
| `--preset NAME`, `-p` | Target/build directory; default `pc-x86_64` |
| `--target NAME`, `-t` | One CMake target instead of the default build |
| `--jobs N`, `-j` | Limit of parallel jobs for the complete build, nested builds included; default `CMAKE_BUILD_PARALLEL_LEVEL`, else one job per processor |
| `--clean` | Delete this preset's build directory before configuring |
| `--verbose`, `-v` | Verbose CMake configure messages |
| `--compiler-cache MODE` | `auto` (default), `off`, `sccache`, or `ccache`; only prepared AROS-owned local namespaces are eligible |
| `--compiler-cache-dir DIR` | Prepared local namespace for an explicit `sccache` or `ccache` selection |
| `--debug` | Unoptimized build with debug information; default is Release |
| `--build-profile PROFILE` | `relaxed` (default) or `strict`; also `AROS_BUILD_PROFILE` |
| `--offline` | Require local toolchain/source inputs |
| `--require-fetch-checksums` | Require source-authored SHA-256 coverage for fetched inputs |
| `--toolchain-dir DIR` | Explicit local AROS cross-toolchain |
| `--engine-dir DIR` | Explicit development override for the embedded CMake engine |

The build profile is the warning policy of the build tree. `relaxed` reports
warnings and never fails on them. `strict` turns warnings in AROS-owned code
into errors (`CMAKE_COMPILE_WARNING_AS_ERROR`). Fetched Port code, including
sources that Port generators write into the build tree, keeps reporting its
warnings without failing. Warnings from Port headers that AROS sources include
count as AROS warnings, so a strict build fails on them. `aros board build`
accepts the same option. A tree configured directly with CMake may set
`CMAKE_COMPILE_WARNING_AS_ERROR` instead; giving both with contradicting values
is an error.

`test` defaults to `--preset pc-x86_64 --timeout 20 --memory 512`.
`--packages` adds built packages; repeat `--module FILE` for explicit modules;
`--evidence DIR` selects the root for a new private evidence directory.
The implementation runs `qemu-system-x86_64` and expects PC bootstrap/kernel
paths. A different preset does not select an ARM or RISC-V emulator.

`--iso FILE` instead boots an existing PC x86-64 ISO through BIOS/GRUB under
QEMU TCG. It does not build the image and cannot be combined with `--packages`
or `--module`. The evidence records its canonical path and SHA-256.
`--require-llvmpipe-jit` requires `--iso` and the opt-in development probe:
renderer identity, a named non-null LLVM MCJIT shader address, passing shader
pixel readback, successful probe return and ELF unloading, and no classified
guest fault. The CLI stops QEMU after proof
or a definitive failure; deadline expiry fails the strict test. See the
[native PC graphics workflow](/aros-tools/contributing/development/#exercise-the-native-pc-llvmpipe-path).

Golden commands take repeatable `--preset NAME` options. Run them from the
AROS repository root after configuring the selected builds; they consume
recorded transpiler invocations under `build/`.

:::caution[Build cleanup removes evidence too]
`clean` and `build --clean` delete the selected build directory without an
interactive confirmation. Preserve logs, SDK outputs, packages and boot evidence
you need first. Compiler-cache deletion is intentionally not public yet: its
safe lifecycle needs an owned-root, lease and preview/apply contract.
:::

## Boards

`--profile NAME` selects a local profile; it is not a hardware-model argument.
`board init` additionally requires `--model rpi3|rpi4|rpi5|milk-v-titan` and
accepts an optional reviewed `--transport`. Commands using existing profiles
also accept `--config PATH`.

| Command | Checkout | Behavior |
| --- | --- | --- |
| `board init --profile NAME --model MODEL` | No | Print a model-specific template; `--transport` selects a reviewed non-default transport and `--apply` creates a new config file |
| `board scan` | No | Discover USB CDC-ECM adapters |
| `board doctor --profile NAME` | Required | Inspect profile, host prerequisites and artifacts |
| `board build --profile NAME` | Required | Build the profile's target with its toolchain |
| `board deploy --profile NAME` | Required | Preview TFTP staging; `--apply` publishes; optional `--artifact-dir DIR` |
| `board serve --profile NAME` | No | Serve restricted DHCP/TFTP; `--dry-run` inspects without opening sockets |
| `board console --profile NAME` | No | Launch external serial terminal; `--program`, `--device`, `--baud`, `--dry-run` |

`board build` shares build options, including `--compiler-cache`, except
`--preset`, which comes from the profile. It additionally accepts
`--dtb-path PATH` and `--core-kobj-dir DIR`;
the first applies to Raspberry Pi profiles. The second links the kernel, exec and
task objects of another build of the same source. A Raspberry Pi build makes its
own, so it is only needed to compare two builds. There are no CLI commands
for automated JTAG/SWD sessions or power control.

### Removable media

| Command | Behavior |
| --- | --- |
| `board sd image` | Requires `--profile`, `--boot-bundle DIR`, `--output DIR`; validates first, creates only with `--apply` |
| `board sd scan` | List safe unmounted removable disks; `--artifact DIR` also produces write tokens |
| `board sd unmount` | List/preview mounted candidates; `--device SCAN_ID --apply` unmounts one |
| `board sd write` | Requires `--profile`, `--artifact DIR`, `--device SCAN_ID`; writes only with exact `--confirm TOKEN` |

All four media commands work without an AROS checkout.
`image`, `unmount` and `write` support `--dry-run`.
Raw device paths are rejected where an opaque scan ID is required.
See [physical boards](/aros-tools/workflows/boards/) for preparation and limits.

## Specialized executables

The seven companion programs have separate interfaces. Their inputs, supported
formats and important limits are in
[standalone tools](/aros-tools/reference/standalone-tools/).
