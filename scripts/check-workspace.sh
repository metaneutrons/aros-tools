#!/usr/bin/env bash

set -euo pipefail

usage() {
    cat <<'EOF'
Usage: scripts/check-workspace.sh [check|all|quality|docs|source-test|test|portable-test|gnu-package-test|native-parity-test]

Run the canonical aros-tools workspace gate from any directory.
  check    Run quality and portable tests for ordinary iteration (default).
  all      Explicit complete gate: quality, documentation, and integration tests.
  quality  Run formatting, policy, lint, Rust documentation, and dependency gates.
  docs     Audit locked web dependencies and build the Astro documentation.
  source-test
           Run all locked Rust tests against the exact upstream AROS source,
           without the CMake engine/product-build fixtures.
  test     Explicit integration checkpoint: source-test plus every compatible
           root-level self-contained CMake fixture; package fixtures are reported.
  native-parity-test
           Compare independent MetaMake and CMake core/package pairs.
  gnu-package-test
           Run only the package-qualified GNU RV32 compiler-role CMake fixture
           against an already extracted package; this mode does not run Cargo.
  portable-test
           Run the closed cross-host suite without a qualified source checkout.
           Source-coupled transpiler/verifier tests are compiled but execute
           only in the exact-source `source-test` and `test` gates.

The source-test, test and all gates require AROS_TEST_SOURCE_ROOT to name the
exact upstream AROS checkout used by the versioned source contract, with its
submodules. CI runs portable-test on every host and test on Linux x86-64.
An engine fixture with an "External inputs" line runs only when at least one
of the variables it names is set; otherwise the gate reports it as not run.
check and portable-test reject that variable rather than silently ignore it.
Use test/all at the integration checkpoints documented in CONTRIBUTING.md;
a successful check/source-test is not complete engine qualification.
native-parity-test requires AROS_TEST_{METAMAKE,CMAKE}_{CORE,PACKAGE}.
gnu-package-test requires AROS_TEST_SOURCE_ROOT, AROS_TEST_GNU_SOURCE_PRESET,
AROS_TEST_GNU_TOOLCHAIN_ROOT and AROS_TEST_AROS. It verifies the extracted
schema-v2 package before and after the fixture and never installs or extracts it.
EOF
}

mode=${1:-check}
if [[ $# -gt 1 ]]; then
    usage >&2
    exit 2
fi
case "$mode" in
    check | all | quality | docs | source-test | test | portable-test | gnu-package-test | native-parity-test) ;;
    -h | --help)
        usage
        exit 0
        ;;
    *)
        printf 'error: unsupported workspace gate mode: %s\n' "$mode" >&2
        usage >&2
        exit 2
        ;;
esac

script_root=$(unset CDPATH; cd -- "$(dirname -- "$0")" && pwd -P)
repository_root=$(unset CDPATH; cd -- "$script_root/.." && pwd -P)
cd "$repository_root"

# Reject conflicting intent before the quality gate spends any work.
if [[ "$mode" == check || "$mode" == portable-test ]] && \
   [[ -n "${AROS_TEST_SOURCE_ROOT:-}" ]]; then
    printf '%s\n' \
        'error: check/portable-test must not receive AROS_TEST_SOURCE_ROOT; select source-test, test or all explicitly' >&2
    exit 1
fi

require_quality_tools() {
    local command_name
    if ! command -v python3 >/dev/null 2>&1; then
        printf '%s\n' \
            'error: Python >= 3.11 with tomllib is required by the workspace quality gate; see CONTRIBUTING.md' >&2
        return 1
    fi
    python3 scripts/check-development-runtimes.py
    for command_name in actionlint ar awk cargo cmp curl diff dpkg-deb find git gpg \
        gpgconf gpgv gzip jq rustc sed shellcheck sort tar wc; do
        if ! command -v "$command_name" >/dev/null 2>&1; then
            printf 'error: %s is required by the workspace quality gate; see CONTRIBUTING.md\n' \
                "$command_name" >&2
            return 1
        fi
    done
    for command_name in fmt clippy; do
        if ! cargo "$command_name" --version >/dev/null 2>&1; then
            printf 'error: cargo-%s is required by the workspace quality gate; see CONTRIBUTING.md\n' \
                "$command_name" >&2
            return 1
        fi
    done
    if ! command -v sha256sum >/dev/null 2>&1 && \
       ! command -v shasum >/dev/null 2>&1; then
        printf '%s\n' \
            'error: sha256sum or shasum is required by the workspace quality gate; see CONTRIBUTING.md' >&2
        return 1
    fi
    for command_name in audit deny machete; do
        if ! cargo "$command_name" --version >/dev/null 2>&1; then
            printf 'error: cargo-%s is required by the workspace quality gate; see CONTRIBUTING.md\n' \
                "$command_name" >&2
            return 1
        fi
    done
}

run_quality() {
    require_quality_tools
    cargo fmt --all -- --check
    sh scripts/check-architecture.sh
    python3 scripts/hooks/test-check-staged.py
    python3 scripts/check-environment-contract.py
    python3 -m unittest discover -s scripts -p '*_test.py'
    scripts/release/check-actions-policy.sh
    scripts/release/verify-apt-workflow-contract.sh
    scripts/release/test-governance-policy.sh
    scripts/release/test-homebrew-app.py
    python3 scripts/release/test-homebrew-matrix.py
    python3 scripts/release/test-release-please-app.py
    scripts/release/test-finalize-release-please.sh
    scripts/release/test-release-policy.sh
    actionlint
    # All checked-in shell programs form one lint boundary. The NUL-delimited
    # handoff keeps paths safe without relying on Bash 4's mapfile on macOS.
    sh -n scripts/check-architecture.sh
    find scripts -type f -name '*.sh' ! -path 'scripts/check-architecture.sh' -print0 \
        | xargs -0 bash -n
    find scripts -type f -name '*.sh' -print0 | xargs -0 shellcheck
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
    RUSTDOCFLAGS='-D warnings' cargo doc --workspace --all-features --no-deps --locked
    cargo audit --deny warnings
    cargo deny check
    cargo machete
}

# Three unit-test binaries hold both tests that spawn children and tests that
# take advisory file locks. A spawned child inherits the lock descriptor for the
# window between fork and exec, so a non-blocking flock taken in that window
# fails, or a released lock still reads as held. That is Unix descriptor
# inheritance working as specified, and it is confined to a single binary
# because inheritance cannot cross a process boundary. Every integration target
# therefore stays parallel: those spawn too, each in its own process.
#
# aros-common is measured. Six concurrent copies over four rounds on an M-series
# host: 20 of 24 runs failed in parallel, 0 of 24 serially, at a cost of 3.45s
# against 3.33s.
#
# aros-toolchain and aros-cli are structural, not measured. Both failed on
# linux-aarch64 with EAGAIN from a non-blocking flock, in source_cache and in
# toolchain_management, and both binaries mix spawning with locking exactly as
# aros-common did. There is no local before/after here: `os error 11` is Linux
# EAGAIN, macOS answers 35, so the failure cannot be reproduced on an Apple
# host. Their cost is real and was measured: 34.66s against 14.03s for
# aros-toolchain, 10.89s against 6.45s for aros-cli, about 25s per gate run.
# If CI keeps failing on those two after this, the containment is wrong and
# should be reverted rather than widened.
run_lock_binaries_serially() {
    # Run the SDK matrix's process-boundary probes against this checkout's CLI,
    # never an installed release or a binary left by an earlier test run.
    cargo build --locked -p aros-cli --all-features --bin aros
    local sdk_cli_target_root=${CARGO_TARGET_DIR:-"$repository_root/target"}
    if [[ "$sdk_cli_target_root" != /* ]]; then
        sdk_cli_target_root="$repository_root/$sdk_cli_target_root"
    fi
    local -x AROS_TEST_SDK_MATRIX_CLI
    AROS_TEST_SDK_MATRIX_CLI="$(cd -- "$sdk_cli_target_root/debug" && pwd -P)/aros"
    [[ -f "$AROS_TEST_SDK_MATRIX_CLI" && -x "$AROS_TEST_SDK_MATRIX_CLI" ]]
    cargo test --locked -p aros-common --all-features --lib -- --test-threads=1
    cargo test --locked -p aros-toolchain --all-features --lib -- --test-threads=1
    cargo test --locked -p aros-cli --all-features --bin aros -- --test-threads=1
    # `--test '*'` selects every integration target and no unit binary. Naming
    # them individually would silently drop a newly added one, because these
    # three packages are excluded from the workspace pass above.
    cargo test --locked -p aros-common -p aros-toolchain -p aros-cli \
        --all-features --test '*'
}

run_docs() {
    if ! command -v python3 >/dev/null 2>&1; then
        printf '%s\n' 'error: Python >= 3.11 is required by the documentation gate' >&2
        return 1
    fi
    if ! command -v node >/dev/null 2>&1 || ! command -v npm >/dev/null 2>&1; then
        printf '%s\n' 'error: Node.js >= 24 with npm is required by the Astro documentation gate' >&2
        return 1
    fi
    python3 scripts/check-development-runtimes.py --require-node
    (
        cd docs-site
        npm ci --ignore-scripts
        python3 ../scripts/check-docs-audit.py
        npm run test:release-status
        npm run build
        python3 ../scripts/check-doc-links.py \
            --directory dist --base /aros-tools/
        npm run publication:check
    )
}

run_source_tests() {
    if [[ -z "${AROS_TEST_SOURCE_ROOT:-}" || ! -d "$AROS_TEST_SOURCE_ROOT" ]]; then
        printf '%s\n' \
            'error: AROS_TEST_SOURCE_ROOT must name the upstream AROS checkout required by workspace tests' >&2
        return 1
    fi
    local expected_source_commit actual_source_commit source_top source_root
    expected_source_commit=$(python3 - "$repository_root/contracts/aros-source-v1.toml" <<'PY'
import re
import sys
import tomllib

with open(sys.argv[1], 'rb') as stream:
    contract = tomllib.load(stream)
    commit = contract.get('integration', contract['source'])['commit']
if re.fullmatch(r'[0-9a-f]{40}', commit) is None:
    raise SystemExit('error: source contract contains a malformed commit identity')
print(commit)
PY
    )
    if ! source_top=$(git -C "$AROS_TEST_SOURCE_ROOT" rev-parse --show-toplevel 2>/dev/null); then
        printf 'error: AROS_TEST_SOURCE_ROOT is not a Git checkout: %s\n' \
            "$AROS_TEST_SOURCE_ROOT" >&2
        return 1
    fi
    source_root=$(unset CDPATH; cd -- "$AROS_TEST_SOURCE_ROOT" && pwd -P)
    source_top=$(unset CDPATH; cd -- "$source_top" && pwd -P)
    if [[ "$source_root" != "$source_top" ]]; then
        printf 'error: AROS_TEST_SOURCE_ROOT must name the checkout root, not a subdirectory: %s\n' \
            "$AROS_TEST_SOURCE_ROOT" >&2
        return 1
    fi
    actual_source_commit=$(git -C "$source_root" rev-parse --verify 'HEAD^{commit}')
    if [[ "$actual_source_commit" != "$expected_source_commit" ]]; then
        printf 'error: AROS_TEST_SOURCE_ROOT is at %s; source contract requires %s\n' \
            "$actual_source_commit" "$expected_source_commit" >&2
        return 1
    fi
    local source_status submodule_status
    source_status=$(git -C "$source_root" status --porcelain=v1 --untracked-files=all)
    if [[ -n "$source_status" ]]; then
        printf 'error: AROS_TEST_SOURCE_ROOT must be completely clean; first entries: %s\n' \
            "$(printf '%s\n' "$source_status" | head -n 8 | tr '\n' ';')" >&2
        return 1
    fi
    submodule_status=$(git -C "$source_root" submodule status --recursive)
    if printf '%s\n' "$submodule_status" | grep -Eq '^[-+U]'; then
        printf '%s\n' \
            'error: AROS_TEST_SOURCE_ROOT has uninitialized, mismatched, or conflicted submodules' >&2
        printf '%s\n' "$submodule_status" | grep -E '^[-+U]' | head -n 8 >&2
        return 1
    fi
    local mesa26_root
    mesa26_root=$(unset CDPATH; cd -- "${AROS_TEST_MESA26_SOURCE_ROOT:-$source_root}" && pwd -P)
    if [[ "$mesa26_root" != "$source_root" ]]; then
        printf '%s\n' 'error: Mesa 26 source must be the current source-contract checkout' >&2
        return 1
    fi
    local -x AROS_TEST_MESA26_SOURCE_ROOT="$source_root"
    local -x AROS_TEST_SOURCE_ROOT="$source_root"
    # A host with ld.lld makes the engine require aros-collect. Tests that
    # configure it find the suite this run just built instead of an installed one.
    cargo build --workspace --all-features --locked --bins
    local -x AROS_TEST_TOOLS_DIR
    AROS_TEST_TOOLS_DIR=$(cd -- "${CARGO_TARGET_DIR:-$repository_root/target}/debug" && pwd -P)
    local -x PATH="$AROS_TEST_TOOLS_DIR:$PATH"
    cargo test --workspace --all-features --locked \
        --exclude aros-common --exclude aros-toolchain --exclude aros-cli
    run_lock_binaries_serially
    printf '%s\n' 'source Rust tests passed; CMake engine fixtures require the explicit test/all gate'
}

# Runs one engine fixture. Fixtures that drive the embedded engine take its
# directory and a fresh binary root as parameters; the others ignore both.
run_engine_test() {
    local engine_directory=$1 scratch=$2 test_case=$3 name log
    name=${test_case##*/}
    log="$scratch/$name.log"
    if cmake -DENGINE_DIR="$engine_directory" -DTEST_BINARY_DIR="$scratch/$name" \
        -P "$test_case" > "$log" 2>&1; then
        printf 'engine test passed: %s\n' "$name"
    else
        printf 'engine test FAILED: %s\n%s\n' "$name" "$(cat "$log")" >&2
        return 1
    fi
}

run_tests() {
    run_source_tests
    # The engine's CMake fixtures are product-contract tests, not Rust unit
    # tests. Build the normal executables they drive, then execute every
    # host-compatible fixture against the same exact source identity validated
    # above. Keeping discovery in the canonical gate prevents a newly added
    # fixture from existing only as a manually remembered test.
    local command_name discovered_count executed_count host_machine host_system
    local skipped_count test_case test_name tools_directory
    local engine_directory fixture_scratch external_count external_inputs input selected jobs
    for command_name in clang cmake ninja; do
        if ! command -v "$command_name" >/dev/null 2>&1; then
            printf 'error: %s is required by the exact-source engine tests; see CONTRIBUTING.md\n' \
                "$command_name" >&2
            return 1
        fi
    done
    tools_directory=$(cd -- "${CARGO_TARGET_DIR:-$repository_root/target}/debug" && pwd -P)
    engine_directory="$repository_root/crates/aros-cmake-engine/engine"
    fixture_scratch=$(mktemp -d "${TMPDIR:-/tmp}/aros-engine-fixtures.XXXXXX")
    trap 'rm -rf "$fixture_scratch"' RETURN
    host_system=$(uname -s)
    host_machine=$(uname -m)
    discovered_count=0
    executed_count=0
    skipped_count=0
    external_count=0
    while IFS= read -r test_case; do
        discovered_count=$((discovered_count + 1))
        test_name=${test_case##*/}
        if [[ "$test_name" == 'GrubBuildTest.cmake' ]] &&
            [[ "$host_system" != 'Darwin' || "$host_machine" != 'arm64' ]]; then
            skipped_count=$((skipped_count + 1))
            printf 'engine test omitted: %s requires Darwin/arm64; current host is %s/%s\n' \
                "$test_name" "$host_system" "$host_machine"
            continue
        fi
        external_inputs=$(sed -n 's/^# External inputs: //p' "$test_case")
        if [[ -n "$external_inputs" ]]; then
            selected=false
            for input in $external_inputs; do
                [[ -z "${!input:-}" ]] || selected=true
            done
            if [[ "$selected" == false ]]; then
                external_count=$((external_count + 1))
                printf 'engine test not run: %s needs %s\n' "$test_name" "$external_inputs"
                continue
            fi
        fi
        executed_count=$((executed_count + 1))
        printf '%s\0' "$test_case" >> "$fixture_scratch/selected"
    done < <(find "$repository_root/crates/aros-cmake-engine/engine/tests" \
        -maxdepth 1 -type f -name '*Test.cmake' -print | sort)
    if [[ "$executed_count" -eq 0 ]]; then
        printf '%s\n' 'error: no CMake engine contract tests were discovered' >&2
        return 1
    fi
    # The fixtures are independent and mostly wait for small nested builds.
    jobs=$(($(getconf _NPROCESSORS_ONLN) / 2))
    [[ "$jobs" -ge 2 ]] || jobs=2
    [[ "$jobs" -le 6 ]] || jobs=6
    export -f run_engine_test
    PATH="$tools_directory:$PATH" AROS_TEST_TOOLS_DIR="$tools_directory" \
        xargs -0 -n 1 -P "$jobs" bash -c 'run_engine_test "$@"' engine-test \
        "$engine_directory" "$fixture_scratch" < "$fixture_scratch/selected"
    printf 'engine tests passed: %d executed, %d host-qualified omission(s), %d without external inputs, %d discovered\n' \
        "$executed_count" "$skipped_count" "$external_count" "$discovered_count"
    local package_fixture_directory package_fixture_count
    package_fixture_directory="$repository_root/crates/aros-cmake-engine/engine/tests/package-qualified"
    if [[ -d "$package_fixture_directory" ]]; then
        package_fixture_count=$(find "$package_fixture_directory" -maxdepth 1 -type f \
            -name '*Test.cmake' -print | wc -l | tr -d '[:space:]')
        if [[ "$package_fixture_count" -gt 0 ]]; then
            printf 'package-qualified engine fixtures discovered: %d; run gnu-package-test with its four required AROS_TEST_* inputs\n' \
                "$package_fixture_count"
        fi
    fi
}

run_portable_tests() {
    # aros-transpiler and aros-verify deliberately contain white-box tests
    # whose oracle is an exact AROS source tree. Running those tests without that
    # input is an invalid qualification, not a portable skip. Compile every one
    # of their test targets on each host, execute their source-independent bin
    # tests, and leave the complete Rust runtime suite to run_source_tests.
    cargo test --workspace --all-features --locked \
        --exclude aros-transpiler --exclude aros-verify \
        --exclude aros-common --exclude aros-toolchain --exclude aros-cli
    run_lock_binaries_serially
    cargo test --locked -p aros-transpiler -p aros-verify \
        --all-features --no-run
    cargo test --locked -p aros-transpiler --bin aros-transpiler \
        --all-features
    cargo test --locked -p aros-verify --bin aros-verify \
        --all-features
    printf '%s\n' 'portable tests passed; source-coupled Rust tests and CMake engine fixtures were not executed'
}

if [[ "$mode" == check || "$mode" == all || "$mode" == quality ]]; then
    run_quality
fi
if [[ "$mode" == all || "$mode" == docs ]]; then
    run_docs
fi
if [[ "$mode" == all || "$mode" == test ]]; then
    run_tests
fi
if [[ "$mode" == source-test ]]; then
    run_source_tests
fi
if [[ "$mode" == check || "$mode" == portable-test ]]; then
    run_portable_tests
fi
if [[ "$mode" == gnu-package-test ]]; then
    python3 scripts/check-gnu-package-fixture.py
fi
if [[ "$mode" == native-parity-test ]]; then
    for role in CORE PACKAGE; do
        reference="AROS_TEST_METAMAKE_$role"
        candidate="AROS_TEST_CMAKE_$role"
        if [[ ! -f "${!reference:-}" || ! -f "${!candidate:-}" || "${!reference:-}" -ef "${!candidate:-}" ]]; then
            printf 'error: %s and %s must name separate regular files\n' "$reference" "$candidate" >&2
            exit 1
        fi
    done
    cargo test --locked -p aros-romtool --bin aros-romtool -- --include-ignored
fi
