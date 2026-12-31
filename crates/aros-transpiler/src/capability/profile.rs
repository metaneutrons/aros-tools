//! Validated target tuples shared by operations with ABI-specific inputs.
//! The caller selects which of these ABIs its products support. The compiler
//! family is no part of the ABI: the engine binds the tools of either one.
use crate::parser::TargetContext;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetAbi {
    Pc,
    ArmHard,
    Aarch64,
    Riscv64,
    Riscv32,
}

impl TargetAbi {
    pub fn selected(target: &TargetContext) -> Option<Self> {
        match (
            target.cpu.as_deref()?,
            target.platform.as_deref()?,
            target.toolchain.as_deref()?,
            target.cpu32.as_deref()?,
            target.use_mmu.as_deref()?,
            target.float_abi.as_deref()?,
        ) {
            ("x86_64", "pc", "llvm" | "gnu", "i386", "1", "") => Some(Self::Pc),
            ("arm", "raspi", "llvm" | "gnu", "", "1", "hard") => Some(Self::ArmHard),
            ("aarch64", "raspi", "llvm" | "gnu", "", "1", "") => Some(Self::Aarch64),
            ("riscv64", "opensbi", "llvm" | "gnu", "", "1", "") => Some(Self::Riscv64),
            ("riscv" | "riscv32", "esp32p4", "gnu", "", "0", "ilp32f") => Some(Self::Riscv32),
            _ => None,
        }
    }
    pub const fn cpu(self) -> &'static str {
        match self {
            Self::Pc => "x86_64",
            Self::ArmHard => "arm",
            Self::Aarch64 => "aarch64",
            Self::Riscv64 => "riscv64",
            Self::Riscv32 => "riscv",
        }
    }
    pub fn require(target: &TargetContext, operation: &str) -> Result<Self, String> {
        Self::selected(target).ok_or_else(|| {
            format!(
                "{operation} does not support target profile {}",
                describe(target)
            )
        })
    }
}
pub fn describe(t: &TargetContext) -> String {
    format!(
        "cpu={} platform={} toolchain={} cpu32={} use_mmu={} float_abi={}",
        t.cpu.as_deref().unwrap_or("<unset>"),
        t.platform.as_deref().unwrap_or("<unset>"),
        t.toolchain.as_deref().unwrap_or("<unset>"),
        t.cpu32.as_deref().unwrap_or("<unset>"),
        t.use_mmu.as_deref().unwrap_or("<unset>"),
        t.float_abi.as_deref().unwrap_or("<unset>")
    )
}

#[cfg(test)]
mod tests {
    use super::TargetAbi;
    use crate::testing::target_context;

    #[test]
    fn both_compiler_families_select_the_same_abi() {
        for (cpu, platform, float_abi, abi) in [
            ("x86_64", "pc", "", TargetAbi::Pc),
            ("arm", "raspi", "hard", TargetAbi::ArmHard),
            ("aarch64", "raspi", "", TargetAbi::Aarch64),
            ("riscv64", "opensbi", "", TargetAbi::Riscv64),
        ] {
            let mut target = target_context(cpu, platform, "");
            target.float_abi = Some(float_abi.to_owned());
            for family in ["llvm", "gnu"] {
                target.toolchain = Some(family.to_owned());
                assert_eq!(TargetAbi::selected(&target), Some(abi), "{cpu}/{family}");
            }
            target.toolchain = Some("other".to_owned());
            assert_eq!(TargetAbi::selected(&target), None, "{cpu}");
        }
    }
}
