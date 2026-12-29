use std::fs;
use std::time::Duration;

use aros_cache::{
    CacheFamily, CacheRetentionRelease, apply_removal, apply_retention_release, preview_removal,
    preview_retention_release,
};
use aros_common::CancellationToken;

use crate::genmf_cache::{
    GenmfCacheEntryState, GenmfCacheRequest, list, materialize, materialize_selected, refresh,
    retain, select, select_lifecycle_object, status, verify,
};

fn fixture() -> (tempfile::TempDir, GenmfCacheRequest) {
    let temporary = tempfile::tempdir().unwrap();
    let source = temporary.path().join("source");
    let cache = temporary.path().join("cache");
    fs::create_dir_all(source.join("config")).unwrap();
    fs::create_dir_all(source.join("tools/genmf")).unwrap();
    fs::create_dir_all(source.join("rom")).unwrap();
    fs::create_dir(&cache).unwrap();
    fs::write(
        source.join("config/make.tmpl"),
        "%include make-common.tmpl\nmain-template\n",
    )
    .unwrap();
    fs::write(source.join("config/make-common.tmpl"), "common-template\n").unwrap();
    fs::write(
        source.join("tools/genmf/genmf.py"),
        "import pathlib, sys\n".to_owned()
            + "template, source, output = map(pathlib.Path, sys.argv[1:])\n"
            + "output.write_bytes(template.read_bytes() + source.read_bytes())\n",
    )
    .unwrap();
    fs::write(source.join("rom/mmakefile"), "%build_program one\n").unwrap();
    let request = GenmfCacheRequest {
        source_dir: source,
        cache_dir: cache,
        python: which::which("python3").unwrap(),
        timeout: Duration::from_secs(10),
    };
    (temporary, request)
}

fn replace_preserving_mtime(path: &std::path::Path, bytes: &[u8]) {
    let modified = fs::metadata(path)
        .expect("inspect fixture input")
        .modified()
        .expect("read fixture input mtime");
    fs::write(path, bytes).expect("replace fixture input");
    fs::File::open(path)
        .expect("open replaced fixture input")
        .set_times(fs::FileTimes::new().set_modified(modified))
        .expect("restore fixture input mtime");
}

#[test]
fn status_is_passive_and_refresh_publishes_a_verified_immutable_generation() {
    let (_temporary, request) = fixture();
    let report = status(&request.cache_dir).unwrap();
    assert_eq!(report.operation, "genmf.status");
    assert!(!report.side_effects.creates_state);
    assert!(!request.cache_dir.join("genmf").exists());

    let refreshed = refresh(&request, &CancellationToken::default()).unwrap();
    assert_eq!(refreshed.entries.len(), 1);
    assert!(
        refreshed.entries[0]
            .generation_dir
            .join("expansion.mk")
            .is_file()
    );
    let verified = verify(&request).unwrap();
    assert_eq!(verified.entries.len(), 1);
    assert_eq!(
        fs::read(verified.entries[0].generation_dir.join("expansion.mk")).unwrap(),
        b"%include make-common.tmpl\nmain-template\n%build_program one\n"
    );
}

#[test]
fn lifecycle_retention_is_closed_and_removal_is_exact_and_lease_safe() {
    let (_temporary, request) = fixture();
    fs::create_dir_all(request.source_dir.join("workbench")).unwrap();
    fs::write(
        request.source_dir.join("workbench/mmakefile"),
        "%build_program two\n",
    )
    .unwrap();
    let refreshed = refresh(&request, &CancellationToken::default()).unwrap();
    assert_eq!(refreshed.entries.len(), 2);

    let (selection, retention) = retain(&request, "reference-set").unwrap();
    assert_eq!(selection.entries.len(), 2);
    assert_eq!(retention.objects.len(), 2);

    let (entry, object) = select_lifecycle_object(&request, "rom/mmakefile").unwrap();
    let retained = preview_removal(&object).unwrap();
    assert!(!retained.eligible);
    assert_eq!(retained.blockers[0].name, "reference-set");

    let release = CacheRetentionRelease {
        family: CacheFamily::Genmf,
        cache_root: request.cache_dir.clone(),
        name: "reference-set".to_owned(),
    };
    let release_preview = preview_retention_release(&release).unwrap();
    let released = apply_retention_release(&release, &release_preview.apply_token).unwrap();
    assert_eq!(released.outcome, "retention_reference_released");

    let preview = preview_removal(&object).unwrap();
    assert!(preview.eligible);
    let active = materialize(&request, false, &CancellationToken::default()).unwrap();
    assert!(
        apply_removal(&object, &preview.apply_token).is_err(),
        "an active verifier materialization lease must reject removal"
    );
    drop(active);

    let preview = preview_removal(&object).unwrap();
    let removed = apply_removal(&object, &preview.apply_token).unwrap();
    assert_eq!(removed.outcome, "object_removed");
    assert!(
        !request
            .cache_dir
            .join("genmf/v1")
            .join(&entry.generation)
            .exists()
    );
    let other = select_lifecycle_object(&request, "workbench/mmakefile")
        .unwrap()
        .0;
    assert!(
        request
            .cache_dir
            .join("genmf/v1")
            .join(other.generation)
            .is_dir(),
        "removal must not affect another current selected generation"
    );
}

#[test]
fn content_identities_reject_preserved_mtime_staleness_and_legacy_path_collisions() {
    let (temporary, request) = fixture();
    let first = refresh(&request, &CancellationToken::default()).unwrap();
    let first_generation = first.entries[0].selection.generation.clone();
    let source = request.source_dir.join("rom/mmakefile");
    let metadata = fs::metadata(&source).unwrap();
    let modified = metadata.modified().unwrap();
    fs::write(&source, "%build_program two\n").unwrap();
    fs::File::open(&source)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(modified))
        .unwrap();

    let refreshed = refresh(&request, &CancellationToken::default()).unwrap();
    assert_ne!(refreshed.entries[0].selection.generation, first_generation);
    assert!(verify(&request).is_ok());

    let alternate_source = temporary.path().join("alternate-source");
    fs::create_dir_all(alternate_source.join("config")).unwrap();
    fs::create_dir_all(alternate_source.join("tools/genmf")).unwrap();
    fs::create_dir_all(alternate_source.join("rom")).unwrap();
    for relative in [
        "config/make.tmpl",
        "config/make-common.tmpl",
        "tools/genmf/genmf.py",
    ] {
        fs::copy(
            request.source_dir.join(relative),
            alternate_source.join(relative),
        )
        .unwrap();
    }
    fs::write(
        alternate_source.join("rom/mmakefile"),
        "%build_program alternate-root\n",
    )
    .unwrap();
    let alternate_request = GenmfCacheRequest {
        source_dir: alternate_source,
        ..request.clone()
    };
    let alternate = refresh(&alternate_request, &CancellationToken::default()).unwrap();
    assert_ne!(
        alternate.entries[0].selection.generation, refreshed.entries[0].selection.generation,
        "a same-named MMake file in another source root with different bytes must not reuse a stale generation"
    );
    assert!(verify(&alternate_request).is_ok());

    fs::create_dir_all(request.source_dir.join("a%b")).unwrap();
    fs::create_dir_all(request.source_dir.join("a")).unwrap();
    fs::write(
        request.source_dir.join("a%b/mmakefile"),
        "%build_program three\n",
    )
    .unwrap();
    fs::write(
        request.source_dir.join("a/b%mmakefile"),
        "%build_program four\n",
    )
    .unwrap();
    let selected = select(&request).unwrap();
    let unique: std::collections::BTreeSet<_> = selected
        .entries
        .iter()
        .map(|entry| entry.generation.as_str())
        .collect();
    assert_eq!(unique.len(), selected.entries.len());
}

#[test]
fn template_and_generator_content_changes_select_new_immutable_generations() {
    let (_temporary, request) = fixture();
    let first = refresh(&request, &CancellationToken::default()).unwrap();
    let first_generation = first.entries[0].selection.generation.clone();

    replace_preserving_mtime(
        &request.source_dir.join("config/make-common.tmpl"),
        b"changed-template\n",
    );
    let template_changed = refresh(&request, &CancellationToken::default()).unwrap();
    let template_generation = template_changed.entries[0].selection.generation.clone();
    assert_ne!(template_generation, first_generation);

    replace_preserving_mtime(
        &request.source_dir.join("tools/genmf/genmf.py"),
        b"import pathlib, sys\ntemplate, source, output = map(pathlib.Path, sys.argv[1:])\noutput.write_bytes(b'changed-generator\\n' + template.read_bytes() + source.read_bytes())\n",
    );
    let generator_changed = refresh(&request, &CancellationToken::default()).unwrap();
    assert_ne!(
        generator_changed.entries[0].selection.generation,
        template_generation
    );
    assert!(verify(&request).is_ok());
}

#[test]
fn failed_generators_never_publish_a_final_generation() {
    let (_temporary, request) = fixture();
    fs::write(
        request.source_dir.join("tools/genmf/genmf.py"),
        "import sys\nsys.stderr.write('intentional failure\\n')\nsys.exit(9)\n",
    )
    .unwrap();
    let failed = refresh(&request, &CancellationToken::default()).unwrap_err();
    assert!(failed.to_string().contains("genmf exited with"));
    assert_eq!(
        list(&request).unwrap().entries[0].state,
        GenmfCacheEntryState::Missing
    );
}

#[cfg(unix)]
#[test]
fn timed_out_generator_process_group_never_publishes_a_final_generation() {
    use std::os::unix::fs::PermissionsExt;

    let (_temporary, mut request) = fixture();
    let wrapper = request.source_dir.join("fixture-python");
    let marker = wrapper.with_file_name(format!(
        "{}.started",
        wrapper.file_name().unwrap().to_string_lossy()
    ));
    fs::write(
        &wrapper,
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then printf '%s\\n' 'Python fixture 1'; exit 0; fi\nprintf started > \"${0}.started\"\n/bin/sleep 60 &\nwait\n",
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    request.python = wrapper;
    // Interpreter setup is deliberately completed outside the measured
    // one-second generator deadline.
    let selection = select(&request).unwrap();
    let generation = selection.entries[0].generation.clone();
    request.timeout = Duration::from_secs(1);

    let materialized =
        materialize_selected(&request, selection, true, &CancellationToken::default());
    assert_eq!(materialized.entries.len(), 1);
    let failure = materialized.entries[0]
        .result
        .as_ref()
        .expect_err("the long-running generator must time out");
    assert!(failure.timed_out);
    assert!(
        failure
            .message
            .contains("GenMF cache refresh exceeded its invocation deadline")
    );
    assert!(marker.is_file(), "the generator branch must have started");
    assert!(!request.cache_dir.join("genmf/v1").join(generation).exists());
}

#[cfg(unix)]
#[test]
fn materialize_selects_the_interpreter_once_before_generating() {
    use std::os::unix::fs::PermissionsExt;

    let (_temporary, mut request) = fixture();
    let wrapper = request.source_dir.join("fixture-python");
    let probe_log = wrapper.with_file_name(format!(
        "{}.probes",
        wrapper.file_name().unwrap().to_string_lossy()
    ));
    let system_python = which::which("python3").unwrap();
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then printf probe >> \"${{0}}.probes\"; printf '%s\\n' 'Python fixture 1'; exit 0; fi\nexec '{}' \"$@\"\n",
            system_python.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    request.python = wrapper;

    let materialized = materialize(&request, true, &CancellationToken::default()).unwrap();

    assert_eq!(materialized.entries.len(), 1);
    assert!(materialized.entries[0].result.is_ok());
    assert_eq!(fs::read(probe_log).unwrap(), b"probe");
}

#[cfg(unix)]
#[test]
fn interpreter_content_and_version_select_a_new_generation() {
    use std::os::unix::fs::PermissionsExt;

    let (_temporary, mut request) = fixture();
    let wrapper = request.source_dir.join("fixture-python");
    let system_python = which::which("python3").unwrap();
    let write_wrapper = |version: &str| {
        fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then printf '%s\\n' '{version}'; exit 0; fi\nexec '{}' \"$@\"\n",
                system_python.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    };
    write_wrapper("Python fixture 1");
    request.python = wrapper.clone();
    let first = refresh(&request, &CancellationToken::default()).unwrap();
    let first_generation = first.entries[0].selection.generation.clone();
    let modified = fs::metadata(&wrapper).unwrap().modified().unwrap();
    write_wrapper("Python fixture 2");
    fs::File::open(&wrapper)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(modified))
        .unwrap();
    let changed = refresh(&request, &CancellationToken::default()).unwrap();
    assert_ne!(changed.entries[0].selection.generation, first_generation);
}

#[test]
fn concurrent_refreshers_publish_or_reuse_only_one_complete_generation() {
    let (_temporary, request) = fixture();
    fs::write(
        request.source_dir.join("tools/genmf/genmf.py"),
        "import pathlib, sys, time\ntime.sleep(0.2)\ntemplate, source, output = map(pathlib.Path, sys.argv[1:])\noutput.write_bytes(template.read_bytes() + source.read_bytes())\n",
    )
    .unwrap();
    let first_request = request.clone();
    let second_request = request.clone();
    let first = std::thread::spawn(move || refresh(&first_request, &CancellationToken::default()));
    let second =
        std::thread::spawn(move || refresh(&second_request, &CancellationToken::default()));
    let first = first.join().expect("first refresher joins").unwrap();
    let second = second.join().expect("second refresher joins").unwrap();
    assert_eq!(
        first.entries[0].selection.generation,
        second.entries[0].selection.generation
    );
    assert!(verify(&request).is_ok());
}

#[test]
fn verification_never_accepts_an_inflight_refresh_generation() {
    let (_temporary, request) = fixture();
    fs::write(
        request.source_dir.join("tools/genmf/genmf.py"),
        "import pathlib, sys, time\ntime.sleep(0.5)\ntemplate, source, output = map(pathlib.Path, sys.argv[1:])\noutput.write_bytes(template.read_bytes() + source.read_bytes())\n",
    )
    .unwrap();
    let refresh_request = request.clone();
    let refresher =
        std::thread::spawn(move || refresh(&refresh_request, &CancellationToken::default()));
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        verify(&request).is_err(),
        "verify must reject a missing final generation while refresh has only private output"
    );
    refresher.join().expect("refresher joins").unwrap();
    assert!(verify(&request).is_ok());
}

#[test]
fn refresh_runs_genmf_without_user_python_or_cargo_environment() {
    let (_temporary, request) = fixture();
    fs::write(
        request.source_dir.join("tools/genmf/genmf.py"),
        "import os, pathlib, sys\nfor name in ('PYTHONPATH', 'PYTHONUSERBASE', 'VIRTUAL_ENV', 'CARGO_HOME'):\n    if os.environ.get(name):\n        raise SystemExit(f'ambient {name} leaked')\ntemplate, source, output = map(pathlib.Path, sys.argv[1:])\noutput.write_bytes(template.read_bytes() + source.read_bytes())\n",
    )
    .unwrap();
    assert!(refresh(&request, &CancellationToken::default()).is_ok());
}

#[test]
fn list_never_reads_generation_payloads_and_verify_rejects_tampering() {
    let (_temporary, request) = fixture();
    let before = list(&request).unwrap();
    assert_eq!(before.entries[0].state, GenmfCacheEntryState::Missing);
    let refreshed = refresh(&request, &CancellationToken::default()).unwrap();
    let generation = &refreshed.entries[0].generation_dir;
    let listed = list(&request).unwrap();
    assert_eq!(
        listed.entries[0].state,
        GenmfCacheEntryState::PresentUnverified
    );
    fs::write(generation.join("expansion.mk"), "tampered\n").unwrap();
    assert!(verify(&request).is_err());
}

#[test]
fn cancelled_refresh_never_publishes_a_generation() {
    let (_temporary, request) = fixture();
    let cancellation = CancellationToken::default();
    cancellation.cancel();
    assert!(refresh(&request, &cancellation).is_err());
    let listed = list(&request).unwrap();
    assert_eq!(listed.entries[0].state, GenmfCacheEntryState::Missing);
}

#[test]
fn template_include_escapes_are_rejected_before_cache_mutation() {
    let (_temporary, request) = fixture();
    fs::write(
        request.source_dir.join("config/make.tmpl"),
        "%include ../outside.tmpl\n",
    )
    .unwrap();
    fs::write(
        request.source_dir.parent().unwrap().join("outside.tmpl"),
        "outside\n",
    )
    .unwrap();
    assert!(refresh(&request, &CancellationToken::default()).is_err());
    assert!(!request.cache_dir.join("genmf").exists());
}

#[cfg(unix)]
#[test]
fn symlinked_template_inputs_are_rejected_before_cache_mutation() {
    use std::os::unix::fs::symlink;

    let (_temporary, request) = fixture();
    let outside = request.source_dir.parent().unwrap().join("outside.tmpl");
    fs::write(&outside, "outside\n").unwrap();
    fs::remove_file(request.source_dir.join("config/make-common.tmpl")).unwrap();
    symlink(&outside, request.source_dir.join("config/make-common.tmpl")).unwrap();
    assert!(refresh(&request, &CancellationToken::default()).is_err());
    assert!(!request.cache_dir.join("genmf").exists());
}

#[test]
fn legacy_source_bytes_use_genmf_listfile_and_a_distinct_cache_identity() {
    let (_temporary, request) = fixture();
    let input = request.source_dir.join("rom/mmakefile");
    fs::write(&input, b"# \xa9 \xa4\n%build_program one\n").unwrap();
    fs::write(
        request.source_dir.join("tools/genmf/genmf.py"),
        r#"
from pathlib import Path
import sys
assert sys.argv[2] == "--listfile"
source, output = map(Path, Path(sys.argv[3]).read_text().split())
output.write_bytes(source.read_bytes())
"#,
    )
    .unwrap();
    let refreshed = refresh(&request, &CancellationToken::default()).unwrap();
    let entry = &refreshed.entries[0];
    assert_eq!(
        fs::read(entry.generation_dir.join("expansion.mk")).unwrap(),
        fs::read(input).unwrap()
    );
    assert_eq!(
        select(&request).unwrap().entries[0].identity.options,
        ["listfile-iso-8859-15-v1"]
    );
}
