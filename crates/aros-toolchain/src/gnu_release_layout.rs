//! Relocatable install layout for native GNU compiler candidates.
//!
//! Upstream's `tools/crosstools/gnu` configures Binutils and GCC with the
//! physical `--with-aros-toolchain-install` directory as their prefix and the
//! build's `AROS/Developer` tree as their default sysroot. Every installed
//! driver, linker, `mkheaders.conf`, fixed header and target archive then
//! records a build path, which the package gate (AX0601) rejects and which
//! also makes two otherwise equal builds differ.
//!
//! The engine owns the fix without changing the upstream source. It passes
//! MetaMake variables on the `crosstools` command line, which override the
//! recipe's own assignments:
//!
//! - Binutils and GCC configure in the neutral namespace `/aros-toolchain`
//!   with a relocatable default sysroot (`--with-sysroot=yes`). Both find
//!   their files relative to their own location, so the flat installed
//!   layout works wherever the package is unpacked.
//! - Their installs stage into the candidate through `DESTDIR`: the
//!   candidate is reached as `<destdir>/aros-toolchain`, a symbolic link in
//!   the private work root.
//! - Target libraries receive the producer prefix maps through
//!   `CFLAGS_FOR_TARGET`/`CXXFLAGS_FOR_TARGET`. GCC's top-level configure
//!   sees the build sysroot as a preset `with_build_sysroot` shell variable
//!   and turns it into `SYSROOT_CFLAGS_FOR_TARGET`, which is part of the
//!   target compiler command itself, so configure probes that omit `CFLAGS`
//!   see it too. None of this is a configure argument, so GCC's recorded
//!   configuration (`gcc -v`, `configargs.h`) holds only neutral values.
//! - Fixincludes still reads the real build SDK, as it did through
//!   upstream's default sysroot. GCC's `gcc/configure` takes it from the
//!   `with_build_sysroot` shell variable, which the compiler make exports to
//!   that sub-configure. A `--with-build-sysroot` argument would be recorded
//!   in the driver, and a `BUILD_SYSTEM_HEADER_DIR` make variable does not
//!   reach `gcc/`: GCC's makefiles clear `MAKEOVERRIDES`.
//!
//! - GCC's recorded configuration names its configure script as
//!   `/aros-source/gcc/configure`, and its host programs get the producer
//!   prefix maps through the host flags upstream already defines.
//! - Binutils and GCC link the private static zstd of [`crate::gnu_zstd`],
//!   never the host's shared library. Binutils receives it through
//!   `ZSTD_CFLAGS`/`ZSTD_LIBS`, GCC's `gcc/configure` through a preset
//!   `with_zstd` shell variable, so no build path is recorded.
//!
//! - GCC embeds an `executable_checksum` in `cc1` and `cc1plus`, which
//!   `genchecksum` computes over the object files and the file
//!   `gcc/checksum-options`. GCC writes that file from its link command,
//!   which names the work root, so builds in different directories differ.
//!   The rule has no prerequisites: the engine seeds the file with a fixed
//!   text before the build, and GCC keeps it. The object files still enter
//!   the checksum; the link flags are fixed by the producer recipe.
//!
//! After the build, [`finalize_candidate`] removes the GMP, MPFR, MPC and
//! ISL build dependencies (GCC links them statically) and GCC's Libtool
//! archives under `libexec`, and maps the build SDK
//! that fixincludes records (each fixed header's comment and
//! `mkheaders.conf`) to `/aros-sdk`.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::gnu_zstd::{PrivateZstd, ZstdBuild};
use crate::metamake_fetch::SourceUseLedger;
use crate::producer_environment::ProducerEnvironment;
use crate::source_lock::{CompilerFamily, SourceLock};
use crate::ContractError;

/// Neutral configure prefix of every GNU release candidate.
pub const NEUTRAL_PREFIX: &str = "/aros-toolchain";
/// Neutral name of the build SDK (`AROS/Developer`) in recorded paths.
const NEUTRAL_SDK: &str = "/aros-sdk";
/// Neutral name of the SDK include directory in fixed-header comments.
const NEUTRAL_SDK_INCLUDE: &str = "/aros-sdk/include";
const MKHEADERS_SYSTEM_HEADER_DIR: &str = "SYSTEM_HEADER_DIR=\"";
const MAX_MKHEADERS_CONF_BYTES: u64 = 64 * 1024;
const DESTDIR_LEAF: &str = "gnu-release-destdir";
/// Private build dependencies below the work root, outside the candidate.
const BUILDDEPS_LEAF: &str = "gnu-builddeps";
/// Neutral path of GCC's configure script in the recorded configuration.
const NEUTRAL_GCC_CONFIGURE: &str = "/aros-source/gcc/configure";
const FIXINCLUDES_MARKER: &str = "It has been auto-edited by fixincludes from:";
/// End of `e_type` in an ELF header; the longest prefix read per file.
const ELF_TYPE_END: usize = 18;
const MAX_FIXED_HEADER_BYTES: u64 = 16 * 1024 * 1024;
/// GCC's package directory below the host gen directory (`HOSTGENDIR`).
const GCC_PACKAGE_DIR: &str = "tools/crosstools/gnu/gcc/gcc";
/// Neutral content of `gcc/checksum-options`; see the module documentation.
const NEUTRAL_CHECKSUM_OPTIONS: &str =
    "aros-tools neutral checksum options: link flags are fixed by the producer recipe\n";

/// Build-only GNU dependencies that `tools/crosstools/gnu` installs into the
/// candidate prefix. GCC links them statically (`--disable-shared`), so the
/// compiler package does not need them.
const BUILD_DEPENDENCY_FILES: &[&str] = &[
    "include/gmp.h",
    "include/mpfr.h",
    "include/mpf2mpfr.h",
    "include/mpc.h",
    "lib/libgmp.a",
    "lib/libgmp.la",
    "lib/libmpfr.a",
    "lib/libmpfr.la",
    "lib/libmpc.a",
    "lib/libmpc.la",
    "lib/libisl.a",
    "lib/libisl.la",
    "lib/pkgconfig/gmp.pc",
    "lib/pkgconfig/mpfr.pc",
    "lib/pkgconfig/mpc.pc",
    "lib/pkgconfig/isl.pc",
    "share/info/gmp.info",
    "share/info/gmp.info-1",
    "share/info/gmp.info-2",
    "share/info/mpfr.info",
    "share/info/mpc.info",
];
const BUILD_DEPENDENCY_DIRECTORIES: &[&str] = &["include/isl", "share/doc/mpfr"];
/// Directories that may be left empty once the dependencies are gone.
const PRUNE_IF_EMPTY: &[&str] = &["lib/pkgconfig", "include", "share/doc"];

/// The staged relocatable layout of one GNU candidate.
#[derive(Debug, Clone)]
pub struct GnuReleaseLayout {
    zstd: PrivateZstd,
    destdir: PathBuf,
    install_dir: PathBuf,
    candidate: PathBuf,
}

impl GnuReleaseLayout {
    /// The layout of a GNU build; other families keep upstream's layout.
    ///
    /// # Errors
    ///
    /// See [`Self::create`].
    pub fn select(
        family: CompilerFamily,
        work_root: &Path,
        candidate: &Path,
    ) -> Result<Option<Self>, ContractError> {
        if family == CompilerFamily::Gnu {
            Self::create(work_root, candidate).map(Some)
        } else {
            Ok(None)
        }
    }

    /// Host flags for the AROS configure, which binds them into
    /// `HOST_*FLAGS`. Host tools see the candidate through the GMP, MPFR,
    /// MPC and ISL include paths, so its maps follow the producer's.
    pub fn apply_to_configure(&self, configure: &mut Command, producer_maps: &str) {
        let maps = self.all_prefix_maps(producer_maps);
        configure.env("CFLAGS", &maps).env("CXXFLAGS", &maps);
    }

    /// Extract the locked zstd source and return its static-library build;
    /// see [`PrivateZstd::prepare`].
    ///
    /// # Errors
    ///
    /// Fails when the locked zstd source is missing, changed or unsafe.
    pub fn prepare_zstd(
        &self,
        lock: &SourceLock,
        cache_root: &Path,
        ledger: &SourceUseLedger,
        build: ZstdBuild<'_>,
    ) -> Result<Command, ContractError> {
        let prefix_maps = self.all_prefix_maps(build.environment.prefix_maps());
        self.zstd
            .prepare(lock, cache_root, ledger, build, &prefix_maps)
    }

    /// Install the built zstd, seed GCC's `checksum-options` in the
    /// configured `build` tree and add the layout variables to the
    /// `crosstools` make.
    ///
    /// # Errors
    ///
    /// Fails when the private zstd build is incomplete or the GCC checksum
    /// options cannot be seeded.
    pub fn apply_to_compiler(
        &self,
        compiler: &mut Command,
        build: &Path,
        producer_maps: &str,
    ) -> Result<(), ContractError> {
        self.zstd.install()?;
        seed_checksum_options(build)?;
        compiler.args(self.make_arguments(&self.all_prefix_maps(producer_maps)));
        // Configure has already bound the host prefix maps in HOST_*FLAGS.
        // Importing CFLAGS/CXXFLAGS into make retains their export attribute:
        // source-owned target assignments then leak ISA flags into host tools.
        compiler.env_remove("CFLAGS").env_remove("CXXFLAGS");
        Ok(())
    }

    /// Finalize the candidate after the `crosstools` make; see
    /// [`finalize_candidate`]. Returns the `strip -S` command for the
    /// candidate's host programs and plugins (see [`host_binaries`]).
    ///
    /// # Errors
    ///
    /// Fails when the build SDK is ambiguous or finalization fails.
    pub fn finalize(
        &self,
        build: &Path,
        environment: &ProducerEnvironment,
    ) -> Result<Option<Command>, ContractError> {
        verify_checksum_options(build)?;
        finalize_candidate(&self.candidate, build_sdk_include(build)?.as_deref())?;
        let licenses = self.candidate.join("share/licenses/zstd");
        fs::create_dir_all(&licenses)
            .and_then(|()| fs::copy(self.zstd.license(), licenses.join("LICENSE")))
            .map_err(|_| ContractError::collector("cannot copy the zstd license"))?;
        let files = host_binaries(&self.candidate)?;
        Ok((!files.is_empty()).then(|| {
            let mut strip = Command::new("strip");
            environment.apply_to(&mut strip);
            strip.arg("-S").args(&files);
            strip
        }))
    }

    fn all_prefix_maps(&self, producer_maps: &str) -> String {
        format!("{} {}", producer_maps.trim(), self.candidate_prefix_maps())
    }

    /// Create `<work>/gnu-release-destdir/aros-toolchain` as a link to the
    /// fresh candidate prefix.
    ///
    /// # Errors
    ///
    /// Rejects relative or make-unsafe paths and refuses to reuse an
    /// existing destination.
    pub fn create(work_root: &Path, candidate: &Path) -> Result<Self, ContractError> {
        let layout = Self::describe(work_root, candidate)?;
        fs::create_dir(&layout.destdir).map_err(|_| {
            ContractError::state("cannot create the fresh GNU release staging directory")
        })?;
        symlink(&layout.candidate, &layout.install_dir).map_err(|_| {
            ContractError::state("cannot link the GNU release staging directory to the candidate")
        })?;
        Ok(layout)
    }

    pub fn describe(work_root: &Path, candidate: &Path) -> Result<Self, ContractError> {
        for (path, label) in [(work_root, "work root"), (candidate, "candidate prefix")] {
            if !path.is_absolute() || !make_safe_path(path) {
                return Err(ContractError::invalid(format!(
                    "GNU release {label} is not an absolute path usable in make arguments"
                )));
            }
        }
        let destdir = work_root.join(DESTDIR_LEAF);
        let install_dir = destdir.join(NEUTRAL_PREFIX.trim_start_matches('/'));
        Ok(Self {
            zstd: PrivateZstd::new(&work_root.join(BUILDDEPS_LEAF)),
            destdir,
            install_dir,
            candidate: candidate.to_owned(),
        })
    }

    /// Value for upstream's `--with-aros-toolchain-install`.
    pub fn install_dir(&self) -> &Path {
        &self.install_dir
    }

    /// The install directory of `layout`, or the candidate itself without one.
    pub fn install_dir_or<'a>(layout: Option<&'a Self>, candidate: &'a Path) -> &'a Path {
        layout.map_or(candidate, Self::install_dir)
    }

    /// Prefix maps that turn every spelling of the candidate into the
    /// neutral prefix. They must follow the producer's own maps: GCC applies
    /// the last matching map, and the destination link lies below the work
    /// root.
    pub fn candidate_prefix_maps(&self) -> String {
        [&self.candidate, &self.install_dir]
            .into_iter()
            .flat_map(|from| {
                let from = from.display();
                [
                    format!("-ffile-prefix-map={from}={NEUTRAL_PREFIX}"),
                    format!("-fdebug-prefix-map={from}={NEUTRAL_PREFIX}"),
                    format!("-fmacro-prefix-map={from}={NEUTRAL_PREFIX}"),
                ]
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// MetaMake variables for upstream's `crosstools` target.
    ///
    /// `target_prefix_maps` is the complete map sequence for target
    /// libraries. Values may reference MetaMake variables; make expands them
    /// where the recipe uses the overridden name.
    pub fn make_arguments(&self, target_prefix_maps: &str) -> Vec<String> {
        let destdir = self.destdir.display();
        let zstd = self.zstd.prefix().display();
        let maps = target_prefix_maps.trim();
        let target_flags = |selected: &str| {
            // GCC defaults *_FOR_TARGET to `-g -O2` for a cross compiler;
            // upstream replaces that default only with its target flags.
            format!("$(strip $(if $(strip $({selected})),$({selected}),-g -O2) {maps})")
        };
        // GCC records `$0` and its arguments as `TOPLEVEL_CONFIGURE_ARGUMENTS`
        // and hands that copy to `gcc/configure` for `gcc -v`. The make that
        // configures `gcc/` receives the same arguments behind a neutral
        // script path; the arguments used to configure stay unchanged.
        let recorded_arguments = format!(
            "'TOPLEVEL_CONFIGURE_ARGUMENTS={NEUTRAL_GCC_CONFIGURE} \
             $(strip $(crosstools-gcc--config_opts) $(GCC_EXTRA_OPTS))'"
        );
        let mut arguments = vec![
            format!("crosstools-binutils-prefix={NEUTRAL_PREFIX}"),
            format!("crosstools-gcc-prefix={NEUTRAL_PREFIX}"),
            // libiberty compares directory components including their
            // trailing separator. Without it, a flat `ld` looks for its
            // scripts outside the relocated package. Autoconf strips the
            // slash from `--bindir`, so it is set at make time.
            format!(
                "crosstools-binutils--make-env=-C $(crosstools-binutils--pkgdir) bindir={NEUTRAL_PREFIX}/ DESTDIR={destdir} \
                 ZSTD_CFLAGS=-I{zstd}/include 'ZSTD_LIBS=-L{zstd}/lib -lzstd'"
            ),
            format!(
                "crosstools-gcc--make-env=-C $(crosstools-gcc--pkgdir) DESTDIR={destdir} \
                 with_build_sysroot=$(AROS_DEVELOPER) with_zstd={zstd} {recorded_arguments}"
            ),
            // Make exports command-line variables to its recipes, so the
            // `gcc/` sub-configure sees the build sysroot and zstd as preset
            // shell variables without recording them as arguments.
            format!(
                "crosstools-gcc-make-env=with_build_sysroot=$(AROS_DEVELOPER) with_zstd={zstd} \
                 {recorded_arguments}"
            ),
            // Upstream builds GCC's host programs without the host flags that
            // carry the producer prefix maps; Binutils already receives them.
            "crosstools-gcc--HOST_CFLAGS=$(HOST_ISA_CFLAGS) $(HOST_CFLAGS)".to_owned(),
            "crosstools-gcc--HOST_CXXFLAGS=$(HOST_ISA_CFLAGS) $(HOST_CXXFLAGS)".to_owned(),
            format!("crosstools-gcc-install-env=DESTDIR={destdir}"),
            format!(
                "BINUTILS_EXTRA_OPTS=--target=$(AROS_TARGET_CPU)-aros --bindir={NEUTRAL_PREFIX} \
                 --libdir={NEUTRAL_PREFIX}/lib --with-sysroot=yes --with-zstd --disable-werror --disable-nls \
                 $(if $(filter yes,$(TARGET_LTO)),--enable-plugins --enable-lto) \
                 $(if $(filter-out no,$(BINUTILS_NOSEPCODE)),$(if $(filter i386 x86_64,$(AROS_TARGET_CPU)),--enable-separate-code=no))"
            ),
            // `--disable-plugins` (plural) is a different generic option; the
            // singular one keeps GCC's plugin development payload out.
            format!(
                "GCC_EXTRA_OPTS=$(filter-out --bindir=% --libdir=% --with-sysroot=% --with-isl=%,$(GCC_COMMON_OPTS)) \
                 --bindir={NEUTRAL_PREFIX} --libdir={NEUTRAL_PREFIX}/lib --with-sysroot=yes \
                 $(if $(filter yes,$(TARGET_LTO)),,--disable-plugin)"
            ),
            format!(
                "GCC_ENV=$(gcc_build_libatomic) with_build_sysroot=$(AROS_DEVELOPER) CFLAGS_FOR_TARGET=\"{}\" CXXFLAGS_FOR_TARGET=\"{}\"",
                target_flags("GCC_TARGET_CFLAGS"),
                target_flags("GCC_TARGET_CXXFLAGS"),
            ),
        ];
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            arguments.extend(linux_x86_host_library_options());
        }
        arguments
    }
}

// GMP guesses a CPU-specific assembly directory, and ISL probes the
// runner for optimization flags. Pin only these private host libraries.
// GMP's compiler probes require pre-C23 function declaration semantics.
fn linux_x86_host_library_options() -> [String; 2] {
    const FLAGS: &str = "CFLAGS='-std=gnu17 -O2 -march=x86-64 -mtune=generic'";
    const TRIPLE: &str = "x86_64-pc-linux-gnu";
    [
        format!("crosstools-gmp--config_opts=--prefix=$(crosstools-gmp--aros_prefix) --build={TRIPLE} --host={TRIPLE} {FLAGS}"),
        format!("crosstools-isl--config_opts=--prefix=$(crosstools-isl--aros_prefix) --without-gcc-arch {FLAGS}"),
    ]
}

/// The build's `AROS/Developer/include`, which fixincludes reads.
///
/// Upstream places it at `<build>/bin/<target>/AROS/Developer`. A build that
/// never reached the SDK headers has none; two candidates are ambiguous.
fn build_sdk_include(build: &Path) -> Result<Option<PathBuf>, ContractError> {
    let Ok(entries) = fs::read_dir(build.join("bin")) else {
        return Ok(None);
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|_| ContractError::state("cannot enumerate the native build tree"))?;
        let include = entry.path().join("AROS/Developer/include");
        if fs::symlink_metadata(&include).is_ok_and(|metadata| metadata.file_type().is_dir()) {
            found.push(include);
        }
    }
    match found.len() {
        0 => Ok(None),
        1 => Ok(found.pop()),
        _ => Err(ContractError::state(
            "native build tree holds more than one AROS SDK include directory",
        )),
    }
}

/// `gcc/checksum-options` in the configured native `build` tree.
///
/// AROS configure writes `<build>/bin/<host>/gen/host/config/host.cfg`;
/// GCC builds in the `crosstools` package directory below that host gen
/// directory. Exactly one host gen directory must exist.
fn checksum_options_path(build: &Path) -> Result<PathBuf, ContractError> {
    let entries = fs::read_dir(build.join("bin"))
        .map_err(|_| ContractError::state("native build tree has no configured host directory"))?;
    let mut found = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|_| ContractError::state("cannot enumerate the native build tree"))?;
        let host_gen = entry.path().join("gen/host");
        if fs::symlink_metadata(host_gen.join("config/host.cfg"))
            .is_ok_and(|metadata| metadata.file_type().is_file())
        {
            found.push(host_gen);
        }
    }
    match found.as_slice() {
        [host_gen] => Ok(host_gen.join(GCC_PACKAGE_DIR).join("checksum-options")),
        [] => Err(ContractError::state(
            "native build tree has no configured host directory",
        )),
        _ => Err(ContractError::state(
            "native build tree holds more than one configured host directory",
        )),
    }
}

/// Seed `gcc/checksum-options` with the neutral text before GCC is built.
///
/// # Errors
///
/// Fails when the host directory is ambiguous or the file already exists.
pub fn seed_checksum_options(build: &Path) -> Result<(), ContractError> {
    let path = checksum_options_path(build)?;
    let directory = path
        .parent()
        .ok_or_else(|| ContractError::state("GCC package directory has no parent"))?;
    fs::create_dir_all(directory)
        .map_err(|_| ContractError::state("cannot create the GCC package directory"))?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| ContractError::state("cannot seed a fresh GCC checksum-options file"))?;
    std::io::Write::write_all(&mut file, NEUTRAL_CHECKSUM_OPTIONS.as_bytes())
        .map_err(|_| ContractError::state("cannot write the GCC checksum-options file"))
}

/// Verify that GCC kept the seeded `checksum-options`.
///
/// # Errors
///
/// Fails when GCC rewrote or removed the file: its executable checksum
/// would then record the build directory.
pub fn verify_checksum_options(build: &Path) -> Result<(), ContractError> {
    let path = checksum_options_path(build)?;
    match fs::read(&path) {
        Ok(content) if content == NEUTRAL_CHECKSUM_OPTIONS.as_bytes() => Ok(()),
        _ => Err(ContractError::state(
            "GCC replaced the seeded checksum-options; cc1 would record the build directory",
        )),
    }
}

/// Make the staged candidate independent of the build tree.
///
/// # Errors
///
/// Fails when a dependency path is not a regular file or real directory, or
/// when a fixed header or `mkheaders.conf` cannot be rewritten. `sdk_include`
/// is the build SDK's `include` directory; without one, fixincludes had
/// nothing to read and nothing is rewritten.
pub fn finalize_candidate(prefix: &Path, sdk_include: Option<&Path>) -> Result<(), ContractError> {
    require_directory(prefix, "GNU candidate prefix")?;
    for relative in BUILD_DEPENDENCY_FILES {
        remove_file_if_present(&prefix.join(relative))?;
    }
    for relative in BUILD_DEPENDENCY_DIRECTORIES {
        remove_directory_if_present(&prefix.join(relative))?;
    }
    for relative in PRUNE_IF_EMPTY {
        let path = prefix.join(relative);
        if fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_dir())
            && fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_none())
        {
            fs::remove_dir(&path).map_err(|_| {
                ContractError::collector("cannot remove an empty GNU build-dependency directory")
            })?;
        }
    }
    remove_libexec_libtool_archives(prefix)?;
    sdk_include.map_or(Ok(()), |sdk_include| {
        neutralize_fixed_headers(prefix, sdk_include)
    })
}

/// GCC installs `liblto_plugin.la` next to the plugin. Its
/// `dependency_libs` names the staging directory, and nothing loads a plugin
/// through Libtool.
fn remove_libexec_libtool_archives(prefix: &Path) -> Result<(), ContractError> {
    let libexec = prefix.join("libexec/gcc");
    if fs::symlink_metadata(&libexec).is_err() {
        return Ok(());
    }
    for triple in read_directories(&libexec)? {
        for version in read_directories(&triple)? {
            for entry in fs::read_dir(&version)
                .map_err(|_| ContractError::collector("cannot read a GCC libexec directory"))?
            {
                let path = entry
                    .map_err(|_| {
                        ContractError::collector("cannot enumerate a GCC libexec directory")
                    })?
                    .path();
                if path.extension().is_some_and(|extension| extension == "la") {
                    remove_file_if_present(&path)?;
                }
            }
        }
    }
    Ok(())
}

/// Linked host programs and plugins in the candidate, in a stable order.
///
/// GCC and Binutils compile their host programs with `-g`. On Linux the debug
/// information stays in the executables and makes up most of the package. On
/// macOS the linker records every object file's build path in the
/// executable's debug map (`OSO` entries); prefix maps do not reach it. The
/// lifecycle removes both with `strip -S` from exactly these files. Target
/// archives and relocatable objects keep their debug information.
///
/// # Errors
///
/// Fails when the candidate cannot be read.
pub fn host_binaries(prefix: &Path) -> Result<Vec<PathBuf>, ContractError> {
    let mut found = Vec::new();
    collect_host_binaries(prefix, &mut found)?;
    found.sort();
    Ok(found)
}

fn collect_host_binaries(directory: &Path, found: &mut Vec<PathBuf>) -> Result<(), ContractError> {
    for entry in fs::read_dir(directory)
        .map_err(|_| ContractError::collector("cannot read a GNU candidate directory"))?
    {
        let path = entry
            .map_err(|_| ContractError::collector("cannot enumerate a GNU candidate directory"))?
            .path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|_| ContractError::collector("cannot inspect a GNU candidate entry"))?;
        if metadata.file_type().is_dir() {
            collect_host_binaries(&path, found)?;
        } else if metadata.file_type().is_file() && is_host_binary(&path)? {
            found.push(path);
        }
    }
    Ok(())
}

fn is_host_binary(path: &Path) -> Result<bool, ContractError> {
    use std::io::Read;

    let mut header = Vec::with_capacity(ELF_TYPE_END);
    fs::File::open(path)
        .map_err(|_| ContractError::collector("cannot open a GNU candidate file"))?
        .take(ELF_TYPE_END as u64)
        .read_to_end(&mut header)
        .map_err(|_| ContractError::collector("cannot read a GNU candidate file"))?;
    Ok(is_mach_o(&header) || is_linked_elf(&header))
}

fn is_mach_o(header: &[u8]) -> bool {
    header.first_chunk().is_some_and(|magic| {
        matches!(
            u32::from_be_bytes(*magic),
            0xfeed_face | 0xfeed_facf | 0xcefa_edfe | 0xcffa_edfe | 0xcafe_babe
        )
    })
}

/// An ELF executable (`ET_EXEC`) or shared object (`ET_DYN`). Target objects
/// such as `crtbegin.o` are relocatable (`ET_REL`).
fn is_linked_elf(header: &[u8]) -> bool {
    const LITTLE_ENDIAN: u8 = 1;
    let Some(header) = header.first_chunk::<ELF_TYPE_END>() else {
        return false;
    };
    let bytes = [header[16], header[17]];
    let kind = if header[5] == LITTLE_ENDIAN {
        u16::from_le_bytes(bytes)
    } else {
        u16::from_be_bytes(bytes)
    };
    header.starts_with(b"\x7fELF") && matches!(kind, 2 | 3)
}

fn neutralize_fixed_headers(prefix: &Path, sdk_include: &Path) -> Result<(), ContractError> {
    let gcc = prefix.join("lib/gcc");
    if fs::symlink_metadata(&gcc).is_err() {
        return Ok(());
    }
    let sdk = sdk_include
        .to_str()
        .ok_or_else(|| ContractError::invalid("GNU build SDK path is not UTF-8"))?;
    let developer = sdk_include
        .parent()
        .and_then(Path::to_str)
        .filter(|developer| !developer.is_empty() && *developer != "/")
        .ok_or_else(|| ContractError::invalid("GNU build SDK include path has no SDK root"))?;
    for triple in read_directories(&gcc)? {
        for version in read_directories(&triple)? {
            let fixed = version.join("include-fixed");
            if fs::symlink_metadata(&fixed).is_ok() {
                require_directory(&fixed, "GCC fixed-header directory")?;
                rewrite_fixed_headers(&fixed, sdk)?;
            }
            rewrite_mkheaders_conf(&version.join("install-tools/mkheaders.conf"), developer)?;
        }
    }
    Ok(())
}

fn rewrite_mkheaders_conf(path: &Path, developer: &str) -> Result<(), ContractError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(ContractError::collector("cannot inspect mkheaders.conf")),
    };
    if !metadata.file_type().is_file() {
        return Err(ContractError::collector(
            "mkheaders.conf is not a regular file",
        ));
    }
    if metadata.len() > MAX_MKHEADERS_CONF_BYTES {
        return Err(ContractError::collector("mkheaders.conf is too large"));
    }
    let content =
        fs::read(path).map_err(|_| ContractError::collector("cannot read mkheaders.conf"))?;
    if let Some(rewritten) = neutral_mkheaders_conf(&content, developer) {
        fs::write(path, rewritten)
            .map_err(|_| ContractError::collector("cannot rewrite mkheaders.conf"))?;
    }
    Ok(())
}

/// Map the build SDK root in `mkheaders.conf`'s `SYSTEM_HEADER_DIR`.
///
/// With a build sysroot, GCC writes `SYSTEM_HEADER_DIR="<sdk>${sysroot_headers_suffix}/include"`
/// there. Only that assignment is changed, and only when its value starts
/// with the SDK root followed by `/`, `$` or the closing quote.
fn neutral_mkheaders_conf(content: &[u8], developer: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(content).ok()?;
    let mut changed = false;
    let rewritten = text
        .split_inclusive('\n')
        .map(|line| {
            let mapped = line
                .strip_prefix(MKHEADERS_SYSTEM_HEADER_DIR)
                .and_then(|value| value.strip_prefix(developer))
                .filter(|rest| rest.starts_with(['/', '$', '"']))
                .map(|rest| format!("{MKHEADERS_SYSTEM_HEADER_DIR}{NEUTRAL_SDK}{rest}"));
            changed |= mapped.is_some();
            mapped.unwrap_or_else(|| line.to_owned())
        })
        .collect::<String>();
    changed.then(|| rewritten.into_bytes())
}

fn rewrite_fixed_headers(directory: &Path, sdk: &str) -> Result<(), ContractError> {
    let mut entries = fs::read_dir(directory)
        .map_err(|_| ContractError::collector("cannot read a GCC fixed-header directory"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ContractError::collector("cannot enumerate a GCC fixed-header directory"))?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|_| ContractError::collector("cannot inspect a GCC fixed header"))?;
        if metadata.file_type().is_dir() {
            rewrite_fixed_headers(&path, sdk)?;
        } else if metadata.file_type().is_file() {
            if metadata.len() > MAX_FIXED_HEADER_BYTES {
                return Err(ContractError::collector("GCC fixed header is too large"));
            }
            let content = fs::read(&path)
                .map_err(|_| ContractError::collector("cannot read a GCC fixed header"))?;
            if let Some(rewritten) = neutral_fixed_header(&content, sdk) {
                fs::write(&path, rewritten)
                    .map_err(|_| ContractError::collector("cannot rewrite a GCC fixed header"))?;
            }
        } else {
            return Err(ContractError::collector(
                "GCC fixed-header directory contains a non-regular entry",
            ));
        }
    }
    Ok(())
}

/// Map the SDK path in the fixincludes provenance comment, and only there.
///
/// Fixincludes writes `It has been auto-edited by fixincludes from:`, an
/// empty line and the quoted input path. A header without that block, or
/// whose quoted path lies outside the build SDK, is left as it is.
fn neutral_fixed_header(content: &[u8], sdk: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(content).ok()?;
    let marker = text.find(FIXINCLUDES_MARKER)?;
    let after = marker + FIXINCLUDES_MARKER.len();
    let open = after + text[after..].find('"')?;
    if !text[after..open].trim().is_empty() {
        return None;
    }
    let close = open + 1 + text[open + 1..].find('"')?;
    let quoted = &text[open + 1..close];
    let rest = quoted.strip_prefix(sdk)?;
    if !(rest.is_empty() || rest.starts_with('/')) {
        return None;
    }
    let mut rewritten = String::with_capacity(text.len());
    rewritten.push_str(&text[..=open]);
    rewritten.push_str(NEUTRAL_SDK_INCLUDE);
    rewritten.push_str(rest);
    rewritten.push_str(&text[close..]);
    Some(rewritten.into_bytes())
}

fn read_directories(path: &Path) -> Result<Vec<PathBuf>, ContractError> {
    require_directory(path, "GCC library directory")?;
    let mut directories = Vec::new();
    for entry in fs::read_dir(path)
        .map_err(|_| ContractError::collector("cannot read a GCC library directory"))?
    {
        let entry =
            entry.map_err(|_| ContractError::collector("cannot enumerate a GCC directory"))?;
        let metadata = fs::symlink_metadata(entry.path())
            .map_err(|_| ContractError::collector("cannot inspect a GCC directory entry"))?;
        if metadata.file_type().is_dir() {
            directories.push(entry.path());
        }
    }
    directories.sort();
    Ok(directories)
}

fn remove_file_if_present(path: &Path) -> Result<(), ContractError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => fs::remove_file(path)
            .map_err(|_| ContractError::collector("cannot remove a GNU build-dependency file")),
        Ok(_) => Err(ContractError::collector(
            "GNU build-dependency path is not a regular file",
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err(ContractError::collector(
            "cannot inspect a GNU build-dependency file",
        )),
    }
}

fn remove_directory_if_present(path: &Path) -> Result<(), ContractError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => fs::remove_dir_all(path).map_err(|_| {
            ContractError::collector("cannot remove a GNU build-dependency directory")
        }),
        Ok(_) => Err(ContractError::collector(
            "GNU build-dependency path is not a real directory",
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err(ContractError::collector(
            "cannot inspect a GNU build-dependency directory",
        )),
    }
}

fn require_directory(path: &Path, label: &str) -> Result<(), ContractError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => Ok(()),
        _ => Err(ContractError::collector(format!(
            "{label} is not a real directory"
        ))),
    }
}

/// Paths end up unquoted in make arguments and compiler flags.
fn make_safe_path(path: &Path) -> bool {
    path.to_str().is_some_and(|value| {
        value.bytes().all(|byte| {
            !byte.is_ascii_whitespace()
                && !byte.is_ascii_control()
                && !matches!(byte, b'=' | b'$' | b'"' | b'\'' | b'\\' | b'#' | b'%')
        })
    })
}

#[cfg(test)]
#[path = "gnu_release_layout_tests.rs"]
mod tests;
