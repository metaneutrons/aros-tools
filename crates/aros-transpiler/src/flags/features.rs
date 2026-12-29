//! Optional compiler capabilities. The names come from compiler.cfg.in;
//! the candidate order and fallback spellings come from features.in.
//! Never infer switches from unknown variable names or forward their contents.
const FEATURES: &[(&str, &str)] = &[
    ("CFLAGS_FREESTANDING", "-ffreestanding"),
    ("CFLAGS_FUNCTION_SECTIONS", "-ffunction-sections"),
    ("CFLAGS_MERGE_CONSTANTS", "-fmerge-constants"),
    (
        "CFLAGS_NO_ASYNCHRONOUS_UNWIND_TABLES",
        "-fno-asynchronous-unwind-tables",
    ),
    ("CFLAGS_NO_BUILTIN_FLOOR", "-fno-builtin-floor"),
    ("CFLAGS_NO_BUILTIN_VSNPRINTF", "-fno-builtin-vsnprintf"),
    (
        "CFLAGS_NO_DELETE_NULL_POINTER_CHECKS",
        "-fno-delete-null-pointer-checks",
    ),
    ("CFLAGS_NO_EXCEPTIONS", "-fno-exceptions"),
    (
        "CFLAGS_NO_INLINE_SMALL_FUNCTIONS",
        "-fno-inline-small-functions",
    ),
    ("CFLAGS_NO_MATH_ERRNO", "-fno-math-errno"),
    ("CFLAGS_NO_RED_ZONE", "-mno-red-zone"),
    ("CFLAGS_NO_TRAPPING_MATH", "-fno-trapping-math"),
    (
        "CFLAGS_NO_TREE_LOOP_DISTRIBUTE_PATTERNS",
        "-fno-tree-loop-distribute-patterns",
    ),
    ("CFLAGS_NO_UNWIND_TABLES", "-fno-unwind-tables"),
    ("CFLAGS_NO_VECTORIZE", "-fno-vectorize,-fno-tree-vectorize"),
    ("CFLAGS_OMIT_FP", "-fomit-frame-pointer"),
    ("CFLAGS_STRICT_ALIGN", "-mstrict-align"),
    ("CFLAGS_VISIBILITY_HIDDEN", "-fvisibility=hidden"),
    ("CXXFLAGS_LIFETIME_DSE1", "-flifetime-dse=1"),
    (
        "NOERROR_INCOMPAT_POINTER_TYPES",
        "-Wno-error=incompatible-pointer-types",
    ),
    ("NOERROR_INT_CONVERSION", "-Wno-error=int-conversion"),
    ("NOWARN_ARRAY_BOUNDS", "-Wno-array-bounds"),
    ("NOWARN_ATTRIBUTES", "-Wno-attributes"),
    ("NOWARN_COMMENT", "-Wno-comment"),
    (
        "NOWARN_DEPRECATED_DECLARATIONS",
        "-Wno-deprecated-declarations",
    ),
    ("NOWARN_ERROR", "-Wno-error"),
    ("NOWARN_FORMAT", "-Wno-format"),
    ("NOWARN_FORMAT_TRUNCATION", "-Wno-format-truncation"),
    ("NOWARN_FRAME_ADDRESS", "-Wno-frame-address"),
    (
        "NOWARN_IMPLICIT_FUNCTION_DECL",
        "-Wno-implicit-function-declaration",
    ),
    (
        "NOWARN_MAYBE_UNINITIALIZED",
        "-Wno-maybe-uninitialized,-Wno-uninitialized",
    ),
    (
        "NOWARN_MISLEADING_INDENTATION",
        "-Wno-misleading-indentation",
    ),
    ("NOWARN_MISSING_BRACES", "-Wno-missing-braces"),
    (
        "NOWARN_MISSING_FIELD_INITIALIZERS",
        "-Wno-missing-field-initializers",
    ),
    ("NOWARN_NONNULL_COMPARE", "-Wno-nonnull-compare"),
    ("NOWARN_OLD_STYLE_DEFINITION", "-Wno-old-style-definition"),
    ("NOWARN_PARENTHESES", "-Wno-parentheses"),
    ("NOWARN_POINTER_SIGN", "-Wno-pointer-sign"),
    ("NOWARN_REGISTER", "-Wno-register"),
    ("NOWARN_RETURN_TYPE", "-Wno-return-type"),
    ("NOWARN_SHIFT_OVERFLOW", "-Wno-shift-overflow"),
    ("NOWARN_STRICT_ALIASING", "-Wno-strict-aliasing"),
    ("NOWARN_STRINGOP_OVERFLOW", "-Wno-stringop-overflow"),
    ("NOWARN_SWITCH", "-Wno-switch"),
    ("NOWARN_UNINITIALIZED", "-Wno-uninitialized"),
    ("NOWARN_UNUSED", "-Wno-unused"),
    (
        "NOWARN_UNUSED_BUT_SET_VARIABLE",
        "-Wno-unused-but-set-variable",
    ),
    ("NOWARN_UNUSED_CONST_VARIABLE", "-Wno-unused-const-variable"),
    ("NOWARN_UNUSED_FUNCTION", "-Wno-unused-function"),
    ("NOWARN_UNUSED_PARAMETER", "-Wno-unused-parameter"),
    ("NOWARN_UNUSED_VALUE", "-Wno-unused-value"),
    ("NOWARN_UNUSED_VARIABLE", "-Wno-unused-variable"),
    ("NOWARN_VOLATILE_REGISTER_VAR", "-Wno-volatile-register-var"),
];

pub(super) fn candidates(name: &str) -> Option<&'static str> {
    FEATURES
        .binary_search_by_key(&name, |(key, _)| *key)
        .ok()
        .map(|i| FEATURES[i].1)
}

pub(super) fn option(name: &str, language: &str) -> Option<String> {
    let choices = candidates(name)?;
    if name.starts_with("CXXFLAGS_") && language != "CXX" {
        return None;
    }
    Some(format!("AROS_PROBE:{language}:{choices}"))
}

#[test]
fn compiler_candidates_match_the_native_configuration() {
    let root = crate::testing::root().join("config");
    let cfg = std::fs::read_to_string(root.join("compiler.cfg.in")).unwrap();
    let features = std::fs::read_to_string(root.join("features.in")).unwrap();
    for &(key, values) in FEATURES {
        assert_eq!(candidates(key), Some(values));
        let binding = cfg
            .lines()
            .find_map(|line| {
                let (lhs, rhs) = line.split_once(":=")?;
                (lhs.trim() == key).then(|| rhs.trim().trim_matches('@'))
            })
            .unwrap();
        let assignment = match key {
            "CFLAGS_NO_VECTORIZE" => {
                assert!(
                    features.contains(&format!("for flag in {}; do", values.replace(',', " ")))
                );
                format!("{binding}=$flag")
            }
            "NOWARN_MAYBE_UNINITIALIZED" => {
                assert!(features.contains(&format!("{binding}=$aros_nowarnflags_uninitialized")));
                assert_eq!(
                    values.split_once(',').unwrap().1,
                    candidates("NOWARN_UNINITIALIZED").unwrap()
                );
                format!("{binding}={}", values.split_once(',').unwrap().0)
            }
            _ => format!("{binding}={values}"),
        };
        assert!(
            features
                .lines()
                .any(|l| l.trim() == assignment || l.contains(&format!("[{assignment};"))),
            "{key}: {assignment}"
        );
    }
}
