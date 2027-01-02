---
title: Platform support
description: Distinguish native host support, implemented target profiles, available artifacts, and real boot evidence.
---

## Native release-target contracts

| Archive target | Native qualification host | Binary compatibility contract |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Native Linux x86-64 | glibc 2.36 or newer |
| `aarch64-unknown-linux-gnu` | Native Linux ARM64 | glibc 2.36 or newer |
| `aarch64-apple-darwin` | Native macOS Apple silicon | macOS 15 or newer |

The current AROS tools release has archives for the three hosts above. macOS Intel is
not a native archive or package-manager target. See
[release status](/aros-tools/reference/release-status/) for current versions.

The macOS floor applies to builds from the current source. Previously published
archives retain their recorded deployment targets; they are not rebuilt in place.

The host mapping is implemented in
[`host_compiler.rs`](https://github.com/metaneutrons/aros-tools/blob/main/crates/aros-cli/src/host_compiler.rs).
Release checks inspect Linux GLIBC symbol requirements and macOS deployment
targets as well as running binaries natively.

## AROS target profiles

| Built-in profile | Target CPU | Platform | Compiler target triple |
| --- | --- | --- | --- |
| `pc-x86_64` | x86-64 | PC | `x86_64-unknown-aros` |
| `arm-raspi` | ARM, hard float | Raspberry Pi | `arm-unknown-aros` |
| `rpi-aarch64` | AArch64 | Raspberry Pi | `aarch64-unknown-aros` |
| `opensbi-riscv64` | RISC-V 64 | OpenSBI | `riscv64-unknown-aros` |
| `pc-x86_64-gnu` | x86-64 | PC | `x86_64-aros` |
| `arm-raspi-gnu` | ARM, hard float | Raspberry Pi | `arm-aros` |
| `rpi-aarch64-gnu` | AArch64 | Raspberry Pi | `aarch64-aros` |
| `esp32p4` | RISC-V 32 | ESP32-P4 | `riscv-aros` |

A name ending in `-gnu` and `esp32p4` select GCC, the others LLVM. The profiles
`esp32p4-*` add the source contracts of one board, which the upstream source
does not contain; use `esp32p4` for that source. `esp32p4` builds the libraries
but not yet the kernel, because the board selection of the recipes is not read.

A checkout's `aros-targets.toml`, when present, replaces the
[built-in profile contract](https://github.com/metaneutrons/aros-tools/blob/main/crates/aros-common/config/aros-targets.toml).
Compiler selection is separately validated by the
[CMake toolchain](https://github.com/metaneutrons/aros-tools/blob/main/crates/aros-cmake-engine/engine/toolchains/AROS.cmake).

The `opensbi-riscv64` profile has no matching published toolchain archive.
No RISC-V image or boot release is available. Mesa 26 translation currently
rejects this profile; its target-side LLVM/MCJIT backend is not qualified.

## Physical boards

The board schema models Pi 3, Pi 4, Pi 5 and Milk-V Titan.
Model-specific DTBs, firmware and transports are separate requirements, and so
are the kernel objects of a legacy build for the Titan. USB-ECM is reviewed only for Pi 4; Milk-V uses the OpenSBI/UEFI
backend. See the [board matrix](/aros-tools/workflows/boards/#implemented-models-and-transports).

The `aros test` implementation uses `qemu-system-x86_64` and PC boot paths.
It is not a multi-architecture emulator frontend. Physical boards need their
own boot evidence.

The native PC BIOS ISO path has a fresh-build and QEMU user-mode qualification
on macOS ARM64. The retained evidence includes the retired LLVM 11
llvmpipe shader/JIT run. LLVM 23.1.0 guest qualification is pending. See the
[qualified inputs and limits](https://github.com/metaneutrons/aros-tools/blob/main/docs/qualifications/bm3-pc-bios.md).
This is not a physical-board or UEFI qualification.

## Component-specific limits

| Component | Implemented boundary |
| --- | --- |
| Transpiler | Supported MetaMake semantics and explicit coverage reports; not arbitrary GNU Make execution |
| Verifier | `architecture` coverage profile; no core/distribution reachability profile |
| AHI runner | x86-64, ARM and AArch64 modes |
| ROM tool | PKG create/list/extract |
| External applications | Compiler/SDK reuse; no application packaging frontend |
| Board debugging | External serial terminal; JTAG/SWD and power fields are descriptive |

[Standalone tools](/aros-tools/reference/standalone-tools/) links these
claims to their implementations.

## Not currently supported

- Windows as a native release host.
- macOS Intel (`x86_64-apple-darwin`) as a native archive or package-manager host.
- Newly produced Linux binaries on hosts below glibc 2.36, or macOS below 15.
- A general claim of complete translated products from entirely pristine
  upstream AROS.
- A blanket boot guarantee for every configured board or named profile.

Source builds on another host may be an experiment, but are not thereby a
supported release target.
