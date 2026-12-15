//! Reviewed product data for libraries whose install manifests are not
//! available at source discovery time. Never forward arbitrary cache options.
use crate::capability::profile::LlvmAbi;
use crate::parser::TargetContext;
type Resolver = fn(Option<&TargetContext>) -> Result<Vec<String>, String>;
pub(super) enum Options {
    Literal(&'static [&'static str]),
    Profile {
        option_variable: &'static str,
        first: &'static str,
        block: &'static str,
        resolve: Resolver,
    },
}
pub(super) enum Patch {
    None,
    Local(&'static str),
}
pub(super) struct Library {
    pub directory: &'static str,
    pub owner: &'static str,
    pub link_name: &'static str,
    pub fetch: &'static str,
    pub port: &'static str,
    pub archive: &'static str,
    pub suffix: &'static str,
    pub origins: &'static [&'static str],
    pub patch: Patch,
    pub prefix: &'static str,
    pub build_suffix: &'static str,
    pub header_dir: &'static str,
    pub headers: &'static [&'static str],
    pub auxiliary: &'static [&'static str],
    pub arguments: &'static [(&'static str, &'static str)],
    pub options: Options,
}
pub(super) const LIBRARIES: &[Library] = &[
    Library {
        directory: "compiler/cunit",
        owner: "linklibs-yes-cunit",
        link_name: "cunit",
        fetch: "cunit-fetch",
        port: "cunit",
        archive: "cunit-3.5.5",
        suffix: "tar.bz2",
        origins: &[
            "cache://",
            "https://gitlab.com/cunity/cunit/-/archive/@VERSION@",
        ],
        patch: Patch::Local("-f,-p1"),
        prefix: "${AROS_BUILD_DIR}/SYS/Developer/SDK/Extras",
        build_suffix: "",
        header_dir: "CUnit",
        headers: &[
            "Automated.h",
            "AutomatedJUnitXml.h",
            "Basic.h",
            "CUAssert.h",
            "CUCurses.h",
            "CUError.h",
            "CUnit.h",
            "CUnitCI.h",
            "CUnitCITypes.h",
            "CUnit_intl.h",
            "Console.h",
            "MessageHandlers.h",
            "MyMem.h",
            "Simple.h",
            "TestDB.h",
            "TestFixture.h",
            "TestRun.h",
            "Util.h",
            "wxWidget.h",
        ],
        auxiliary: &[],
        arguments: &[],
        options: Options::Literal(&[
            "-DCUNIT_DISABLE_EXAMPLES=yes",
            "-DCMAKE_BUILD_TYPE=DEBUG",
            "-Wno-error=dev",
        ]),
    },
    Library {
        directory: "workbench/classes/datatypes/heic",
        owner: "datatypes-heic-linklibs-aom",
        link_name: "aom",
        fetch: "linklibs-aom-fetch",
        port: "libaom",
        archive: "libaom-3.15.3",
        suffix: "tar.gz",
        origins: &["https://storage.googleapis.com/aom-releases"],
        patch: Patch::None,
        prefix: "${AROS_BUILD_DIR}/SYS/Developer",
        build_suffix: "/aom",
        header_dir: "aom",
        headers: &[
            "aom.h",
            "aom_codec.h",
            "aom_decoder.h",
            "aom_frame_buffer.h",
            "aom_image.h",
            "aom_integer.h",
            "aomdx.h",
        ],
        auxiliary: &["lib/pkgconfig/aom.pc"],
        arguments: &[("package", "aom"), ("extraldflags", "$(LIBAOM_LDFLAGS)")],
        options: Options::Profile {
            option_variable: "$(LIBAOM_CMAKEOPTIONS)",
            first: "LIBAOM_CMAKEOPTIONS :=",
            block: AOM_DECLARED_CAPABILITY,
            resolve: aom_profile_options,
        },
    },
];
const AOM_DECLARED_CAPABILITY: &str = "\
LIBAOM_CMAKEOPTIONS := -DBUILD_SHARED_LIBS=OFF -DENABLE_NASM=ON -DENABLE_APPS=OFF -DENABLE_EXAMPLES=OFF -DENABLE_TESTS=OFF -DENABLE_TOOLS=OFF -DCONFIG_AV1_ENCODER=0 -DCONFIG_AV1_DECODER=1 -DCONFIG_MULTITHREAD=0\n\
ifneq (,$(findstring x86_64,$(AROS_TARGET_CPU)))\n\
ifeq ($(NASM),)\n\
LIBAOM_TARGET_CPU=generic\n\
endif\n\
else\n\
ifneq (,$(findstring i386,$(AROS_TARGET_CPU)))\n\
ifeq ($(NASM),)\n\
LIBAOM_TARGET_CPU=generic\n\
endif\n\
endif\n\
endif\n\
ifeq ($(LIBAOM_TARGET_CPU),)\n\
LIBAOM_CMAKEOPTIONS += -DAOM_TARGET_CPU=$(AROS_TARGET_CPU)\n\
else\n\
LIBAOM_CMAKEOPTIONS += -DAOM_TARGET_CPU=$(LIBAOM_TARGET_CPU)\n\
endif\n\
ifneq (,$(findstring arm,$(AROS_TARGET_CPU)))\n\
AOM_NOCPUDETECT=yes\n\
LIBAOM_CMAKEOPTIONS += -DENABLE_NEON=0\n\
endif\n\
ifneq (,$(findstring riscv64,$(AROS_TARGET_CPU)))\n\
AOM_NOCPUDETECT=yes\n\
else\n\
ifneq (,$(findstring riscv,$(AROS_TARGET_CPU)))\n\
LIBAOM_CMAKEOPTIONS += -DENABLE_RVV=0\n\
AOM_NOCPUDETECT=yes\n\
endif\n\
endif\n\
ifneq (,$(findstring ppc,$(AROS_TARGET_CPU)))\n\
AOM_NOCPUDETECT=yes\n\
endif\n\
ifeq ($(AOM_NOCPUDETECT),yes)\n\
LIBAOM_CMAKEOPTIONS += -DCONFIG_RUNTIME_CPU_DETECT=0\n\
endif\n\
LIBAOM_LDFLAGS+=$(TARGET_CXX_LDFLAGS)\n\
ifneq ($(TARGET_CXX_LIBS),)\n\
LIBAOM_LDFLAGS+=-Wl,--start-group $(TARGET_CXX_LIBS) -Wl,--end-group\n\
endif";

pub const AOM_COMMON_OPTIONS: &[&str] = &[
    "-DBUILD_SHARED_LIBS=OFF",
    "-DENABLE_NASM=ON",
    "-DENABLE_APPS=OFF",
    "-DENABLE_EXAMPLES=OFF",
    "-DENABLE_TESTS=OFF",
    "-DENABLE_TOOLS=OFF",
    "-DCONFIG_AV1_ENCODER=0",
    "-DCONFIG_AV1_DECODER=1",
    "-DCONFIG_MULTITHREAD=0",
    // config/make-cmake.tmpl supplies this legacy default outside
    // LIBAOM_CMAKEOPTIONS. Make it explicit in the standalone capability.
    "-DCMAKE_BUILD_TYPE=Release",
];

fn aom_profile_options(target: Option<&TargetContext>) -> std::result::Result<Vec<String>, String> {
    let Some(target) = target else {
        return Err("AOM capability requires a concrete target profile".to_owned());
    };
    let specific: &[&str] = match LlvmAbi::require(target, "AOM capability")? {
        LlvmAbi::ArmHard => &[
            "-DAOM_TARGET_CPU=arm",
            "-DENABLE_NEON=0",
            "-DCONFIG_RUNTIME_CPU_DETECT=0",
        ],
        LlvmAbi::Pc | LlvmAbi::Aarch64 => &["-DAOM_TARGET_CPU=generic"],
        LlvmAbi::Riscv64 => &["-DAOM_TARGET_CPU=riscv64", "-DCONFIG_RUNTIME_CPU_DETECT=0"],
    };
    Ok(AOM_COMMON_OPTIONS
        .iter()
        .chain(specific)
        .map(|option| (*option).to_owned())
        .collect())
}
