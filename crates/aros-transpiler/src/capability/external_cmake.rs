//! Admission of external projects declared with `%build_with_cmake`.
//!
//! The downstream helper configures, builds and installs these projects.
//! Each declaration binds the evaluated source and prefix to its owning fetch
//! and identifies the products available to the translated build graph.

use super::shell_words;
use crate::ast::ExternalCMakeDecl;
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
        .find(|c| relative_dir == Path::new(c.directory) && mmake == c.owner)
        .ok_or_else(|| format!("unsupported external-CMake capability for {mmake}"))?;
    contract.bind(invocation, expression_context, fetches)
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
}
