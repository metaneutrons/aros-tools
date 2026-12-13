# `aros-verify`

`aros-verify` compares generated CMake targets with expansion performed by the
historic `tools/genmf/genmf.py` path. It checks coverage and target shape and
returns a non-zero status for missing or incompatible declarations.

The verifier is intentionally independent of `aros-transpiler`. Its MetaMake
condition and architecture logic is a reference oracle, not shared production
implementation; differential fixtures connect the two contracts without
making the same defect authoritative on both sides.

The library owns collection, cache validation, reference expansion,
comparison, and report generation. The binary is a thin argument/exit
boundary. Run `aros-verify --help` for profile, architecture, cache, and report
options. Every `genmf.py` expansion has a 30-second process-group deadline by
default. `--genmf-timeout-seconds` (or
`AROS_VERIFY_GENMF_TIMEOUT_SECONDS`) can set an explicit 1–3600 second budget;
a timeout is reported with stable `timed_out` and `timeout_ms` diagnostic
context and never leaves a partial cache entry authoritative.

## Interpreting an architecture comparison

Use the same checkout, CPU, platform and toolchain when generating the CMake
graph and checking it. Pass the configured bootloader explicitly. For example,
after generating the PC LLVM graph, run the following command.

```sh
aros-verify --source "$AROS_TEST_SOURCE_ROOT" \
  --generated "$BUILD/generated_targets.cmake" --work "$WORK" \
  --profile architecture --cpu x86_64 --platform pc \
  --toolchain llvm --bootloader grub2gfx --build-dir "$BUILD"
```

Omit `--build-dir` only for declaration analysis. The checker then has no
evidence of target creation. With that argument it looks for configured
targets in CMakeFiles and Ninja phony rules. Neither mode proves that an
executable was linked or installed.

The coverage denominator counts distinct eligible MetaMake IDs. Conditions
the verifier cannot decide stay in scope. Multiple declarations may share
an ID. Inspect the individual programs and aggregate dependencies before
classifying a reported naming difference. An additional tools product
needs its own evidence. An unexpected ID remains a failure.

## Independent action and product comparisons

Use the same source revision, target configuration, compiler and selected
roots for both builds. Extend the command above with the relevant pairs.

```sh
  --native-commands "$native_db" --cmake-commands "$cmake_db" \
  --native-build-root "$native_build" --cmake-build-root "$cmake_build" \
  --native-install "$native_install" --cmake-install "$cmake_install" \
  --archive-tools "$llvm_bin"
```

Record commands independently in compilation database format with expanded
arguments. Include link commands explicitly. CMake's compile database alone
omits them. The verifier never executes database entries. It retains repeated
actions, argument order, include paths, library order and host/target compiler
identity. The optional paired roots replace complete build path prefixes.
Response files must already be expanded.

The install comparison measures regular files by relative path, SHA-256,
size and executable status. Use separate report directories for different
subtrees. With an absolute LLVM bin directory the verifier also records
ordered member names and external symbol names and types using llvm-ar and
llvm-nm. Equal symbol lists alone cannot satisfy byte equality or prove ABI
compatibility.

The report is `contract-differences.json`. Check the process exit status and
`complete` before reading the arrays. A null array means the corresponding
evidence was omitted. An empty array records equality of the supplied inputs.
The verifier cannot establish trace completeness. A repeated build in a
second directory measures reproducibility separately.

The `tools-extensions.txt` inventory records the additional ADFlib target
provider. The separate engine test requires `AROS_TEST_ADFLIB_BUILD` pointing
to a configured PC build with the ADFlib fetch completed, plus
`AROS_TEST_ADFLIB_TOOLCHAIN_ROOT` and `AROS_TEST_ADFLIB_SDK`. It compiles
both generated declarations, executes the host probe, checks target object
format and partial linking, and exercises repair and warm rebuilds.
