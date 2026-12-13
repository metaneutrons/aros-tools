//! Validated target tuples shared by operations with LLVM-specific ABI inputs.
//! The caller selects which of these ABIs its products support.
use crate::parser::TargetContext;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LlvmAbi {
    Pc,
    ArmHard,
    Aarch64,
    Riscv64,
}

impl LlvmAbi {
    pub fn selected(target: &TargetContext) -> Option<Self> {
        match (
            target.cpu.as_deref()?,
            target.platform.as_deref()?,
            target.toolchain.as_deref()?,
            target.cpu32.as_deref()?,
            target.use_mmu.as_deref()?,
            target.float_abi.as_deref()?,
        ) {
            ("x86_64", "pc", "llvm", "i386", "1", "") => Some(Self::Pc),
            ("arm", "raspi", "llvm", "", "1", "hard") => Some(Self::ArmHard),
            ("aarch64", "raspi", "llvm", "", "1", "") => Some(Self::Aarch64),
            ("riscv64", "opensbi", "llvm", "", "1", "") => Some(Self::Riscv64),
            _ => None,
        }
    }
    pub const fn cpu(self) -> &'static str {
        match self {
            Self::Pc => "x86_64",
            Self::ArmHard => "arm",
            Self::Aarch64 => "aarch64",
            Self::Riscv64 => "riscv64",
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
