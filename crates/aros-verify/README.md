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

A full comparison would also need the selected build roots and an independent
record of native and CMake actions for the same source, SDK and profile.
Compare source and generated input sets, dependency edges, ordered include
paths, definitions, ABI options, archive membership, link order, installed
paths and public symbols. Normalize temporary roots while preserving path
order and host/target distinctions. Report unavailable inputs and incomplete
traces separately. Repeating the same build twice only measures repeatability.
