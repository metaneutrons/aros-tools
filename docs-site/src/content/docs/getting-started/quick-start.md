---
title: First checkout and build
description: Create an AROS checkout, verify a cross-toolchain, and build your first target.
---

First complete [installation](/aros-tools/getting-started/installation/) and
run `aros build-tools check`. The examples assume the complete suite is on
PATH. The CMake engine is embedded in the tools.

## Create a checkout

```sh
aros source init ~/Source/AROS
cd ~/Source/AROS
aros info
```

`aros info` reports the four embedded target defaults and labels them as the
pristine-upstream contract. It does not create `aros-targets.toml` or any other
file in the checkout.

To develop through your own fork while retaining the canonical project as the
reviewed `upstream` remote, create the checkout this way instead:

```sh
aros source init ~/Source/AROS \
  --fork git@github.com:YOUR-NAME/AROS.git
```

## Verify a cross-toolchain

Cloning the source does not install a compiler. Verify the prefix of an
AROS-built cross-toolchain for the target:

```sh
aros toolchain verify --preset pc-x86_64 --local /absolute/path/to/toolchain
```

The compiler family has to match the target profile; the embedded `pc-x86_64`
profile uses LLVM. [Choose and verify a toolchain](/aros-tools/workflows/toolchains/)
covers published packages and release locks.

## Build and boot

Install `qemu-system-x86_64` from the
[prerequisites](/aros-tools/getting-started/prerequisites/) first.

```sh
aros build --preset pc-x86_64 --toolchain-dir /absolute/path/to/toolchain
aros test --preset pc-x86_64 --timeout 20
```

The test verdict requires a positive boot milestone in the serial or exception
evidence; an empty log set, an unexplained early QEMU exit, or a timeout without
the expected evidence is a failure. Every invocation retains a new private
evidence directory below `build/pc-x86_64/boot-check` (or the root selected with
`--evidence`). Add `--offline` to the build only after the exact archives are
present in the verified cache.

## Use the standalone helpers

The helpers work in the same checkout. Inspect their closed contracts before
invoking one:

```sh
aros-transpiler --help
aros-genmodule --help
aros-romtool --help
aros-collect --help
aros-verify --help
```

## Continue from here

- [Build a selected target or debug variant](/aros-tools/workflows/build/).
- [Update source safely](/aros-tools/workflows/source/).
- [Diagnose a failed setup, build or boot](/aros-tools/reference/troubleshooting/).

## Reproducible source selection

On `source init`, `--ref` accepts only an unambiguous full branch such as `refs/heads/master`, a
full tag such as `refs/tags/v1.2.3`, or an exact 40/64-digit commit OID. Short
names such as `main` are rejected rather than guessed. Any explicit ref leaves
HEAD detached at the resolved commit. Omit the option for the ordinary
clone-and-sync workflow, or attach a local branch before later synchronization.
The destination must not
already exist. Clone and recursive submodule validation occur in a sibling
staging directory, and publication is recursively synchronized and
no-clobber: a failed pre-publication initialization never leaves a partial
checkout at the requested path. A rare post-rename durability failure is
reported explicitly with an indeterminate commit state and retains the complete
tree for inspection.
