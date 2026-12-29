---
title: Pristine upstream AROS
description: Use the tools beside a canonical AROS checkout or your own fork.
---

The tools discover an AROS source tree from its layout, not its directory
name. They need no files of their own in the checkout.

## Create a checkout

```sh
aros source init ~/Source/AROS
cd ~/Source/AROS
aros info
```

This uses `https://github.com/aros-development-team/AROS.git`.
To work through a fork, add `--fork git@github.com:YOUR-NAME/AROS.git`
when initializing a new destination.

## What works without source-side tools metadata

- Clone and recursively validate upstream source.
- Inspect host information and the four embedded target defaults.
- Validate and fast-forward a clean branch with `aros source sync`.
- Invoke the [standalone tools](/aros-tools/reference/standalone-tools/)
  against their supported source/input contracts.

Missing `aros-targets.toml` selects the embedded defaults. An existing file
is authoritative and must validate; it is not silently ignored when malformed.

## Full product builds

The engine builds AROS from the source's own MetaMake recipes. It needs an
explicit cross-toolchain; [Build AROS](/aros-tools/workflows/build/) describes
the steps and which targets are confirmed. Upstream's documented
configure/MetaMake path remains available in the same checkout.

An explicit local AROS-built cross-toolchain can be inspected with:

```sh
aros toolchain verify --preset pc-x86_64 --local /absolute/path/to/crosstools
```

That validates the prefix, not the source recipes. The embedded host LLVM
defaults also lack the digests needed for managed installation.

## Keep source current

```sh
aros source sync --branch master
```

The command requires an attached, clean branch and clean recursive submodules,
including ignored files. It validates one candidate in an independent
repository before a fast-forward publication.

See [source synchronization](/aros-tools/workflows/source/) for fork
identities, refusal conditions and recovery. A sync that validates target
graphs is not a substitute for compiling and booting the resulting product.
