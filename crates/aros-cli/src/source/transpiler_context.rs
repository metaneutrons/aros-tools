//! Resolve the complete MetaMake selector context for source qualification.
//!
//! Target profiles own this data. A profile without `[targets.transpiler]` is
//! refused; the selectors are never derived from architecture guesses.

use aros_common::TargetProfile;
use miette::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedContext {
    pub family: String,
    pub variant: String,
    pub toolchain: String,
    pub cpu32: String,
    pub use_mmu: String,
    pub float_abi: String,
    pub mesa_version: Option<String>,
}

pub fn resolve(profile: &TargetProfile) -> Result<ResolvedContext> {
    let context = profile.transpiler.as_ref().ok_or_else(|| {
        miette::miette!(
            "target profile '{}' has no explicit [targets.transpiler] contract; declare family, variant, toolchain, cpu32 and use_mmu in aros-targets.toml",
            profile.name
        )
    })?;
    Ok(ResolvedContext {
        family: context.family.clone(),
        variant: context.variant.clone(),
        toolchain: context.toolchain.clone(),
        cpu32: context.cpu32.clone(),
        use_mmu: if context.use_mmu { "1" } else { "0" }.to_owned(),
        float_abi: profile.float_abi.clone().unwrap_or_default(),
        mesa_version: context.mesa_version.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aros_common::{Architecture, TranspilerProfile};
    use std::path::Path;

    fn profile(transpiler: Option<TranspilerProfile>) -> TargetProfile {
        TargetProfile {
            name: "pc-x86_64".into(),
            arch: Architecture::X86_64,
            platform: "pc".into(),
            bsp: "generic".into(),
            features: Vec::new(),
            float_abi: None,
            transpiler,
            bootloader: None,
            bootstrap_abi: None,
            native_build_contract: None,
            native_consumer_contract: None,
            sdk_consumer_contract: None,
            toolchain_profile: None,
        }
    }

    #[test]
    fn explicit_context_is_complete() {
        let context = resolve(&profile(Some(TranspilerProfile {
            family: String::new(),
            variant: String::new(),
            toolchain: "llvm".into(),
            cpu32: "i386".into(),
            use_mmu: true,
            mesa_version: Some("26.0.0".into()),
        })))
        .unwrap();
        assert_eq!(context.toolchain, "llvm");
        assert_eq!(context.cpu32, "i386");
        assert_eq!(context.use_mmu, "1");
        assert_eq!(context.mesa_version.as_deref(), Some("26.0.0"));
    }

    #[test]
    fn missing_context_is_refused() {
        let error = resolve(&profile(None)).unwrap_err().to_string();
        assert!(error.contains("'pc-x86_64' has no explicit [targets.transpiler] contract"));
    }

    #[test]
    fn qualified_source_profiles_resolve_complete_contexts_when_configured() {
        let Some(root) = std::env::var_os("AROS_TEST_SOURCE_ROOT") else {
            return;
        };
        let root = Path::new(&root);
        let profiles = crate::repo::load_target_profiles(root).unwrap();
        assert!(!profiles.is_empty());
        for profile in profiles {
            let context = resolve(&profile).unwrap_or_else(|error| {
                panic!(
                    "profile {} has no complete context: {error:#}",
                    profile.name
                )
            });
            assert!(!context.toolchain.is_empty());
            assert!(matches!(context.use_mmu.as_str(), "0" | "1"));
        }
    }
}
