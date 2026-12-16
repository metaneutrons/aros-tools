//! Conservative ownership index for optional compiler inputs. A mention in
//! any standard template is sufficient to block an inference of absence.
use super::{read_source, Path};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct FlagInputs {
    mentioned: HashSet<String>,
    pub(super) nostdlib: bool,
}

impl FlagInputs {
    pub(super) fn load(root: &Path, make: &str) -> Option<Self> {
        let mut inputs = Self {
            nostdlib: true,
            ..Self::default()
        };
        inputs.record(make);
        for path in [
            "config/aros.cfg",
            "config/make.defaults.in",
            "config/build.cfg.in",
            "config/compiler.cfg.in",
            "config/host.cfg.in",
            "config/target.cfg.in",
            "configure.in",
            "config/features.in",
        ] {
            let text = read_source(&root.join(path)).ok()?;
            // This configure substitution is unconditional. Refuse drift or
            // another definition instead of inferring it from a toolchain.
            inputs.nostdlib &= match path {
                "config/target.cfg.in" => text
                    .lines()
                    .filter(|l| l.contains("NOSTDLIB_LDFLAGS"))
                    .flat_map(str::split_whitespace)
                    .eq([
                        "NOSTDLIB_LDFLAGS",
                        ":=",
                        "$(strip",
                        "@aros_target_nostdlib_ldflags@)",
                    ]),
                "configure.in" => text
                    .lines()
                    .filter(|l| l.contains("aros_target_nostdlib_ldflags"))
                    .eq(["AC_SUBST(aros_target_nostdlib_ldflags,-nostdlib)"]),
                _ => !text.contains("NOSTDLIB_LDFLAGS"),
            };
            inputs.record(&text);
        }
        Some(inputs)
    }

    fn record(&mut self, text: &str) {
        self.mentioned.extend(
            text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .filter(|s| s.bytes().any(|b| b.is_ascii_uppercase()))
                .map(str::to_owned),
        );
    }
}

impl super::DirVars {
    pub(crate) fn configures_nostdlib(&self) -> bool {
        !self.has_configured_binding_or_uncertainty("NOSTDLIB_LDFLAGS")
            && self
                .flag_inputs
                .as_ref()
                .is_some_and(|inputs| inputs.nostdlib)
    }

    pub(crate) fn excludes_flag_input(&self, name: &str) -> bool {
        name.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            && name.bytes().any(|b| b.is_ascii_uppercase())
            && !self.has_configured_binding_or_uncertainty(name)
            && self
                .flag_inputs
                .as_ref()
                .is_some_and(|inputs| !inputs.mentioned.contains(name))
    }
}
