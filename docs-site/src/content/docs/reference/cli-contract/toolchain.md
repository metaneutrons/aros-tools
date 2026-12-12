---
title: "Generated CLI contract: toolchain"
description: Source-derived structural facts for the public aros toolchain command family.
---

This page is generated from the `aros` Clap command model. Global arguments are listed on the [contract index](/aros-tools/reference/cli-contract/). The `constraint` column includes required exclusive groups.

| Command | ID | Spelling | Position | Constraint | Arity | Default | Values | Environment | Conflicts |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `aros toolchain build` | preset | `--preset` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | recipe | `--recipe` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | source_dir | `--source-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | producer_dir | `--producer-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | tools_dir | `--tools-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | work_dir | `--work-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | output_dir | `--output-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | cache_dir | `--cache-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | compiler_cache | `--compiler-cache` | — | optional | 1 | off | auto, off, sccache, ccache | — |  |
| `aros toolchain build` | compiler_cache_dir | `--compiler-cache-dir` | — | optional | 1 |  |  | — |  |
| `aros toolchain build` | jobs | `--jobs` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | timeout_seconds | `--timeout-seconds` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | release_id | `--release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain build` | resume_from | `--resume-from` | — | optional | 1 |  |  | — |  |
| `aros toolchain build` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain gc` | store | `--store` | — | optional | 1 |  |  | — |  |
| `aros toolchain gc` | apply | `--apply` | — | optional | 1 |  |  | — |  |
| `aros toolchain gc` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain import` | source | `--source` | — | required | 1 |  |  | — |  |
| `aros toolchain import` | store | `--store` | — | optional | 1 |  |  | — |  |
| `aros toolchain import` | apply | `--apply` | — | optional | 1 |  |  | — |  |
| `aros toolchain import` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain install` | preset | `-p, --preset` | — | required | 1 |  |  | — |  |
| `aros toolchain install` | force | `-f, --force` | — | optional | 0 | false |  | — | local, offline |
| `aros toolchain install` | offline | `--offline` | — | optional | 0 | false |  | AROS_OFFLINE | force |
| `aros toolchain install` | local | `--local` | — | optional | 1 |  |  | — | force |
| `aros toolchain inventory` | store | `--store` | — | optional | 1 |  |  | — |  |
| `aros toolchain inventory` | max_entries | `--max-entries` | — | optional | 1 | 10000 |  | — |  |
| `aros toolchain inventory` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain list` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain path` | preset | `-p, --preset` | — | required | 1 |  |  | — |  |
| `aros toolchain path` | local | `--local` | — | optional | 1 |  |  | — |  |
| `aros toolchain plan` | preset | `--preset` | — | required | 1 |  |  | — |  |
| `aros toolchain plan` | recipe | `--recipe` | — | required | 1 |  |  | — |  |
| `aros toolchain plan` | source_dir | `--source-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain plan` | producer_dir | `--producer-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain plan` | tools_dir | `--tools-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain plan` | work_dir | `--work-dir` | — | optional | 1 |  |  | — |  |
| `aros toolchain plan` | output_dir | `--output-dir` | — | optional | 1 |  |  | — |  |
| `aros toolchain plan` | cache_dir | `--cache-dir` | — | optional | 1 |  |  | — |  |
| `aros toolchain plan` | jobs | `--jobs` | — | optional | 1 |  |  | — |  |
| `aros toolchain plan` | timeout_seconds | `--timeout-seconds` | — | optional | 1 |  |  | — |  |
| `aros toolchain plan` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer compare` | left | `--left` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compare` | right | `--right` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compare` | output | `--output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compare` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer compatibility` | recipe | `--recipe` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | source_lock | `--source-lock` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | profiles | `--profiles` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | preset | `--preset` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | release_id | `--release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | host | `--host` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | build_environment | `--build-environment` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | forbidden_prefixes | `--forbidden-prefix` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | package_dir | `--package-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | first_root | `--first-root` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | second_root | `--second-root` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | engine_work_dir | `--engine-work-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | helpers_dir | `--helpers-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | cmake_program | `--cmake-program` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | ninja_program | `--ninja-program` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | upstream_source_dir | `--upstream-source-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | upstream_build_dir | `--upstream-build-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | python_cache_dir | `--python-cache-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | ports_lock | `--ports-lock` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | ports_cache_dir | `--ports-cache-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | ports_sources_dir | `--ports-sources-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | python_environment_dir | `--python-environment-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | host_tools_dir | `--host-tools-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | host_tools | `--host-tool` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | cmake_build_dir | `--cmake-build-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | c_fixture | `--c-fixture` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | cxx_fixture | `--cxx-fixture` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | standalone_output_dir | `--standalone-output-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | reports_dir | `--reports-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | jobs | `--jobs` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | timeout_seconds | `--timeout-seconds` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | package_format | `--package-format` | — | optional | 1 |  | legacy-v1, family-v2 | — |  |
| `aros toolchain producer compatibility` | source_dir | `--source-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | source_preset | `--source-preset` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | consumer_source_date_epoch | `--consumer-source-date-epoch` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | evidence_dir | `--evidence-dir` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer compatibility` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer compatibility-host-tools` | host | `--host` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | record | `--record` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | bundle | `--bundle` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | source_context | `--source-context` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | dispatcher_context | `--dispatcher-context` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | dispatcher_job | `--dispatcher-job` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | expected_record_sha256 | `--expected-record-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | expected_bundle_sha256 | `--expected-bundle-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | runtime_lock | `--runtime-lock` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | runtime_directory | `--runtime-directory` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | runtime_interface | `--runtime-interface` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | runtime_host | `--runtime-host` | — | required | 1 |  | linux-x86_64 | — |  |
| `aros toolchain producer dispatcher-claim` | claim_output | `--claim-output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-claim` | asset_output | `--asset-output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-dispatch` | record | `--record` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-dispatch` | bundle | `--bundle` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-dispatch` | claim | `--claim` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-dispatch` | claim_asset | `--claim-asset` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-dispatch` | claim_bundle_sha256 | `--claim-bundle-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-dispatch` | source_context | `--source-context` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-dispatch` | dispatcher_context | `--dispatcher-context` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-dispatch` | dispatcher_job | `--dispatcher-job` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-dispatch` | output | `--output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-select` | output_dir | `--output-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | binding | `--binding` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | signature | `--signature` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | expected_binding_sha256 | `--expected-binding-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | expected_signature_sha256 | `--expected-signature-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | record | `--record` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | bundle | `--bundle` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | claim | `--claim` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | claim_asset | `--claim-asset` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | claim_bundle_sha256 | `--claim-bundle-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | source_context | `--source-context` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | dispatcher_context | `--dispatcher-context` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | dispatcher_job | `--dispatcher-job` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | native_context | `--native-context` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | native_event | `--native-event` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-binding` | output | `--output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | record | `--record` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | bundle | `--bundle` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | claim | `--claim` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | claim_asset_id | `--claim-asset-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | source_context | `--source-context` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | dispatcher_context | `--dispatcher-context` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | dispatcher_job | `--dispatcher-job` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | expected_record_sha256 | `--expected-record-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | expected_bundle_sha256 | `--expected-bundle-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | expected_claim_sha256 | `--expected-claim-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | runtime_lock | `--runtime-lock` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | runtime_directory | `--runtime-directory` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | runtime_interface | `--runtime-interface` | — | required | 1 |  |  | — |  |
| `aros toolchain producer dispatcher-verify-claim` | runtime_host | `--runtime-host` | — | required | 1 |  | linux-x86_64 | — |  |
| `aros toolchain producer dispatcher-verify-claim` | output | `--output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer environment` | host | `--host` | — | required | 1 |  |  | — |  |
| `aros toolchain producer environment` | output | `--output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer environment` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer host-preflight` | source_lock | `--source-lock` | — | required | 1 |  |  | — |  |
| `aros toolchain producer host-preflight` | profiles | `--profiles` | — | required | 1 |  |  | — |  |
| `aros toolchain producer host-preflight` | preset | `--preset` | — | required | 1 |  |  | — |  |
| `aros toolchain producer host-preflight` | host | `--host` | — | required | 1 |  |  | — |  |
| `aros toolchain producer host-preflight` | cache_dir | `--cache-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer host-preflight` | python_env_dir | `--python-env-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer index` | directory | `--directory` | — | required | 1 |  |  | — |  |
| `aros toolchain producer index` | release_id | `--release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer index` | base_url | `--base-url` | — | required | 1 |  |  | — |  |
| `aros toolchain producer index` | release_format | `--release-format` | — | optional | 1 |  | legacy-v1, family-v2 | — |  |
| `aros toolchain producer index` | source_lock_filename | `--source-lock-filename` | — | optional | 1 |  |  | — | lane_inputs, subject_manifest, subject_manifest_sha256, forbidden_prefixes |
| `aros toolchain producer index` | lane_inputs | `--lane-inputs` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer index` | subject_manifest | `--subject-manifest` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer index` | subject_manifest_sha256 | `--subject-manifest-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer index` | forbidden_prefixes | `--forbidden-prefix` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer index` | stage | `--stage` | — | required | 1 |  | pre-attestation, final | — |  |
| `aros toolchain producer index` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer materialize-engine-free-source` | source_dir | `--source-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer materialize-engine-free-source` | recipe | `--recipe` | — | exactly one of source_identity | 1 |  |  | — | source_commit, source_tree |
| `aros toolchain producer materialize-engine-free-source` | source_commit | `--source-commit` | — | exactly one of source_identity | 1 |  |  | — |  |
| `aros toolchain producer materialize-engine-free-source` | source_tree | `--source-tree` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer materialize-engine-free-source` | output_dir | `--output-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer materialize-engine-free-source` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer overlay` | producer_dir | `--producer-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer overlay` | repository | `--repository` | — | required | 1 |  |  | — |  |
| `aros toolchain producer overlay` | check | `--check` | — | optional | 0 | false |  | — |  |
| `aros toolchain producer overlay` | check_heads | `--check-heads` | — | optional | 0 | false |  | — |  |
| `aros toolchain producer overlay` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer package` | recipe | `--recipe` | — | required | 1 |  |  | — |  |
| `aros toolchain producer package` | source_lock | `--source-lock` | — | required | 1 |  |  | — |  |
| `aros toolchain producer package` | profiles | `--profiles` | — | required | 1 |  |  | — |  |
| `aros toolchain producer package` | preset | `--preset` | — | required | 1 |  |  | — |  |
| `aros toolchain producer package` | release_id | `--release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer package` | host | `--host` | — | required | 1 |  |  | — |  |
| `aros toolchain producer package` | build_environment | `--build-environment` | — | required | 1 |  |  | — |  |
| `aros toolchain producer package` | forbidden_prefixes | `--forbidden-prefix` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer package` | input_dir | `--input-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer package` | output_dir | `--output-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer package` | package_format | `--package-format` | — | optional | 1 |  | legacy-v1, family-v2 | — |  |
| `aros toolchain producer package` | build_result | `--build-result` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer package` | build_result_sha256 | `--build-result-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer package` | build_work_dir | `--build-work-dir` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer package` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer prepare-recovery` | qualification_evidence | `--qualification-evidence` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | release_dir | `--release-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | source_tag_object | `--source-tag-object` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | source_tag_commit | `--source-tag-commit` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | recovery_release_id | `--recovery-release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | recovery_tag_object | `--recovery-tag-object` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | recovery_tag_commit | `--recovery-tag-commit` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | source_repository | `--source-repository` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | source_workflow | `--source-workflow` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | attestation_repository | `--attestation-repository` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | attestation_workflow | `--attestation-workflow` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | attestation_signer | `--attestation-signer` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | now | `--now` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | output | `--output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer prepare-recovery` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer profile` | recipe | `--recipe` | — | required | 1 |  |  | — |  |
| `aros toolchain producer profile` | profiles | `--profiles` | — | required | 1 |  |  | — |  |
| `aros toolchain producer profile` | preset | `--preset` | — | required | 1 |  |  | — |  |
| `aros toolchain producer profile` | source_dir | `--source-dir` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer profile` | source_preset | `--source-preset` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer profile` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer recipe` | source_dir | `--source-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer recipe` | producer_dir | `--producer-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer recipe` | tools_dir | `--tools-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer recipe` | source_lock | `--source-lock` | — | required | 1 |  |  | — |  |
| `aros toolchain producer recipe` | profiles | `--profiles` | — | required | 1 |  |  | — |  |
| `aros toolchain producer recipe` | output | `--output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer recipe` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer record-qualification` | release_dir | `--release-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | release_format | `--release-format` | — | optional | 1 |  | legacy-v1, family-v2 | — |  |
| `aros toolchain producer record-qualification` | source_lock_filename | `--source-lock-filename` | — | optional | 1 |  |  | — | inputs_sha256, index_sha256, selection, selection_sha256, subject_manifest, subject_manifest_sha256, source_run_attempt, forbidden_prefixes |
| `aros toolchain producer record-qualification` | lifecycle_reports_dir | `--lifecycle-reports-dir` | — | optional | 1 |  |  | — | selection, inputs_sha256, source_run_attempt |
| `aros toolchain producer record-qualification` | comparison_reports_dir | `--comparison-reports-dir` | — | optional | 1 |  |  | — | selection, inputs_sha256, source_run_attempt |
| `aros toolchain producer record-qualification` | compatibility_reports_dir | `--compatibility-reports-dir` | — | optional | 1 |  |  | — | selection, inputs_sha256, source_run_attempt |
| `aros toolchain producer record-qualification` | inputs_sha256 | `--inputs-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | index_sha256 | `--index-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | selection | `--selection` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | selection_sha256 | `--selection-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | subject_manifest | `--subject-manifest` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | subject_manifest_sha256 | `--subject-manifest-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | forbidden_prefixes | `--forbidden-prefix` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | source_repository | `--source-repository` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | source_workflow | `--source-workflow` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | source_run_id | `--source-run-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | source_run_attempt | `--source-run-attempt` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | source_tag | `--source-tag` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | source_tag_object | `--source-tag-object` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | source_tag_commit | `--source-tag-commit` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | attestation_repository | `--attestation-repository` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | attestation_workflow | `--attestation-workflow` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | attestation_signer | `--attestation-signer` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | created_at | `--created-at` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | expires_at | `--expires-at` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | compiler_run_id | `--compiler-run-id` | — | optional | 1 |  |  | — | source_lock_filename |
| `aros toolchain producer record-qualification` | compiler_repository | `--compiler-repository` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | compiler_workflow | `--compiler-workflow` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | compiler_run_attempt | `--compiler-run-attempt` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | compiler_producer_commit | `--compiler-producer-commit` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | compiler_source_tag | `--compiler-source-tag` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | compiler_manifest_sha256 | `--compiler-manifest-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | output | `--output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer record-qualification` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer release-plan` | directory | `--directory` | — | required | 1 |  |  | — |  |
| `aros toolchain producer release-plan` | inputs_sha256 | `--inputs-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer release-plan` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer repackage` | release_format | `--release-format` | — | optional | 1 |  | legacy-v1, family-v2 | — |  |
| `aros toolchain producer repackage` | recovery_request | `--recovery-request` | — | required | 1 |  |  | — |  |
| `aros toolchain producer repackage` | source_package_dir | `--source-package-dir` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | source_release_id | `--source-release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer repackage` | recipe | `--recipe` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | source_lock | `--source-lock` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | profiles | `--profiles` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | preset | `--preset` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | host | `--host` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | build_environment | `--build-environment` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | release_dir | `--release-dir` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | base_url | `--base-url` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | inputs_sha256 | `--inputs-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | index_sha256 | `--index-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | selection | `--selection` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | selection_sha256 | `--selection-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | subject_manifest | `--subject-manifest` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | subject_manifest_sha256 | `--subject-manifest-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | qualification_evidence | `--qualification-evidence` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | qualification_sha256 | `--qualification-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | policy | `--policy` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | policy_sha256 | `--policy-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | recovery_request_sha256 | `--recovery-request-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | asset | `--asset` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | forbidden_prefixes | `--forbidden-prefix` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer repackage` | first_extraction_dir | `--first-extraction-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer repackage` | second_extraction_dir | `--second-extraction-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer repackage` | first_output_dir | `--first-output-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer repackage` | second_output_dir | `--second-output-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer repackage` | comparison_output | `--comparison-output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer repackage` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer validate-recovery` | recovery_request | `--recovery-request` | — | required | 1 |  |  | — |  |
| `aros toolchain producer validate-recovery` | release_dir | `--release-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer validate-recovery` | output | `--output` | — | required | 1 |  |  | — |  |
| `aros toolchain producer validate-recovery` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer verify-package` | recipe | `--recipe` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | source_lock | `--source-lock` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | profiles | `--profiles` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | preset | `--preset` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | release_id | `--release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | host | `--host` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | build_environment | `--build-environment` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | forbidden_prefixes | `--forbidden-prefix` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | input_dir | `--input-dir` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | package_format | `--package-format` | — | optional | 1 |  | legacy-v1, family-v2 | — |  |
| `aros toolchain producer verify-package` | package_measurement | `--package-measurement` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | package_measurement_sha256 | `--package-measurement-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | executor_contract_sha256 | `--executor-contract-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | executor_binary_sha256 | `--executor-binary-sha256` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer verify-package` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer verify-qualification` | directory | `--directory` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | release_id | `--release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | base_url | `--base-url` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | inputs_sha256 | `--inputs-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | index_sha256 | `--index-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | selection | `--selection` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | selection_sha256 | `--selection-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | subject_manifest | `--subject-manifest` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | subject_manifest_sha256 | `--subject-manifest-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | forbidden_prefixes | `--forbidden-prefix` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer verify-qualification` | qualification_evidence | `--qualification-evidence` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | qualification_sha256 | `--qualification-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | policy | `--policy` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-qualification` | policy_sha256 | `--policy-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | directory | `--directory` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | release_id | `--release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | base_url | `--base-url` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | inputs_sha256 | `--inputs-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | index_sha256 | `--index-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | selection | `--selection` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | selection_sha256 | `--selection-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | subject_manifest | `--subject-manifest` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | subject_manifest_sha256 | `--subject-manifest-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | forbidden_prefixes | `--forbidden-prefix` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain producer verify-recovery` | qualification_evidence | `--qualification-evidence` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | qualification_sha256 | `--qualification-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | policy | `--policy` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | policy_sha256 | `--policy-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | recovery_request | `--recovery-request` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-recovery` | recovery_request_sha256 | `--recovery-request-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | directory | `--directory` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | release_id | `--release-id` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | base_url | `--base-url` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | inputs_sha256 | `--inputs-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | index_sha256 | `--index-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | selection | `--selection` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | selection_sha256 | `--selection-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | subject_manifest | `--subject-manifest` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | subject_manifest_sha256 | `--subject-manifest-sha256` | — | required | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | forbidden_prefixes | `--forbidden-prefix` | — | optional | 1 |  |  | — |  |
| `aros toolchain producer verify-release-evidence` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain register` | source | `--source` | — | required | 1 |  |  | — |  |
| `aros toolchain register` | store | `--store` | — | optional | 1 |  |  | — |  |
| `aros toolchain register` | apply | `--apply` | — | optional | 1 |  |  | — |  |
| `aros toolchain register` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain remove` | managed_id | `--managed-id` | — | required | 1 |  |  | — |  |
| `aros toolchain remove` | store | `--store` | — | optional | 1 |  |  | — |  |
| `aros toolchain remove` | apply | `--apply` | — | optional | 1 |  |  | — |  |
| `aros toolchain remove` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain select` | release_lock | `--release-lock` | — | required | 1 |  |  | — |  |
| `aros toolchain select` | store | `--store` | — | optional | 1 |  |  | — |  |
| `aros toolchain select` | apply | `--apply` | — | optional | 1 |  |  | — |  |
| `aros toolchain select` | format | `--format` | — | optional | 1 | human | human, json | — |  |
| `aros toolchain verify` | preset | `-p, --preset` | — | required | 1 |  |  | — |  |
| `aros toolchain verify` | local | `--local` | — | optional | 1 |  |  | — |  |

## Command notes

### `aros toolchain producer materialize-engine-free-source`

Source identity: select --recipe OR both --source-commit and --source-tree. Neither half of the explicit pair is valid alone. All identities bind a clean committed checkout; this command does not change a compiler package or its recipe.

### `aros toolchain producer repackage`

Format selection: omitted or --release-format legacy-v1 requires --source-package-dir, --recipe, --source-lock, --profiles, --preset, --host and --build-environment. Explicit family-v2 requires the complete release/evidence selection and all independently retained digests, plus one exact --asset; it derives package context from that selected input group. Do not mix V1 and V2 selectors. All five output/extraction/comparison destinations must be absent, nonoverlapping and outside selected evidence, with existing nonsymlink parents. This command executes two local packaging operations, not compiler A/B builds, signing or publication.

### `aros toolchain producer verify-package`

Portable original-build readback: pass all four --package-measurement, --package-measurement-sha256, --executor-contract-sha256 and --executor-binary-sha256 selectors with explicit --package-format family-v2. Digests must be selected outside the export; this read-only byte join does not authenticate original jobs, signatures or publication. Without these selectors, ordinary package verification is unchanged.
