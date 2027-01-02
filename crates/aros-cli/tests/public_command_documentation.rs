//! Keep the visible `aros` command tree and its public reference in lockstep.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CLI_REFERENCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs-site/src/content/docs/reference/cli.md"
));
const DIAGNOSTICS_REFERENCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs-site/src/content/docs/reference/diagnostics.md"
));

/// Every public Astro page that currently contains an executable `aros` shell
/// example and the focused fixture suite that owns its semantics. The test
/// below discovers examples from the pages themselves, so adding a new page
/// with an `aros` command requires an intentional semantic-owner entry here.
const DOCUMENTED_AROS_EXAMPLE_PAGES: &[(&str, &str)] = &[
    (
        "getting-started/installation.md",
        "discoverability_cli.rs::completions_are_deterministic_public_and_side_effect_free",
    ),
    (
        "getting-started/quick-start.md",
        "source_cli.rs, public_cli_semantics.rs, discoverability_cli.rs",
    ),
    (
        "contributing/development.md",
        "main.rs::tests::iso_boot_flags_require_iso_and_conflict_with_multiboot_modules; commands.rs::tests::iso_and_jit_modes_are_limited_to_pc_x86_64; boot.rs::tests::jit_parser_requires_renderer_symbol_pixel_and_exact_pass_marker; boot.rs::tests::iso_snapshot_is_hashed_read_only_and_does_not_modify_the_source",
    ),
    (
        "reference/cli.md",
        "public_cli_semantics.rs, toolchain_plan_cli.rs, observability_cli.rs, sdk_package_cli.rs, sdk_source_cli.rs",
    ),
    (
        "reference/native-media-inputs.md",
        "native_media_prepare_cli.rs",
    ),
    (
        "reference/diagnostics.md",
        "observability_cli.rs::invalid_invocation_is_one_versioned_json_diagnostic",
    ),
    (
        "reference/troubleshooting.md",
        "observability_cli.rs::command_failure_and_local_jsonl_log_are_structured_and_separate",
    ),
    (
        "workflows/build.md",
        "source_cli.rs, public_cli_semantics.rs, observability_cli.rs",
    ),
    (
        "workflows/boards.md",
        "public_cli_semantics.rs::public_board_init_semantic_cases_cover_models_defaults_and_environment",
    ),
    (
        "workflows/cache.md",
        "discoverability_cli.rs::cache_status_is_passive_versioned_and_never_starts_a_backend; public_cli_semantics.rs::managed_compiler_cache_lifecycle_is_preview_bound_and_backend_scoped; public_cli_semantics.rs::source_cache_product_plan_keeps_unpinned_measurements_explicit; public_cli_semantics.rs::source_cache_lifecycle_retains_a_closed_selection_and_removes_only_one_role; public_cli_semantics.rs::archive_cache_uses_one_explicit_cross_host_selection_without_installing; public_cli_semantics.rs::cargo_cache_lifecycle_is_exact_retained_and_preview_applied; public_cli_semantics.rs::genmf_cache_commands_keep_content_addressed_generations_explicit",
    ),
    (
        "workflows/cross-development.md",
        "public_cli_semantics.rs::relative_engine_override_stays_at_the_invocation_directory",
    ),
    (
        "workflows/os-packages.md",
        "package_cli.rs::staged_packages_are_packed_by_the_named_program; package_cli.rs::an_own_slice_file_and_an_earlier_result_are_used; package_cli.rs::packages_are_cut_by_the_recipes_of_their_files",
    ),
    (
        "workflows/source.md",
        "source_cli.rs::source_commands_have_one_canonical_surface_without_aliases",
    ),
    (
        "workflows/sdks.md",
        "sdk_package_cli.rs::sdk_managed_cli_acquires_installs_lists_verifies_and_prints_application_sdk_path; sdk_package_cli.rs::sdk_project_cli_previews_applies_reuses_and_reads_a_portable_application_lock; sdk_package_cli.rs::sdk_project_cli_restores_a_fresh_checkout_from_verified_offline_cache",
    ),
    (
        "workflows/toolchain-producer.md",
        "toolchain_plan_cli.rs::native_plan_binds_its_declared_contract_without_mutation; public_cli_semantics.rs::source_cache_product_plan_keeps_unpinned_measurements_explicit",
    ),
    (
        "workflows/toolchains.md",
        "toolchain_management_cli.rs, toolchain_selection_cli.rs, discoverability_cli.rs",
    ),
    (
        "workflows/upstream-aros.md",
        "source_cli.rs, toolchain_management_cli.rs",
    ),
];

const fn aros() -> &'static str {
    env!("CARGO_BIN_EXE_aros")
}

fn help(arguments: &[String]) -> String {
    let output = Command::new(aros())
        .args(arguments)
        .arg("--help")
        .output()
        .expect("public command help must execute");
    assert!(
        output.status.success(),
        "help for `aros {}` failed: {}",
        arguments.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("public command help must be UTF-8")
}

#[test]
fn build_compiler_cache_help_matches_managed_offline_selection() {
    let commands = [
        vec!["build".to_owned()],
        vec!["board".to_owned(), "build".to_owned()],
        vec!["toolchain".to_owned(), "build".to_owned()],
    ];

    for command in commands {
        let output = help(&command);
        assert!(
            output.contains("Use prepared local backends in order")
                && output.contains("prepared AROS-owned local namespace")
                && output.contains("sccache, then ccache")
                && output.contains("works offline"),
            "`aros {}` must describe automatic managed offline selection:\n{output}",
            command.join(" ")
        );
        assert!(
            output.contains("Require a prepared AROS-owned local namespace")
                && output.contains("works offline"),
            "`aros {}` must describe explicit managed offline selection:\n{output}",
            command.join(" ")
        );
        assert!(
            !output.contains("offline builds disable automatic caching")
                && !output.contains("offline build rejects an unverified storage scope"),
            "`aros {}` must not expose obsolete compiler-cache offline wording:\n{output}",
            command.join(" ")
        );
        if command == ["toolchain", "build"] {
            assert!(output.contains("[default: off]"));
            assert!(output.contains("--compiler-cache-dir"));
        }
    }
}

fn subcommands(help: &str) -> Vec<String> {
    let mut commands = Vec::new();
    let mut in_commands = false;
    for line in help.lines() {
        if line == "Commands:" {
            in_commands = true;
            continue;
        }
        if in_commands && line.is_empty() {
            break;
        }
        if !in_commands {
            continue;
        }
        let Some(name) = line.split_whitespace().next() else {
            continue;
        };
        if name != "help" {
            commands.push(name.to_owned());
        }
    }
    commands
}

fn collect_leaves(arguments: &[String], leaves: &mut BTreeSet<String>) {
    let children = subcommands(&help(arguments));
    if children.is_empty() {
        assert!(
            !arguments.is_empty(),
            "the root command unexpectedly has no public subcommands"
        );
        leaves.insert(arguments.join(" "));
        return;
    }
    for child in children {
        let mut nested = arguments.to_owned();
        nested.push(child);
        collect_leaves(&nested, leaves);
    }
}

fn documentation_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs-site/src/content/docs")
}

fn collect_markdown_pages(root: &Path, directory: &Path, pages: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(directory).unwrap_or_else(|error| {
        panic!(
            "could not read documentation directory {}: {error}",
            directory.display()
        )
    });
    for entry in entries {
        let entry = entry.unwrap_or_else(|error| {
            panic!(
                "could not read a documentation directory entry below {}: {error}",
                directory.display()
            )
        });
        let path = entry.path();
        if path.is_dir() {
            collect_markdown_pages(root, &path, pages);
            continue;
        }
        let extension = path.extension().and_then(|value| value.to_str());
        if matches!(extension, Some("md" | "mdx")) {
            assert!(
                path.strip_prefix(root).is_ok(),
                "documentation page {} escaped its declared root {}",
                path.display(),
                root.display()
            );
            pages.push(path);
        }
    }
}

fn shell_words(input: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut escaped = false;

    for character in input.chars() {
        if escaped {
            word.push(character);
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            } else {
                word.push(character);
            }
            continue;
        }
        if matches!(character, '\'' | '"') {
            quote = Some(character);
        } else if character.is_whitespace() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(character);
        }
    }

    if escaped {
        return Err("unfinished shell escape".to_owned());
    }
    if quote.is_some() {
        return Err("unfinished shell quote".to_owned());
    }
    if !word.is_empty() {
        words.push(word);
    }
    Ok(words)
}

fn documented_aros_invocations(document: &str) -> Result<Vec<Vec<String>>, String> {
    let lines = document.lines().collect::<Vec<_>>();
    let mut invocations = Vec::new();
    let mut in_fenced_block = false;
    let mut index = 0;

    while let Some(line) = lines.get(index) {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_fenced_block = !in_fenced_block;
            index += 1;
            continue;
        }
        if !in_fenced_block {
            index += 1;
            continue;
        }

        let is_aros = trimmed.starts_with("aros ") || trimmed == "aros";
        let is_variable_aros = trimmed.starts_with("\"$AROS\" ") || trimmed == "\"$AROS\"";
        if !is_aros && !is_variable_aros {
            index += 1;
            continue;
        }

        let mut command = trimmed.to_owned();
        while command.trim_end().ends_with('\\') {
            command = command
                .trim_end()
                .trim_end_matches('\\')
                .trim_end()
                .to_owned();
            index += 1;
            let continuation = lines
                .get(index)
                .ok_or_else(|| "unfinished continued shell command".to_owned())?;
            command.push(' ');
            command.push_str(continuation.trim());
        }

        let mut arguments = shell_words(&command)?;
        if arguments.first().is_some_and(|program| program == "$AROS") {
            "aros".clone_into(&mut arguments[0]);
        }
        if arguments.first().is_none_or(|program| program != "aros") {
            return Err(format!(
                "did not recognize documented AROS invocation `{command}`"
            ));
        }
        if let Some(redirection) = arguments.iter().position(|argument| {
            argument == ">"
                || argument.starts_with('>')
                || argument.starts_with("1>")
                || argument.starts_with("2>")
        }) {
            arguments.truncate(redirection);
        }
        invocations.push(arguments);
        index += 1;
    }

    if in_fenced_block {
        return Err("unfinished Markdown code fence".to_owned());
    }
    Ok(invocations)
}

#[test]
fn public_cli_reference_covers_every_visible_leaf_command() {
    let mut leaves = BTreeSet::new();
    collect_leaves(&[], &mut leaves);

    assert!(
        !leaves.is_empty(),
        "the root command must expose at least one visible public leaf command"
    );
    assert!(
        CLI_REFERENCE.contains("/aros-tools/reference/cli-contract/"),
        "the public command reference must link to the source-derived CLI contract"
    );

    let missing = leaves
        .iter()
        .filter(|command| !CLI_REFERENCE.contains(&format!("`aros {command}`")))
        .cloned()
        .collect::<Vec<_>>();
    assert!(
        missing.is_empty(),
        "visible public commands absent from docs-site/src/content/docs/reference/cli.md: {missing:?}"
    );
}

#[test]
fn public_reference_preserves_the_current_board_native_lifecycle_and_installation_boundaries() {
    assert!(
        CLI_REFERENCE.contains("typed model-specific profile template"),
        "board init must describe the selected model rather than a legacy fixed template"
    );
    assert!(
        !CLI_REFERENCE.contains("Pi-4 USB-ECM profile template"),
        "board init must not promise a fixed Pi-4 USB-ECM template"
    );
    assert!(
        CLI_REFERENCE.contains("`--resume-from compiler`"),
        "the documented native lifecycle must expose its compiler-only resume boundary"
    );
    assert!(
        CLI_REFERENCE.contains("checks their inventory, modes, sizes, and snapshotted bytes"),
        "the installer reference must state its actual verification boundary"
    );
    assert!(
        DIAGNOSTICS_REFERENCE.contains("`aros toolchain build` also exposes `AX0801`"),
        "the diagnostics reference must connect AX0801 to the public native build command"
    );
    assert!(
        CLI_REFERENCE.contains("older unreleased revisions accepted bare `aros clean`"),
        "the cleanup reference must retain its explicit migration boundary"
    );
}

#[test]
fn development_guide_iso_jit_example_matches_the_supported_cli_contract() {
    let path = documentation_root().join("contributing/development.md");
    let document = fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "could not read development guide {}: {error}",
            path.display()
        )
    });
    let invocations = documented_aros_invocations(&document)
        .expect("development-guide AROS examples must be valid shell commands");
    let test_invocation = invocations
        .iter()
        .find(|invocation| invocation.get(1).is_some_and(|argument| argument == "test"))
        .expect("development guide must retain its direct ISO test example");
    assert_eq!(
        test_invocation,
        &[
            "aros",
            "test",
            "--preset",
            "pc-x86_64",
            "--iso",
            "build/pc-x86_64/aros-x86_64-pc.iso",
            "--require-llvmpipe-jit",
            "--timeout",
            "120",
            "--memory",
            "1024",
        ]
    );

    let help = Command::new(aros())
        .args(&test_invocation[1..])
        .arg("--help")
        .output()
        .expect("the documented ISO test invocation must reach CLI help");
    assert!(
        help.status.success(),
        "the documented ISO test invocation must parse: {}",
        String::from_utf8_lossy(&help.stderr)
    );
    let help = String::from_utf8(help.stdout).expect("CLI help must be UTF-8");
    assert!(help.contains("--iso <PATH>"), "{help}");
    assert!(help.contains("--require-llvmpipe-jit"), "{help}");

    let owner = DOCUMENTED_AROS_EXAMPLE_PAGES
        .iter()
        .find(|(page, _)| *page == "contributing/development.md")
        .map(|(_, owner)| *owner)
        .expect("the development guide must declare its semantic fixture owner");
    assert!(owner.contains("iso_boot_flags_require_iso_and_conflict_with_multiboot_modules"));
    assert!(owner.contains("jit_parser_requires_renderer_symbol_pixel_and_exact_pass_marker"));
}

#[test]
fn published_aros_examples_parse_and_have_a_semantic_fixture_owner() {
    let root = documentation_root();
    let declared_pages = DOCUMENTED_AROS_EXAMPLE_PAGES
        .iter()
        .map(|(page, owner)| ((*page).to_owned(), (*owner).to_owned()))
        .collect::<BTreeMap<_, _>>();
    let mut pages = Vec::new();
    collect_markdown_pages(&root, &root, &mut pages);
    pages.sort();

    let mut observed_pages = BTreeSet::new();
    for page in pages {
        let relative = page
            .strip_prefix(&root)
            .expect("documentation page is below the declared root")
            .to_string_lossy()
            .replace('\\', "/");
        let document = fs::read_to_string(&page).unwrap_or_else(|error| {
            panic!(
                "could not read documentation page {}: {error}",
                page.display()
            )
        });
        let invocations = documented_aros_invocations(&document).unwrap_or_else(|error| {
            panic!("could not parse documented command in {relative}: {error}")
        });
        if invocations.is_empty() {
            continue;
        }
        let owner = declared_pages.get(&relative).unwrap_or_else(|| {
            panic!(
                "public AROS examples in {relative} have no declared semantic fixture owner; add one to DOCUMENTED_AROS_EXAMPLE_PAGES"
            )
        });
        assert!(
            !owner.is_empty(),
            "public AROS examples in {relative} must name their semantic fixture owner"
        );
        observed_pages.insert(relative.clone());

        for mut invocation in invocations {
            // Documentation names the caller's independently reviewed digest;
            // --help checks syntax, never executes the example or trusts a pin.
            for argument in &mut invocation {
                if matches!(
                    argument.as_str(),
                    "REVIEWED_SHA256" | "PREVIEW_TOKEN_SHA256" | "$REVIEWED_MANIFEST_SHA256"
                ) {
                    *argument = "0".repeat(64);
                }
            }
            let output = if invocation.len() == 2 && invocation[1] == "--version" {
                Command::new(aros()).arg("--version").output()
            } else {
                Command::new(aros())
                    .args(&invocation[1..])
                    .arg("--help")
                    .output()
            }
            .unwrap_or_else(|error| {
                panic!(
                    "documented command `{} {}` in {relative} could not execute: {error}",
                    invocation[0],
                    invocation[1..].join(" ")
                )
            });
            assert!(
                output.status.success(),
                "documented command `{} {}` in {relative} is not accepted by the built CLI: {}",
                invocation[0],
                invocation[1..].join(" "),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    let declared = declared_pages.keys().cloned().collect::<BTreeSet<_>>();
    assert_eq!(
        observed_pages, declared,
        "the semantic-owner inventory must contain exactly the public pages with executable AROS examples"
    );
}
