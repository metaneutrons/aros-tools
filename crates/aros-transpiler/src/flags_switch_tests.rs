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
