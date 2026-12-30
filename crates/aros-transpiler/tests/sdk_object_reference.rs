//! Independent GNU Make reference for SDK implicit lane selection.

use aros_transpiler::{TargetContext, dirs::DirVars, parse_mmakefile_with_dirs_and_context};
use std::{fs, process::Command};

#[path = "common/gnu_make.rs"]
mod gnu_make;
use gnu_make::{gnu_make, gnu_make_version};

#[test]
fn sdk_output_lane_ignores_unrequested_mixed_prerequisite() {
    let root = tempfile::tempdir().expect("private SDK object fixture");
    let root = root.path();
    let local = root.join("local");
    fs::create_dir_all(root.join("config")).expect("create fixture config directory");
    fs::create_dir_all(&local).expect("create fixture source directory");
    fs::write(
        root.join("config/make.cfg.in"),
        "AROS_LIB := ${AROS_BUILD_DIR}/SYS/Developer/lib\n",
    )
    .expect("write directory configuration");
    fs::write(local.join("foo.c"), "int sdk_lane_fixture;\n").expect("write the local source");

    let source_makefile = concat!(
        "$(AROS_LIB)/%.o : $(GENDIR)/$(CURDIR)/%.o\n",
        "\t@$(CP) $< $@\n",
        "%rule_compile basename=% targetdir=$(GENDIR)/$(CURDIR)\n",
        "$(AROS_LIB)/%.o : $(GENDIR)/$(CURDIR)/alt/%.o\n",
        "\t@$(CP) $< $@\n",
        "%rule_compile basename=% targetdir=$(GENDIR)/$(CURDIR)/alt\n",
        "requested: $(AROS_LIB)/foo.o\n",
        "unrequested: $(GENDIR)/$(CURDIR)/alt/foo.o unrelated.h\n",
    );
    let source_path = local.join("mmakefile.src");
    fs::write(&source_path, source_makefile).expect("write source-derived Make fixture");

    let dirs = DirVars::load(root);
    let parsed =
        parse_mmakefile_with_dirs_and_context(&source_path, root, &dirs, &TargetContext::default())
            .expect("parse source-derived SDK object rules");
    let requested = parsed
        .sdk_object_groups
        .iter()
        .find(|group| group.owner == "requested")
        .expect("retain the finite requested group");
    assert_eq!(requested.objects.len(), 1);
    assert!(parsed.native_graph_errors.iter().any(|diagnostic| {
        diagnostic
            .context
            .as_ref()
            .and_then(|context| context.target.as_deref())
            == Some("unrequested")
            && diagnostic.message.contains("unsupported prerequisite")
    }));

    let lib = root.join("build/SYS/Developer/lib");
    let plain_gen = root.join("build/gen/local");
    fs::create_dir_all(&lib).expect("create fixture Developer library directory");
    fs::create_dir_all(plain_gen.join("alt")).expect("create fixture generated lane directories");

    // These are the two pattern rule pairs after expanding the source's
    // $(AROS_LIB), $(GENDIR), and $(CURDIR) references for this fixture.
    let reference_makefile = format!(
        "AROS_LIB := {}\nLOCAL_GEN := {}\n\
         $(AROS_LIB)/%.o : $(LOCAL_GEN)/%.o\n\
         \t@printf plain-stage > $@ && printf %s $< > $@.source\n\
         $(AROS_LIB)/%.o : $(LOCAL_GEN)/alt/%.o\n\
         \t@printf alt-stage > $@ && printf %s $< > $@.source\n\
         $(LOCAL_GEN)/%.o : %.c\n\
         \t@printf plain-compile > $@\n\
         $(LOCAL_GEN)/alt/%.o : %.c\n\
         \t@printf alt-compile > $@\n\
         requested: $(AROS_LIB)/foo.o\n\
         unrequested: $(LOCAL_GEN)/alt/foo.o unrelated.h\n",
        lib.display(),
        plain_gen.display()
    );
    let makefile = root.join("GNUmakefile");
    fs::write(&makefile, reference_makefile).expect("write hand-expanded GNU Make reference");
    let output = Command::new(gnu_make())
        .args(["-rR", "-f"])
        .arg(&makefile)
        .arg("requested")
        .current_dir(&local)
        .output()
        .expect("run clean GNU Make reference");
    assert!(
        output.status.success(),
        "GNU Make failed: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let selected = requested.objects[0]
        .intermediate
        .split_once("/gen/")
        .unwrap()
        .1;
    let actual = fs::read_to_string(lib.join("foo.o")).unwrap();
    let lane = match actual.as_str() {
        "plain-stage" => "local/foo.o",
        "alt-stage" => "local/alt/foo.o",
        _ => panic!("unexpected Make output {actual}"),
    };
    // The alternative lane exists only because `unrequested` names its object.
    // GNU Make 4.4 no longer lets that decide; older releases still do. The
    // transpiler follows 4.4 on every host.
    assert_eq!(selected, "local/foo.o");
    let expected = if gnu_make_version() >= (4, 4) {
        selected
    } else {
        "local/alt/foo.o"
    };
    assert_eq!(lane, expected);
    assert_eq!(
        fs::read_to_string(lib.join("foo.o.source")).unwrap(),
        root.join("build/gen").join(lane).to_string_lossy()
    );
}
