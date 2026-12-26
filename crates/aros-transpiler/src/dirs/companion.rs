//! The 32-bit companion libraries of a 64-bit SDK.

use super::DirVars;

impl DirVars {
    /// Bind source-declared companion ABIs; absence never infers a 32-bit role.
    pub fn bind_sdk_companion_roles(&mut self, roles: &[aros_common::SdkCompanionRole]) {
        self.sdk_companion_roles = roles.to_vec();
        if let [role] = roles {
            let value = role.compiler_options.join(" ");
            self.resolved
                .insert("NATIVE_TARGET_32_CFLAGS".into(), value.clone());
            self.source_proven_resolved
                .insert("NATIVE_TARGET_32_CFLAGS".into(), value);
        }
    }

    /// Admits the 32-bit companion of a build without a native contract. The
    /// engine then supplies the compiler flags for that CPU.
    pub fn bind_engine_companion(&mut self, cpu32: &str) {
        self.engine_companion_cpu = Some(cpu32.to_owned());
        // config/make.cfg.in assigns this below a condition on the CPU, which
        // is a CMake variable while that file is read.
        if let Some(library) = self.expand("$(AROS_LIB)") {
            self.resolved
                .insert("AROS_LIB32".into(), format!("{library}32"));
        }
    }

    pub(crate) fn engine_companion_cpu(&self) -> Option<&str> {
        self.engine_companion_cpu.as_deref()
    }

    /// Library directories of the admitted companions, with their CPU.
    pub(crate) fn companion_libraries(&self) -> Vec<(String, String)> {
        let developer = self.expand("$(AROS_DEVELOPER)");
        let contract = self.sdk_companion_roles.iter().filter_map(|role| {
            let root = developer.as_ref()?;
            Some((
                role.selector_cpu.clone(),
                format!("{root}/{}", role.library_dir),
            ))
        });
        let engine = self
            .engine_companion_cpu
            .iter()
            .filter_map(|cpu| Some((cpu.clone(), self.expand("$(AROS_LIB32)")?)));
        contract.chain(engine).collect()
    }

    pub(crate) fn sdk_companion_roles(&self) -> &[aros_common::SdkCompanionRole] {
        &self.sdk_companion_roles
    }
}
