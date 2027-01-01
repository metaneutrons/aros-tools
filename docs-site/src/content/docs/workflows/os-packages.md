---
title: Create operating system packages
description: Cut a built AROS system into packages and pack them with nxpk.
---

`aros package` turns a finished AROS system tree into operating system packages
for the package manager nxpk. It works in two steps:

| Command | Task | Needs nxpk |
| --- | --- | --- |
| `aros package stage` | Assign every file to a package and write the lists | No |
| `aros package pack` | Pack and sign the staged packages | Yes |

The package format, the signature and the packing belong to nxpk. `aros` runs
the nxpk program you name and passes the path of your signing key to it. It does
not read the key itself.

:::note
This workflow has been used with a native `pc-x86_64` build. Raspberry Pi boot
files in the root of a volume, such as `config.txt`, have no rule yet.
:::

## Stage a system tree

Build AROS first. For `pc-x86_64`, the target `boot-iso` produces the complete
tree in `build/pc-x86_64/gen/boot-iso/stage`. Then run:

```sh
aros package stage \
  --tree build/pc-x86_64/gen/boot-iso/stage \
  --source-root . \
  --toolchain-root /path/to/toolchain \
  --package-version 2026.12.31 \
  --output /path/to/staged
```

The source checkout has to be clean and the toolchain has to match its manifest.
The version consists of one to four numbers and applies to all packages. The
output directory must not exist.

The result contains one directory per package with `package.toml` and
`files.json`, and two more files:

- `system-tree.json` names the source commit, the toolchain and the digest of
  the tree. Values that the build does not name are `null`.
- `packages.json` binds the staged files to that receipt and lists excluded
  paths.

`stage` stops without a result in these cases. It names all affected paths of
the first three cases at once.

- No rule covers a path, or two rules of equal rank claim it.
- Two names differ only in upper and lower case.
- AmigaDOS cannot store a name.
- The tree contains a symbolic link.
- `boot/grub/grub.cfg` does not end with the line that adds the menu of nxpk.

## Change the packages

The built-in rules are in
[`profiles/os-packages-v1.toml`](https://github.com/metaneutrons/aros-tools/blob/main/profiles/os-packages-v1.toml).
They create `aros-boot`, `aros-base`, `aros-desktop`, `aros-network`,
`aros-locale`, `aros-extras` and `aros-developer`. A package without files is
left out. Use your own file with `--slices FILE`:

```toml
format_version = 1
license = "AROS Public License 1.1"

[[package]]
name = "aros-base"
summary = "Commands and libraries"
essential = true
drawers = ["C", "Libs", "S"]
config = []                      # keep changes of the user
seed = ["S/User-Startup"]        # install only if missing
merge = ["S/Startup-Sequence"]   # combine with changes of the user

[[package]]
name = "aros-network"
summary = "Network stack"
requires = ["aros-base"]         # exactly the same version
drawers = ["System/Network"]
[[package.files]]
paths = ["Prefs/Env-Archive/SYS/Packages/AROSTCP"]
reason = "registers a drawer of this package"

[[exclude]]
path = "Developer/Debug"
reason = "not for users"
```

A drawer rule covers everything below it. The longest matching rule wins, and
upper and lower case do not matter. Rules for single files and exclusions need a
reason.

To see what changed since an earlier result, add `--previous DIR`. The report
lists new, removed and moved files and does not stop the command.

## Pack the packages

```sh
aros package pack \
  --staged /path/to/staged \
  --tree build/pc-x86_64/gen/boot-iso/stage \
  --nxpk /path/to/nxpk \
  --key /path/to/signing.key \
  --output /path/to/packages
```

`pack` refuses staged files or a tree that changed since `stage`, and an nxpk
version other than 0.0. The output directory contains one `.nxpk` file per
package and `SHA256SUMS`. It appears only if nxpk accepted every package. The
time stored in the packages is the time of the source commit.

To check the result, let nxpk build a system from the packages:

```sh
nxpk compose /path/to/new-system KEY=/path/to/signing.key.pub /path/to/packages/*.nxpk
```
