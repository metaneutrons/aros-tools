use super::{
    archive_sources, compile_contract, glapi_sources, parse_glapi, parse_mesautil, GLAPI_DIR,
    GLAPI_MMAKE,
};
use crate::parser::{
    collect_mmakefile_fetches_with_context, parse_mmakefile_with_dirs_and_context_and_fetches,
    TargetContext,
};
use crate::testing::{dirs, root, target_context};
use std::fs;
use std::path::Path;

#[test]
fn util_consumer_contract_is_absent_outside_mesa26() {
    let profile = TargetContext {
        mesa_version: Some("20.0.8".to_owned()),
        ..TargetContext::default()
    };
    for target in [None, Some(&profile)] {
        // Neither fetched source nor local util targets are required when
        // this capability is inactive. No compiler-consumer obligation leaks
        // into the Mesa 20 or unselected context.
        let output = super::parse_mesautil(
            Path::new("unused-source-root"),
            &dirs(),
            Path::new("workbench/libs/mesa/libmesautil"),
            target,
            &[],
            &[],
        )
        .unwrap();
        assert!(output.is_none());
    }
}

#[test]
fn runtime_identity_rejects_changed_source_module_names() {
    let root = mesa26_source_root();
    let profile = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    };
    assert_eq!(
        super::runtime_module_name(
            &root,
            Path::new("workbench/libs/mesa"),
            "mesa3dgl-library",
            "mesa3dgl$(MESAGLBUILD)",
            Some(&profile),
        )
        .unwrap()
        .as_deref(),
        Some("mesa3dgl26-3")
    );
    for raw_name in ["different$(MESAGLBUILD)", "mesa3dgl$(MESAGLVERSION)"] {
        assert!(super::runtime_module_name(
            &root,
            Path::new("workbench/libs/mesa"),
            "mesa3dgl-library",
            raw_name,
            Some(&profile),
        )
        .unwrap_err()
        .contains("unexpected Mesa 26 runtime modname"));
    }
}

fn mesa26_source_root() -> std::path::PathBuf {
    let configured = std::env::var_os("AROS_TEST_MESA26_SOURCE_ROOT")
        .or_else(|| std::env::var_os("AROS_TEST_SOURCE_ROOT"))
        .expect("AROS_TEST_MESA26_SOURCE_ROOT must name the Mesa 26 checkout");
    std::path::PathBuf::from(configured)
}

fn opensbi_riscv64_mesa26_profile() -> TargetContext {
    TargetContext {
        cpu: Some("riscv64".to_owned()),
        platform: Some("opensbi".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some(String::new()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    }
}

#[test]
fn mesa26_profile_validation_is_scoped_to_exact_capability_targets() {
    let profile = opensbi_riscv64_mesa26_profile();
    let stdc_dir = Path::new("compiler/crt/stdc");

    assert!(
        compile_contract(stdc_dir, "compiler-stdcio", Some(&profile))
            .unwrap()
            .is_none()
    );
    assert!(archive_sources(
        Path::new("unused-source-root"),
        stdc_dir,
        "compiler-stdcio",
        Some(&profile)
    )
    .unwrap()
    .is_none());

    let gallium_dir = Path::new("workbench/libs/gallium");
    assert!(
        compile_contract(gallium_dir, "not-the-gallium-target", Some(&profile))
            .unwrap()
            .is_none()
    );
    assert!(archive_sources(
        Path::new("unused-source-root"),
        gallium_dir,
        "not-the-gallium-target",
        Some(&profile)
    )
    .unwrap()
    .is_none());

    let compile_error = compile_contract(gallium_dir, "workbench-libs-gallium", Some(&profile))
        .err()
        .expect("recognized Mesa compile contract rejects unsupported RISC-V");
    assert!(compile_error.contains(
        "Mesa 26.3.0 capability does not support target profile cpu=riscv64 platform=opensbi"
    ));

    let archive_error = archive_sources(
        Path::new("unused-source-root"),
        Path::new("workbench/libs/mesa/libcompiler"),
        "mesa3d-linklib-compiler",
        Some(&profile),
    )
    .expect_err("recognized Mesa archive capability rejects unsupported RISC-V");
    assert!(archive_error.contains(
        "Mesa 26.3.0 capability does not support target profile cpu=riscv64 platform=opensbi"
    ));
}

#[test]
fn public_gallium_library_uses_the_selected_mesa26_pipe_headers() {
    let profile = TargetContext {
        cpu: Some("arm".to_owned()),
        platform: Some("raspi".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some(String::new()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some("hard".to_owned()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    };
    let relative = Path::new("workbench/libs/gallium");
    let contract = compile_contract(relative, "workbench-libs-gallium", Some(&profile))
        .unwrap()
        .unwrap();
    for expected in [
        "${AROS_SDK_INCLUDE_DIR}/gallium",
        "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/include",
        "${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/gallium/auxiliary",
    ] {
        assert!(
            contract.includes.iter().any(|path| path == expected),
            "missing {expected}"
        );
    }
    assert!(!contract
        .includes
        .iter()
        .any(|path| path.contains("mesa-20.0.8")));

    let older = TargetContext {
        mesa_version: Some("20.0.8".to_owned()),
        ..profile
    };
    assert!(
        compile_contract(relative, "workbench-libs-gallium", Some(&older))
            .unwrap()
            .is_none()
    );
}

#[test]
fn egl_archive_is_versioned_and_rejects_recipe_drift() {
    let root = mesa26_source_root();
    let profile = TargetContext {
        cpu: Some("aarch64".to_owned()),
        platform: Some("raspi".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some(String::new()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    };
    let relative = Path::new("workbench/libs/egl");
    let sources = super::archive_sources(&root, relative, "workbench-libs-egl", Some(&profile))
        .unwrap()
        .unwrap();
    assert_eq!(sources.c.len(), 16);
    assert!(sources
        .c
        .contains(&format!("{}/src/egl/main/eglsurface", super::SOURCE_ROOT)));
    assert!(sources
        .c
        .contains(&"${AROS_SOURCE_DIR}/workbench/libs/egl/egl_arosmesa".to_owned()));
    let compile = compile_contract(relative, "workbench-libs-egl", Some(&profile))
        .unwrap()
        .unwrap();
    assert!(compile
        .includes
        .contains(&"${AROS_PORTS_DIR}/mesa/mesa-26.3.0/src/egl/main".to_owned()));
    assert!(compile.defines.contains(&"HAVE_AROS_BACKEND".to_owned()));

    let temporary = tempfile::tempdir().unwrap();
    for path in [
        "workbench/libs/egl/mmakefile.src",
        "workbench/libs/mesa/mesa.cfg",
    ] {
        let destination = temporary.path().join(path);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(root.join(path), &destination).unwrap();
    }
    let recipe = temporary.path().join("workbench/libs/egl/mmakefile.src");
    let changed = fs::read_to_string(&recipe).unwrap().replace(
        "$(EGL_PATH)/main/eglsurface",
        "$(EGL_PATH)/main/removed_surface",
    );
    assert!(changed.contains("removed_surface"));
    fs::write(&recipe, changed).unwrap();
    assert!(super::archive_sources(
        temporary.path(),
        relative,
        "workbench-libs-egl",
        Some(&profile)
    )
    .is_err());
}

#[test]
fn v3d_archive_admits_only_the_reviewed_device_tree_recipe() {
    let root = mesa26_source_root();
    let profile = TargetContext {
        cpu: Some("aarch64".to_owned()),
        platform: Some("raspi".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some(String::new()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    };
    let relative = Path::new("arch/arm-native/soc/broadcom/2708/hidd/v3d");
    let baseline = archive_sources(&root, relative, "linklibs-gallium_v3d", Some(&profile))
        .unwrap()
        .expect("reviewed Mesa 26 V3D archive");
    let compile = compile_contract(relative, "linklibs-gallium_v3d", Some(&profile))
        .unwrap()
        .expect("Mesa 26 V3D link-library compile contract");
    assert!(compile.defines.contains(&"AROS_MESA26_V3D=1".to_owned()));

    let x86_64 = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    };
    for inventory_target in [
        &x86_64,
        &crate::testing::target_context("arm", "raspi", "hard"),
    ] {
        let mut selected = inventory_target.clone();
        selected.mesa_version = profile.mesa_version.clone();
        let checked = archive_sources(&root, relative, "linklibs-gallium_v3d", Some(&selected))
            .unwrap()
            .unwrap();
        assert_eq!(checked.c, baseline.c);
        assert!(super::v3d_lane_is_absent(relative, Some(&selected)).unwrap());
        assert!(
            compile_contract(relative, "linklibs-gallium_v3d", Some(&selected))
                .unwrap()
                .is_none()
        );
    }
    assert!(
        compile_contract(relative, "linklibs-gallium_v3d", Some(&x86_64))
            .unwrap()
            .is_none()
    );

    let temporary = tempfile::tempdir().unwrap();
    for path in [
        "arch/arm-native/soc/broadcom/2708/hidd/v3d/mmakefile.src",
        "workbench/libs/mesa/mesa.cfg",
    ] {
        let destination = temporary.path().join(path);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(root.join(path), destination).unwrap();
    }
    let recipe = temporary
        .path()
        .join("arch/arm-native/soc/broadcom/2708/hidd/v3d/mmakefile.src");
    let original = fs::read_to_string(&recipe).unwrap();
    let original_digest = aros_common::sha256_bytes(original.as_bytes()).to_string();
    let old_pin = crate::fingerprints::fingerprint("mesa26-v3d-recipe").unwrap();
    let device_tree_pin =
        crate::fingerprints::fingerprint("mesa26-v3d-recipe-device-tree").unwrap();
    let marker = "V3D_HIDD_SOURCES := \\\n    v3d_init \\\n";
    assert_eq!(original.matches(marker).count(), 1);
    let device_tree_line = "    v3d_dt \\\n";
    let (alternate, alternate_pin) = if original_digest == old_pin {
        (
            original.replacen(marker, &format!("{marker}{device_tree_line}"), 1),
            device_tree_pin,
        )
    } else {
        assert_eq!(original_digest, device_tree_pin);
        assert_eq!(original.matches(device_tree_line).count(), 1);
        (original.replacen(device_tree_line, "", 1), old_pin)
    };
    assert_eq!(
        aros_common::sha256_bytes(alternate.as_bytes()).to_string(),
        alternate_pin
    );
    fs::write(&recipe, &alternate).unwrap();
    let admitted = archive_sources(
        temporary.path(),
        relative,
        "linklibs-gallium_v3d",
        Some(&profile),
    )
    .unwrap()
    .expect("reviewed upstream V3D recipe");
    assert_eq!(admitted.c, baseline.c, "Mesa archive must not change");

    fs::write(
        &recipe,
        format!("{alternate}\n# unreviewed V3D recipe drift\n"),
    )
    .unwrap();
    assert!(archive_sources(
        temporary.path(),
        relative,
        "linklibs-gallium_v3d",
        Some(&x86_64)
    )
    .is_err());
    let error = archive_sources(
        temporary.path(),
        relative,
        "linklibs-gallium_v3d",
        Some(&profile),
    )
    .unwrap_err();
    assert!(
        error.contains("unsupported upstream recipe drift"),
        "{error}"
    );
}

#[test]
fn changed_glapi_recipe_is_rejected_before_source_override() {
    let original = mesa26_source_root();
    let temporary = tempfile::tempdir().unwrap();
    for relative in [
        "workbench/libs/mesa/libglapi/mmakefile.src",
        "workbench/libs/mesa/mesa.cfg",
    ] {
        let output = temporary.path().join(relative);
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::copy(original.join(relative), &output).unwrap();
    }
    let profile = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    };
    let relative = Path::new(GLAPI_DIR);
    assert!(
        glapi_sources(temporary.path(), relative, GLAPI_MMAKE, Some(&profile))
            .unwrap()
            .is_some()
    );
    let recipe = temporary.path().join(GLAPI_DIR).join("mmakefile.src");
    let contents = fs::read_to_string(&recipe).unwrap();
    fs::write(
        &recipe,
        contents.replace("shared-glapi/core", "shared-glapi/other"),
    )
    .unwrap();
    let error = glapi_sources(temporary.path(), relative, GLAPI_MMAKE, Some(&profile)).unwrap_err();
    assert!(
        error.contains("unsupported upstream recipe drift"),
        "{error}"
    );
}

#[test]
fn mesa26_archives_use_only_reviewed_inventories() {
    let original = mesa26_source_root();
    let profile = TargetContext {
        cpu: Some("x86_64".to_owned()),
        platform: Some("pc".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some("i386".to_owned()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    };
    for (relative, mmake, c_count, cxx_count) in [
        (
            "workbench/libs/mesa/libcompiler",
            "mesa3d-linklib-compiler",
            279,
            51,
        ),
        ("workbench/libs/mesa/libmesa", "mesa3d-linklib-mesa", 217, 4),
        (
            "workbench/libs/mesa/libgalliumaux",
            "mesa3d-linklib-galliumauxiliary",
            145,
            0,
        ),
        (
            "workbench/libs/mesa/libmesautil",
            "mesa3d-linklib-mesautil",
            93,
            4,
        ),
    ] {
        let sources = archive_sources(&original, Path::new(relative), mmake, Some(&profile))
            .unwrap()
            .expect("closed Mesa 26 archive");
        assert_eq!(sources.c.len(), c_count, "{mmake}");
        assert_eq!(sources.cxx.len(), cxx_count, "{mmake}");
        assert!(sources.declared);
        assert!(sources.c.iter().all(|source| !source.contains("..")));
    }

    let temporary = tempfile::tempdir().unwrap();
    for relative in [
        "workbench/libs/mesa/mesa.cfg",
        "workbench/libs/mesa/libmesa/mmakefile.src",
    ] {
        let output = temporary.path().join(relative);
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::copy(original.join(relative), output).unwrap();
    }
    let manifest = temporary
        .path()
        .join("workbench/libs/mesa/libmesa/mesa-26.3.0.sources");
    let mut contents = super::super::embedded("workbench/libs/mesa/libmesa/mesa-26.3.0.sources")
        .unwrap()
        .to_owned();
    contents.push_str("\n# unreviewed inventory drift\n");
    fs::write(&manifest, contents).unwrap();
    let error = archive_sources(
        temporary.path(),
        Path::new("workbench/libs/mesa/libmesa"),
        "mesa3d-linklib-mesa",
        Some(&profile),
    )
    .unwrap_err();
    assert!(
        error.contains("unsupported upstream recipe drift"),
        "{error}"
    );
}

#[test]
fn galliumaux_admits_only_the_reviewed_llvmpipe_only_recipe() {
    const AGGREGATE: &str = "\
# mmake reads #MM out of the .src text, so the ifeq above cannot hide these.
# Route through $(AROS_TOOLCHAIN) instead: on gnu the -gnu spelling is never
# declared, and an undeclared metatarget is simply empty.
#MM- mesa3dgl-linklibs : mesa3d-linklib-galliumdrawllvm-$(AROS_TOOLCHAIN)
#MM- mesa3d-linklib-galliumdrawllvm-llvm : mesa3d-linklib-galliumdrawllvm
";
    const LLVMPIPE_ONLY: &str = "\
# Only llvmpipe links this, and hidd-llvmpipe names it directly. Keep it out of
# mesa3dgl-linklibs, so hardware gallium drivers do not wait for the target LLVM.
";
    let root = mesa26_source_root();
    let profile = TargetContext {
        cpu: Some("aarch64".to_owned()),
        platform: Some("raspi".to_owned()),
        toolchain: Some("llvm".to_owned()),
        cpu32: Some(String::new()),
        use_mmu: Some("1".to_owned()),
        float_abi: Some(String::new()),
        mesa_version: Some("26.3.0".to_owned()),
        ..TargetContext::default()
    };
    let relative = Path::new("workbench/libs/mesa/libgalliumaux");
    let targets = [
        "mesa3d-linklib-galliumauxiliary",
        "mesa3d-linklib-galliumdrawllvm",
        "mesa3d-linklib-galliumtess",
    ];
    let sources = |root: &Path, mmake: &str| {
        archive_sources(root, relative, mmake, Some(&profile))
            .unwrap()
            .expect("reviewed Mesa 26 galliumaux recipe")
    };
    let baseline = targets.map(|mmake| sources(&root, mmake));

    let temporary = tempfile::tempdir().unwrap();
    for path in [
        "workbench/libs/mesa/libgalliumaux/mmakefile.src",
        "workbench/libs/mesa/mesa.cfg",
    ] {
        let destination = temporary.path().join(path);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(root.join(path), destination).unwrap();
    }
    let recipe = temporary
        .path()
        .join("workbench/libs/mesa/libgalliumaux/mmakefile.src");
    let original = fs::read_to_string(&recipe).unwrap();
    let original_digest = aros_common::sha256_bytes(original.as_bytes()).to_string();
    let old_pin = crate::fingerprints::fingerprint("mesa26-galliumaux-recipe").unwrap();
    let llvmpipe_only_pin =
        crate::fingerprints::fingerprint("mesa26-galliumaux-recipe-llvmpipe-only").unwrap();
    let (alternate, alternate_pin) = if original_digest == old_pin {
        assert_eq!(original.matches(AGGREGATE).count(), 1);
        (
            original.replacen(AGGREGATE, LLVMPIPE_ONLY, 1),
            llvmpipe_only_pin,
        )
    } else {
        assert_eq!(original_digest, llvmpipe_only_pin);
        assert_eq!(original.matches(LLVMPIPE_ONLY).count(), 1);
        (original.replacen(LLVMPIPE_ONLY, AGGREGATE, 1), old_pin)
    };
    assert_eq!(
        aros_common::sha256_bytes(alternate.as_bytes()).to_string(),
        alternate_pin
    );
    fs::write(&recipe, &alternate).unwrap();
    for (mmake, expected) in targets.iter().zip(&baseline) {
        let admitted = sources(temporary.path(), mmake);
        assert_eq!(admitted.c, expected.c, "{mmake} sources must not change");
        assert_eq!(
            admitted.cxx, expected.cxx,
            "{mmake} sources must not change"
        );
    }

    fs::write(
        &recipe,
        format!("{alternate}\n# unreviewed galliumaux recipe drift\n"),
    )
    .unwrap();
    for mmake in targets {
        let error = archive_sources(temporary.path(), relative, mmake, Some(&profile)).unwrap_err();
        assert!(
            error.contains("unsupported upstream recipe drift"),
            "{mmake}: {error}"
        );
    }
}

#[test]
fn glapi_python_capability_rejects_current_source_fetch_and_profile_drift() {
    let root = root();
    let relative_dir = Path::new("workbench/libs/mesa/libglapi");
    let mut profile = target_context("x86_64", "pc", "");
    profile.mesa_version = Some("26.3.0".to_owned());
    let central_fetches = collect_mmakefile_fetches_with_context(
        &root.join("workbench/libs/mesa/mmakefile.src"),
        &root,
        &profile,
    )
    .unwrap();
    let parsed = parse_mmakefile_with_dirs_and_context_and_fetches(
        &root.join(relative_dir).join("mmakefile.src"),
        &root,
        &dirs(),
        &profile,
        &central_fetches,
    )
    .unwrap();
    assert_eq!(
        parse_glapi(
            &root,
            &dirs(),
            relative_dir,
            Some(&profile),
            &parsed.targets,
            &central_fetches
        )
        .unwrap()
        .unwrap()
        .owner,
        "mesa3d-linklib-glapi-generate"
    );
    let parse = |targets: &[crate::ast::TargetDefinition],
                 fetches: &[crate::fetch::FetchDecl],
                 profile: &TargetContext| {
        parse_glapi(
            &root,
            &dirs(),
            relative_dir,
            Some(profile),
            targets,
            fetches,
        )
        .unwrap_err()
    };

    let mut changed_targets = parsed.targets.clone();
    let glapi = changed_targets
        .iter_mut()
        .find(|target| target.mmake_name == "mesa3d-linklib-glapi")
        .unwrap();
    glapi.source_files.pop();
    assert!(parse(&changed_targets, &central_fetches, &profile)
        .contains("audited archive, flags or output"));

    let mut changed_fetches = central_fetches.clone();
    let mesa_fetch = changed_fetches
        .iter_mut()
        .find(|fetch| fetch.name == "mesa3d-fetch")
        .unwrap();
    mesa_fetch.patches = "mesa-26.3.0-unreviewed.diff:mesa-26.3.0:-p1".to_owned();
    assert!(parse(&parsed.targets, &changed_fetches, &profile)
        .contains("audited source/patch contract"));
    assert!(parse(&parsed.targets, &[], &profile).contains("one central mesa3d-fetch"));

    let mut changed_profile = profile;
    changed_profile.toolchain = Some("gnu".to_owned());
    assert!(parse(&parsed.targets, &central_fetches, &changed_profile)
        .contains("does not support target profile"));
}

#[test]
fn mesautil_python_capability_rejects_current_source_fetch_and_profile_drift() {
    let root = root();
    let relative_dir = Path::new("workbench/libs/mesa/libmesautil");
    let mut profile = target_context("x86_64", "pc", "");
    profile.mesa_version = Some("26.3.0".to_owned());
    let mut central_fetches = collect_mmakefile_fetches_with_context(
        &root.join("workbench/libs/mesa/mmakefile.src"),
        &root,
        &profile,
    )
    .unwrap();
    central_fetches.extend(
        collect_mmakefile_fetches_with_context(
            &root.join("workbench/libs/z/mmakefile.src"),
            &root,
            &profile,
        )
        .unwrap(),
    );
    // Make selects the new source layout by the absence of the old
    // inventory inside the already materialized utility directory.
    let ports = tempfile::tempdir().unwrap();
    let mut warm = dirs();
    fs::create_dir_all(ports.path().join("mesa/mesa-26.3.0/src/util")).unwrap();
    warm.set_materialized_path("AROS_PORTS_DIR", ports.path().to_owned());
    let warm_graph = parse_mmakefile_with_dirs_and_context_and_fetches(
        &root.join(relative_dir).join("mmakefile.src"),
        &root,
        &warm,
        &profile,
        &central_fetches,
    )
    .unwrap();
    for owner in ["mesa3d-linklib-mesautil", "mesa3d-linklib-mesadevutil"] {
        let declaration = warm_graph
            .targets
            .iter()
            .find(|item| item.mmake_name == owner)
            .unwrap();
        assert!(declaration
            .defines
            .iter()
            .any(|value| value == "HAVE_SC_PHYS_PAGES=1"));
        assert!(declaration
            .compile_options
            .iter()
            .any(|value| value
                == "$<$<COMPILE_LANGUAGE:C>:-Wno-error=implicit-function-declaration>"));
    }
    for token in [
        "$(MESA_COMPILEFLAGS)",
        "$(MESA_DEBUG)",
        "$(MESA_NOWARNFLAGS)",
    ] {
        assert!(
            !warm_graph.flags.skipped.iter().any(|v| v == token),
            "{token}"
        );
    }
    let mut missing_probe = warm_graph.targets.clone();
    let item = missing_probe
        .iter_mut()
        .find(|item| item.mmake_name == "mesa3d-linklib-mesadevutil")
        .unwrap();
    let probe = "AROS_PROBE:CXX:-Wno-format-truncation";
    assert!(item.compile_options.iter().any(|v| v == probe));
    item.compile_options.retain(|v| v != probe);
    assert!(parse_mesautil(
        &root,
        &warm,
        relative_dir,
        Some(&profile),
        &missing_probe,
        &central_fetches
    )
    .unwrap_err()
    .contains("differs from its audited"));
    let mut altered = warm_graph.targets;
    let item = altered
        .iter_mut()
        .find(|item| item.mmake_name == "mesa3d-linklib-mesadevutil")
        .unwrap();
    item.defines.retain(|value| value != "HAVE_SC_PHYS_PAGES=1");
    assert!(parse_mesautil(
        &root,
        &warm,
        relative_dir,
        Some(&profile),
        &altered,
        &central_fetches
    )
    .unwrap_err()
    .contains("differs from its audited"));
    let parsed = parse_mmakefile_with_dirs_and_context_and_fetches(
        &root.join(relative_dir).join("mmakefile.src"),
        &root,
        &dirs(),
        &profile,
        &central_fetches,
    )
    .unwrap();
    assert_eq!(
        parse_mesautil(
            &root,
            &dirs(),
            relative_dir,
            Some(&profile),
            &parsed.targets,
            &central_fetches
        )
        .unwrap()
        .unwrap()
        .owner,
        "mesa3d-linklib-mesautil-generated"
    );
    let parse = |targets: &[crate::ast::TargetDefinition],
                 fetches: &[crate::fetch::FetchDecl],
                 profile: &TargetContext| {
        parse_mesautil(
            &root,
            &dirs(),
            relative_dir,
            Some(profile),
            targets,
            fetches,
        )
        .unwrap_err()
    };

    let mut changed_targets = parsed.targets.clone();
    let mesautil = changed_targets
        .iter_mut()
        .find(|target| target.mmake_name == "mesa3d-linklib-mesautil")
        .unwrap();
    mesautil.source_files.pop();
    assert!(parse(&changed_targets, &central_fetches, &profile)
        .contains("audited source, flags or output"));

    let mut changed_targets = parsed.targets.clone();
    let mesadevutil = changed_targets
        .iter_mut()
        .find(|target| target.mmake_name == "mesa3d-linklib-mesadevutil")
        .unwrap();
    mesadevutil.defines.pop().expect("reviewed defines");
    assert!(parse(&changed_targets, &central_fetches, &profile)
        .contains("audited source, flags or output"));

    let mut changed_fetches = central_fetches.clone();
    let mesa_fetch = changed_fetches
        .iter_mut()
        .find(|fetch| fetch.name == "mesa3d-fetch")
        .unwrap();
    mesa_fetch.patches = "mesa-26.3.0-unreviewed.diff:mesa-26.3.0:-p1".to_owned();
    assert!(parse(&parsed.targets, &changed_fetches, &profile)
        .contains("audited source/patch contract"));
    assert!(parse(&parsed.targets, &[], &profile).contains("one central mesa3d-fetch"));

    let mut changed_profile = profile;
    changed_profile.toolchain = Some("gnu".to_owned());
    assert!(parse(&parsed.targets, &central_fetches, &changed_profile)
        .contains("does not support target profile"));
}
