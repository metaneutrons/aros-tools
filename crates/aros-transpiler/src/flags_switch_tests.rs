use super::collect_flags;

#[test]
fn no_builtin_survives_nested_target_flags() {
    let flags = collect_flags("COMMON := $(CFLAGS_NO_BUILTIN)\nUSER_CFLAGS := $(COMMON)\n");
    assert_eq!(flags.compile_options, ["-fno-builtin"]);
}

#[test]
fn public_assignment_semantics() {
    for (input, expected) in [
        ("USER_CPPFLAGS ?= -DDEFAULT", "DEFAULT"),
        ("USER_CPPFLAGS ::= -DASSIGNED", "ASSIGNED"),
        ("USER_CPPFLAGS = -DVALUE=a+=b", "VALUE=a+=b"),
        ("USER_CPPFLAGS = -DVALUE=a:=b", "VALUE=a:=b"),
        ("V = -DA\nUSER_CPPFLAGS := $(V)\nV = -DB", "A"),
        ("USER_CPPFLAGS = $(V)\nV = -DB", "B"),
    ] {
        assert_eq!(collect_flags(input).defines, [expected], "{input}");
    }
    assert!(
        collect_flags("USER_CPPFLAGS :=\nUSER_CPPFLAGS ?= -DNO")
            .defines
            .is_empty()
    );
}

#[test]
fn explicit_compile_switches_do_not_enable_unverified_aliases() {
    let flags = collect_flags(
        "USER_CFLAGS := -ffreestanding -fno-builtin -fno-common -Os -g3 -funknown-mode\n",
    );
    assert_eq!(
        flags.compile_options,
        [
            "-ffreestanding",
            "-fno-builtin",
            "-fno-common",
            "-Os",
            "-g3"
        ]
    );
    assert_eq!(flags.skipped, ["-funknown-mode"]);
}

#[test]
fn a_definition_may_hold_a_constant_a_recipe_formats() {
    let flags = |command: &str| {
        super::collect_flags(&format!(
            "VERSION := 26.3.0\nID := $(shell {command})\nUSER_CPPFLAGS := -DID=\\\"$(ID)\\\"\n"
        ))
    };
    let constant = flags("printf 'radv %s' \"$(VERSION)\" | od -An -tx1 | tr -d ' \\n'");
    assert!(constant.skipped.is_empty(), "{:?}", constant.skipped);
    assert!(
        format!("{constant:?}").contains("726164762032362e332e30"),
        "{constant:?}"
    );
    assert_eq!(flags("git describe").skipped.len(), 1);
}
