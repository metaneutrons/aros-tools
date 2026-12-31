mod common;

use aros_common::read_source;

fn assignment(source: &str, variable: &str) -> String {
    let joined = source.replace("\\\n", " ");
    let values: Vec<_> = joined
        .lines()
        .filter_map(|line| {
            let (name, value) = line.split_once(":=")?;
            (name.trim() == variable).then(|| value.trim().to_owned())
        })
        .collect();
    assert_eq!(values.len(), 1, "expected one {variable} assignment");
    values.into_iter().next().unwrap()
}

/// A driver either uses the type information of the target LLVM or carries
/// placeholders for it. Both together define the symbols twice, neither leaves
/// them undefined.
#[test]
fn target_llvm_and_its_drivers_agree_on_rtti() {
    let root = common::source_root();
    let llvm = read_source(&root.join("workbench/libs/llvm/mmakefile.src")).unwrap();
    let target = assignment(&llvm, "LLVM_TARGET_CMAKEOPTIONS");
    let rtti = target
        .split_whitespace()
        .any(|flag| flag == "-DLLVM_ENABLE_RTTI=ON");
    for driver in ["llvmpipe", "lavapipe"] {
        let hidd = root.join("workbench/hidds").join(driver);
        let recipe = read_source(&hidd.join("mmakefile.src")).unwrap();
        let placeholder = format!("{driver}_llvm_rtti");
        assert_eq!(
            hidd.join(format!("{placeholder}.c")).exists(),
            !rtti,
            "{driver}"
        );
        assert_eq!(recipe.contains(&placeholder), !rtti, "{driver}");
        let link_flags = assignment(&recipe, "USER_LDFLAGS");
        assert!(link_flags.contains("-Wl,--start-group"));
        assert!(link_flags.contains("-lgalliumvm"));
        assert!(link_flags.contains("$(LLVM_LIBS)"));
        assert!(recipe.contains("USER_LDFLAGS += -Wl,--end-group"));
    }
    for other in [
        "LLVM_COMMON_CMAKEOPTIONS",
        "LLVM_TBLGEN_CMAKEOPTIONS",
        "LLVM_TOOLS_CMAKEOPTIONS",
    ] {
        assert!(
            !assignment(&llvm, other).contains("LLVM_ENABLE_RTTI"),
            "Target LLVM RTTI policy must not leak into {other}"
        );
    }
}
