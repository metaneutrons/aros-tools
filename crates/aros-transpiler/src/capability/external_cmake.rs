//! Admission of external projects declared with `%build_with_cmake`.
//!
//! The downstream helper configures, builds and installs these projects.
//! Each declaration binds the evaluated source and prefix to its owning fetch
//! and identifies the products available to the translated build graph.

use super::shell_words;
use crate::ast::{ExternalCMakeDecl, MetaTargetRule};
use crate::fetch::FetchDecl;
use crate::make_expr::{MakeExprContext, evaluate_make_expr};
use crate::parser::{Invocation, evaluate_name, macro_arg, macro_argument_names};
use std::path::Path;

fn evaluate_path(
    invocation: &Invocation,
    expression_context: &MakeExprContext<'_>,
    key: &str,
) -> Result<String, String> {
    let raw = macro_arg(&invocation.args, key)
        .ok_or_else(|| format!("missing required {key}= argument"))?;
    let value = evaluate_make_expr(&raw, expression_context)
        .map_err(|reason| format!("{key}={raw} cannot be evaluated: {reason}"))?;
    let value = value.trim();
    if value.is_empty() {
        return Err(format!("{key}={raw} expanded to an empty value"));
    }
    Ok(value.to_owned())
}

/// The settings of `make-cmake.tmpl` that the engine passes itself.
const ENGINE_OPTIONS: [&str; 1] = ["-DCMAKE_TRY_COMPILE_TARGET_TYPE=STATIC_LIBRARY"];

/// The CMake variable that a `-DNAME=value` or `-DNAME:TYPE=value` sets.
pub(super) fn option_name(option: &str) -> Option<&str> {
    let (name, _) = option.strip_prefix("-D")?.split_once('=')?;
    name.split(':').next()
}

/// The options that the recipe passes to CMake, with the defaults of
/// `make-cmake.tmpl`.
pub(super) fn evaluate_options(
    invocation: &Invocation,
    expression_context: &MakeExprContext<'_>,
) -> Result<Vec<String>, String> {
    let raw = macro_arg(&invocation.args, "extraoptions")
        .ok_or_else(|| "missing required extraoptions= argument".to_owned())?;
    let text = evaluate_make_expr(&raw, expression_context)
        .map_err(|reason| format!("extraoptions={raw} cannot be evaluated: {reason}"))?;
    let mut options =
        shell_words(&text).map_err(|reason| format!("extraoptions={raw} contains {reason}"))?;
    options.retain(|option| !ENGINE_OPTIONS.contains(&option.as_str()));
    if !options
        .iter()
        .any(|option| option_name(option) == Some("CMAKE_BUILD_TYPE"))
    {
        options.push("-DCMAKE_BUILD_TYPE=Release".to_owned());
    }
    Ok(options)
}

mod contracts;
use contracts::{LIBRARIES, Library, Patch};

pub(crate) fn owns_directory(dir: &Path) -> bool {
    LIBRARIES
        .iter()
        .any(|entry| dir == Path::new(entry.directory))
}

pub(crate) fn parse(
    invocation: &Invocation,
    expression_context: &MakeExprContext<'_>,
    relative_dir: &Path,
    fetches: &[FetchDecl],
) -> Result<ExternalCMakeDecl, String> {
    let raw = macro_arg(&invocation.args, "mmake").ok_or("missing required mmake= argument")?;
    let mmake = evaluate_name(&raw, expression_context)
        .map_err(|why| format!("mmake={raw} is unresolved: {why}"))?;
    let contract = LIBRARIES
        .iter()
        .find(|c| relative_dir == Path::new(c.directory) && mmake == c.owner);
    if let Some(contract) = contract {
        return contract.bind(invocation, expression_context, fetches);
    }
    if macro_arg(&invocation.args, "compiler").as_deref() == Some("host") {
        return host_tool(
            invocation,
            expression_context,
            relative_dir,
            fetches,
            &mmake,
        )
        .map_err(|why| format!("unsupported external-CMake capability for {mmake}: {why}"));
    }
    Err(format!("unsupported external-CMake capability for {mmake}"))
}

/// The names under which `%build_with_cmake` registers a host project.
pub(crate) fn host_tool_rules(builds: &[ExternalCMakeDecl]) -> Vec<MetaTargetRule> {
    builds
        .iter()
        .filter(|build| build.is_host_tool())
        .map(|build| MetaTargetRule {
            name: format!("{}-quick", build.mmake_name),
            dependencies: vec![build.mmake_name.clone()],
        })
        .collect()
}

/// A project of `%build_with_cmake compiler=host`. It installs programs for the
/// build machine, which recipes run by their path below the prefix.
///
/// The engine builds such a project with the host compiler and its default
/// flags. An argument which would change that is not understood.
fn host_tool(
    invocation: &Invocation,
    ctx: &MakeExprContext<'_>,
    relative_dir: &Path,
    fetches: &[FetchDecl],
    mmake: &str,
) -> Result<ExternalCMakeDecl, String> {
    const ARGUMENTS: [&str; 7] = [
        "compiler",
        "extraoptions",
        "mmake",
        "package",
        "prefix",
        "srcdir",
        "usecrosstoolsdir",
    ];
    let names = macro_argument_names(&invocation.args);
    if let Some(name) = names
        .iter()
        .find(|name| !ARGUMENTS.contains(&name.as_str()))
    {
        return Err(format!("host project uses unsupported argument {name}="));
    }
    // `yes` would add the headers of the target's C++ library.
    if macro_arg(&invocation.args, "usecrosstoolsdir").as_deref() != Some("no") {
        return Err("host project requires usecrosstoolsdir=no".into());
    }
    let crosstools =
        |name: &str| (name == "CROSSTOOLSDIR").then(|| "${AROS_BUILD_DIR}/hosttools".to_owned());
    let ctx = ctx.with_lookup(&crosstools);
    let source_dir = evaluate_path(invocation, &ctx, "srcdir")?;
    let prefix = evaluate_path(invocation, &ctx, "prefix")?;
    let install_prefix = prefix.trim_matches('"').to_owned();
    let mut owners = fetches.iter().filter(|fetch| {
        source_dir
            .strip_prefix(fetch.destination.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    });
    let fetch = owners
        .next()
        .filter(|_| owners.next().is_none())
        .ok_or_else(|| format!("srcdir {source_dir} is not owned by exactly one %fetch"))?;
    Ok(ExternalCMakeDecl {
        host_build: true,
        install_subdir: None,
        mmake_name: mmake.to_owned(),
        source_dir,
        binary_dir: format!("${{AROS_BUILD_DIR}}/gen/external-cmake/{mmake}"),
        install_prefix,
        fetch_target: fetch.name.clone(),
        local_patch_files: Vec::new(),
        provided_library: String::new(),
        provider_target: format!("{mmake}-external"),
        library_products: Vec::new(),
        header_products: Vec::new(),
        auxiliary_products: Vec::new(),
        public_include_dirs: Vec::new(),
        options: evaluate_options(invocation, &ctx)?,
        build_targets: Vec::new(),
        install_components: Vec::new(),
        library_group: false,
        host_tools: Vec::new(),
        host_tool_options: Vec::new(),
        compile_defines: Vec::new(),
        dir_path: relative_dir.to_path_buf(),
    })
}

impl Library {
    fn bind(
        &self,
        invocation: &Invocation,
        ctx: &MakeExprContext<'_>,
        fetches: &[FetchDecl],
    ) -> Result<ExternalCMakeDecl, String> {
        let mut names = macro_argument_names(&invocation.args);
        names.sort();
        let mut expected = vec!["extraoptions", "mmake", "prefix", "srcdir"];
        expected.extend(self.arguments.iter().map(|(name, _)| *name));
        expected.sort_unstable();
        if names.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err("duplicate macro argument".into());
        }
        if names != expected {
            return Err(format!("argument set {names:?} differs from {expected:?}"));
        }
        for (name, expected) in self.arguments {
            let value = macro_arg(&invocation.args, name).unwrap_or_default();
            if &value != expected {
                return Err(format!("{name} uses `{value}`, expected `{expected}`"));
            }
        }
        let mut matching = fetches.iter().filter(|f| f.name == self.fetch);
        let fetch = matching
            .next()
            .filter(|_| matching.next().is_none())
            .ok_or_else(|| format!("requires exactly one %fetch mmake={}", self.fetch))?;
        let archive = &fetch.archive;
        let version = archive
            .strip_prefix(self.archive)
            .and_then(|rest| rest.strip_prefix('-'))
            .filter(|version| {
                version.starts_with(|c: char| c.is_ascii_digit())
                    && version
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '.')
            })
            .ok_or_else(|| {
                format!(
                    "%fetch {} archive is {archive}, expected a version of {}",
                    self.fetch, self.archive
                )
            })?;
        let destination = format!("${{AROS_PORTS_DIR}}/{}", self.port);
        let origin = format!("${{AROS_SOURCE_DIR}}/{}", self.directory);
        let (patches, local_patch_files) = match self.patch {
            Patch::None => ("::".to_owned(), Vec::new()),
            Patch::Local(options) => (
                format!("{archive}-aros.diff:{archive}:{options}"),
                vec![format!("{origin}/{archive}-aros.diff")],
            ),
        };
        for (key, value, expected) in [
            ("suffixes", fetch.suffixes.as_str(), self.suffix),
            (
                "location",
                fetch.location.as_str(),
                "${AROS_PORTS_SOURCE_DIR}",
            ),
            (
                "destination",
                fetch.destination.as_str(),
                destination.as_str(),
            ),
            ("patches_specs", fetch.patches.as_str(), patches.as_str()),
            (
                "patches_origins",
                fetch.patch_origins.as_str(),
                origin.as_str(),
            ),
            ("base", fetch.base.as_str(), ""),
            ("declaring directory", fetch.dir.as_str(), self.directory),
        ] {
            if value != expected {
                return Err(format!(
                    "%fetch {} {key} is {value}, expected {expected}",
                    self.fetch
                ));
            }
        }
        if !fetch.origins.split_whitespace().eq(self
            .origins
            .iter()
            .map(|origin| origin.replace("@VERSION@", version)))
        {
            return Err("archive_origins differs from source contract".to_owned());
        }
        let source_dir = evaluate_path(invocation, ctx, "srcdir")?;
        if source_dir != format!("{destination}/{archive}") {
            return Err(format!(
                "srcdir resolves to {source_dir}, outside the declared fetch"
            ));
        }
        let install_prefix = evaluate_path(invocation, ctx, "prefix")?;
        if install_prefix != self.prefix {
            return Err(format!(
                "prefix resolves to {install_prefix}, expected {}",
                self.prefix
            ));
        }
        let options = evaluate_options(invocation, ctx)?;

        let lib = self.link_name;
        let owner = self.owner;
        Ok(ExternalCMakeDecl {
            mmake_name: owner.into(),
            source_dir,
            binary_dir: format!(
                "${{AROS_BUILD_DIR}}/gen/external-cmake/{}{}",
                self.directory, self.build_suffix
            ),
            fetch_target: fetch.name.clone(),
            local_patch_files,
            provided_library: lib.into(),
            provider_target: format!("{owner}-external-{lib}"),
            library_products: vec![format!("{install_prefix}/lib/lib{lib}.a")],
            header_products: self
                .headers
                .iter()
                .map(|name| format!("{install_prefix}/include/{}/{name}", self.header_dir))
                .collect(),
            auxiliary_products: self
                .auxiliary
                .iter()
                .map(|name| format!("{install_prefix}/{name}"))
                .collect(),
            public_include_dirs: vec![format!("{install_prefix}/include")],
            install_prefix,
            options,
            host_build: false,
            install_subdir: None,
            build_targets: Vec::new(),
            install_components: Vec::new(),
            library_group: false,
            host_tools: Vec::new(),
            host_tool_options: Vec::new(),
            compile_defines: Vec::new(),
            dir_path: self.directory.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Invocation, parse};
    use crate::make_expr::MakeExprContext;
    use crate::make_vars::VarScope;
    use crate::make_vars::collect_vars_impl;
    use crate::parser::{join_continuations, select_target_invocations};
    use crate::testing::{dirs, root, target_context};
    use aros_common::read_source;
    use std::path::Path;

    fn parsed_cunit_capability() -> (Invocation, VarScope, Vec<crate::fetch::FetchDecl>) {
        let root = root();
        let relative_dir = Path::new("compiler/cunit");
        let content = read_source(&root.join(relative_dir).join("mmakefile.src")).unwrap();
        let joined = join_continuations(&content);
        let profile = target_context("x86_64", "pc", "");
        let (scope, states) = collect_vars_impl(&joined, Some(&profile));
        let mut skipped = Vec::new();
        let invocation =
            select_target_invocations(&joined, Some(&states), relative_dir, &mut skipped)
                .into_iter()
                .find(|invocation| invocation.name == "build_with_cmake")
                .unwrap();
        assert!(skipped.is_empty(), "{skipped:#?}");
        let (fetches, skipped_fetches) =
            crate::fetch::collect_fetches_with_scope(&content, relative_dir, &scope);
        assert!(skipped_fetches.is_empty(), "{skipped_fetches:#?}");
        (invocation, scope, fetches)
    }

    #[test]
    fn reads_options_from_the_upstream_target_cmake_macro() {
        let root = root();
        let relative_dir = Path::new("workbench/libs/llvm");
        let content = read_source(&root.join(relative_dir).join("mmakefile.src")).unwrap();
        let joined = join_continuations(&content);
        let mut profile = target_context("x86_64", "pc", "");
        profile.target_llvm_ver = Some(String::new());
        profile
            .make_variables
            .insert("LLVM_TARGET_CPU".into(), "X86".into());
        profile
            .make_variables
            .insert("HOSTGENDIR".into(), "${AROS_BUILD_DIR}/gen-host".into());
        let (scope, states) = collect_vars_impl(&joined, Some(&profile));
        let invocation =
            select_target_invocations(&joined, Some(&states), relative_dir, &mut Vec::new())
                .into_iter()
                .find(|invocation| {
                    invocation.name == "build_with_cmake"
                        && super::macro_arg(&invocation.args, "mmake").as_deref()
                            == Some("workbench-libs-llvm")
                })
                .unwrap();
        let directory_vars = dirs();
        let expression_context = MakeExprContext::new(
            &scope,
            &directory_vars,
            invocation.line,
            &root,
            relative_dir,
        );
        let options = super::evaluate_options(&invocation, &expression_context).unwrap();
        assert!(
            options
                .iter()
                .any(|option| option == "-DLLVM_TARGET_ARCH=x86_64")
        );
    }

    #[test]
    fn cunit_external_cmake_capability_is_complete_and_exact() {
        let root = root();
        let relative_dir = Path::new("compiler/cunit");
        let (invocation, scope, fetches) = parsed_cunit_capability();
        let directory_vars = dirs();
        let expression_context = MakeExprContext::new(
            &scope,
            &directory_vars,
            invocation.line,
            &root,
            relative_dir,
        );
        let declaration = parse(&invocation, &expression_context, relative_dir, &fetches).unwrap();

        assert_eq!(declaration.mmake_name, "linklibs-yes-cunit");
        assert_eq!(
            declaration.source_dir,
            "${AROS_PORTS_DIR}/cunit/cunit-3.5.5"
        );
        assert_eq!(
            declaration.install_prefix,
            "${AROS_BUILD_DIR}/SYS/Developer/SDK/Extras"
        );
        assert_eq!(declaration.fetch_target, "cunit-fetch");
        assert_eq!(declaration.provided_library, "cunit");
        assert_eq!(
            declaration.provider_target,
            "linklibs-yes-cunit-external-cunit"
        );
        assert_eq!(
            declaration.library_products,
            ["${AROS_BUILD_DIR}/SYS/Developer/SDK/Extras/lib/libcunit.a"]
        );
        assert_eq!(
            declaration.public_include_dirs,
            ["${AROS_BUILD_DIR}/SYS/Developer/SDK/Extras/include"]
        );
        assert_eq!(declaration.header_products.len(), 19);
        assert!(declaration.auxiliary_products.is_empty());
        assert_eq!(
            declaration.header_products.first().map(String::as_str),
            Some("${AROS_BUILD_DIR}/SYS/Developer/SDK/Extras/include/CUnit/Automated.h")
        );
        assert_eq!(
            declaration.header_products.last().map(String::as_str),
            Some("${AROS_BUILD_DIR}/SYS/Developer/SDK/Extras/include/CUnit/wxWidget.h")
        );
        assert_eq!(
            declaration.options,
            [
                "-DCUNIT_DISABLE_EXAMPLES=yes",
                "-DCMAKE_BUILD_TYPE=DEBUG",
                "-Wno-error=dev",
            ]
        );
    }

    #[test]
    fn cunit_external_cmake_capability_rejects_any_contract_drift() {
        let root = root();
        let relative_dir = Path::new("compiler/cunit");
        let (invocation, scope, fetches) = parsed_cunit_capability();
        let directory_vars = dirs();
        let expression_context = MakeExprContext::new(
            &scope,
            &directory_vars,
            invocation.line,
            &root,
            relative_dir,
        );
        let parse = |invocation: &Invocation, fetches: &[crate::fetch::FetchDecl]| {
            parse(invocation, &expression_context, relative_dir, fetches).unwrap_err()
        };

        let mut changed = invocation.clone();
        changed.args = changed.args.replace(
            "srcdir=$(PORTSDIR)/cunit/$(ARCHBASE)",
            "srcdir=$(AROS_DEVELOPER)",
        );
        assert!(parse(&changed, &fetches).contains("srcdir resolves to"));

        let mut changed = invocation.clone();
        changed.args = changed
            .args
            .replace("prefix=$(AROS_CONTRIB_SDK)", "prefix=$(AROS_DEVELOPER)");
        assert!(parse(&changed, &fetches).contains("prefix resolves to"));

        let mut changed = invocation.clone();
        changed.args = changed.args.replace(
            "extraoptions=$(CUNIT_CMAKE_FLAGS)",
            "extraoptions=\"-DOPTION=a;b\"",
        );
        assert!(parse(&changed, &fetches).contains("contains a semicolon"));

        let mut changed = invocation.clone();
        changed.args.push_str(" compiler=host");
        assert!(parse(&changed, &fetches).contains("argument set"));

        let mut changed_fetches = fetches;
        let origins = std::mem::replace(
            &mut changed_fetches[0].origins,
            "https://invalid.example".into(),
        );
        assert!(parse(&invocation, &changed_fetches).contains("archive_origins"));
        changed_fetches[0].origins = origins;
        changed_fetches[0].archive = "cunit-unreviewed".to_owned();
        assert!(parse(&invocation, &changed_fetches).contains("archive is"));

        assert!(parse(&invocation, &[]).contains("exactly one"));
    }

    #[test]
    fn library_binding_uses_the_declared_products_and_paths() {
        use super::{Library, Patch};
        let spec = Library {
            directory: "components/example",
            owner: "example-sdk",
            link_name: "demo",
            fetch: "download",
            port: "demo",
            archive: "demo",
            suffix: "tar.gz",
            origins: &["cache://"],
            patch: Patch::None,
            prefix: "${AROS_BUILD_DIR}/SYS/Developer",
            build_suffix: "/debug",
            header_dir: "api",
            headers: &["demo.h"],
            auxiliary: &["share/demo.txt"],
            arguments: &[],
        };
        let dir = Path::new(spec.directory);
        let source="%fetch mmake=download archive=demo-1 destination=$(PORTSDIR)/demo location=$(PORTSSOURCEDIR) archive_origins=cache:// suffixes=tar.gz
%build_with_cmake mmake=example-sdk srcdir=$(PORTSDIR)/demo/demo-1 extraoptions=-DSAMPLE=1 prefix=$(AROS_DEVELOPER)
";
        let (scope, states) = collect_vars_impl(source, None);
        let invocation = select_target_invocations(source, Some(&states), dir, &mut Vec::new())
            .into_iter()
            .find(|i| i.name == "build_with_cmake")
            .unwrap();
        let (fetches, skipped) = crate::fetch::collect_fetches_with_scope(source, dir, &scope);
        assert!(skipped.is_empty());
        let base = root();
        let vars = dirs();
        let ctx = MakeExprContext::new(&scope, &vars, invocation.line, &base, dir);
        let product = spec.bind(&invocation, &ctx, &fetches).unwrap();
        assert_eq!(product.provider_target, "example-sdk-external-demo");
        assert_eq!(
            product.library_products,
            [format!("{}/lib/libdemo.a", spec.prefix)]
        );
        assert_eq!(
            product.header_products,
            [format!("{}/include/api/demo.h", spec.prefix)]
        );
        assert_eq!(
            product.auxiliary_products,
            [format!("{}/share/demo.txt", spec.prefix)]
        );
        assert!(product.binary_dir.ends_with("/components/example/debug"));
    }

    /// Reads `%build_with_cmake` with the given arguments beside one fetch.
    fn host(arguments: &str) -> Result<crate::ast::ExternalCMakeDecl, String> {
        let body = format!(
            "%fetch mmake=tool-fetch archive=1.0 destination=$(HOSTDIR)/Ports/tool location=$(PORTSSOURCEDIR)/tool suffixes=tar.gz archive_origins=https://example.invalid\n\
             %build_with_cmake mmake=host-tool {arguments}\n"
        );
        let profile = target_context("x86_64", "pc", "");
        let (scope, states) = collect_vars_impl(&body, Some(&profile));
        let directory = Path::new("tools/tool");
        let invocation =
            select_target_invocations(&body, Some(&states), directory, &mut Vec::new())
                .into_iter()
                .find(|invocation| invocation.name == "build_with_cmake")
                .unwrap();
        let (fetches, skipped) = crate::fetch::collect_fetches_with_scope(&body, directory, &scope);
        assert!(skipped.is_empty(), "{skipped:?}");
        let (directories, root) = (dirs(), root());
        let context = MakeExprContext::new(&scope, &directories, invocation.line, &root, directory);
        parse(&invocation, &context, directory, &fetches)
    }

    #[test]
    fn a_host_project_installs_programs_for_the_build_machine() {
        let source = "srcdir=$(HOSTDIR)/Ports/tool/tool-1.0";
        let arguments = format!(
            "package=tool compiler=host {source} prefix=\"$(CROSSTOOLSDIR)\" extraoptions=\"-DTESTS=OFF\""
        );
        let tool = host(&format!("{arguments} usecrosstoolsdir=no")).unwrap();
        assert!(tool.is_host_tool());
        assert_eq!(tool.fetch_target, "tool-fetch");
        assert_eq!(
            tool.source_dir,
            "${AROS_BUILD_DIR}/hosttools/Ports/tool/tool-1.0"
        );
        assert_eq!(tool.install_prefix, "${AROS_BUILD_DIR}/hosttools");
        assert_eq!(tool.options, ["-DTESTS=OFF", "-DCMAKE_BUILD_TYPE=Release"]);
        let rules = super::host_tool_rules(&[tool]);
        assert_eq!(rules[0].name, "host-tool-quick");
        assert_eq!(rules[0].dependencies, ["host-tool"]);

        assert!(
            host(&arguments)
                .unwrap_err()
                .contains("usecrosstoolsdir=no")
        );
        let arguments = format!("{arguments} usecrosstoolsdir=no");
        assert!(
            host(&format!("{arguments} extracflags=-g"))
                .unwrap_err()
                .contains("unsupported argument extracflags")
        );
        assert!(
            host(&arguments.replace(source, "srcdir=$(SRCDIR)/tools/tool"))
                .unwrap_err()
                .contains("not owned by exactly one %fetch")
        );
    }
}
