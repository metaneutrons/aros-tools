---
title: Create operating system packages
description: Cut a built AROS system into packages and pack them with nxpk.
---

`aros package` turns a finished AROS system tree into operating system packages
for the package manager nxpk. It works in two steps, and a third command helps
you to write the rules for them:

| Command | Task | Needs nxpk |
| --- | --- | --- |
| `aros package origins` | List the recipe, the archive and the libraries of every file | No |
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

- No rule covers a path, or rules of equal rank in two packages claim it.
- Two names differ only in upper and lower case.
- AmigaDOS cannot store a name.
- The tree contains a symbolic link.
- `boot/grub/grub.cfg` does not end with the line that adds the menu of nxpk.

## List the origin of every file

The build records which recipe makes which file. This command joins the record
with the finished tree:

```sh
aros package origins \
  --build-dir build/pc-x86_64 \
  --tree build/pc-x86_64/gen/boot-iso/stage \
  --output /path/to/origins.json
```

The JSON file has one entry per file, in the order of the paths:

| Field | Content |
| --- | --- |
| `origins` | Metatarget and source directory of each recipe that makes the file |
| `archives` | Fetched archives the file is copied from or compiled from, such as `mesa-26.3.0` |
| `module` | Library base, version and revision from the module config |
| `members` | Modules inside a package or a kickstart |
| `required` | Library bases the program uses, each with the lowest sufficient version and the modules that provide it. Libraries, devices and resources come before plug-ins with the same base |
| `named` | Other module names in the program. They are only candidates |

An empty list or `null` means that the build does not know the answer. Several
origins or providers mean that it cannot decide between them. The command prints
every file of unknown origin and does not stop because of them.

`target` in `origins` is `null` if the build makes the file without a metatarget.
This applies to most headers of the SDK. The source directory is known, so rules
with `sources` work for these files.

`archives` covers the sources of the file itself, not those of a static library
it is linked with. `required` and `named` are empty for a compressed package. The
file belongs to exactly this tree: after a new build, create it again.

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

A package can also name recipes instead of drawers:

```toml
[[package]]
name = "mesa"
summary = "OpenGL"
targets = ["workbench-libs-glu"]        # files of these metatargets
sources = ["workbench/libs/mesa"]       # files of all recipes below
```

These rules need the list of origins. Add `--origins FILE` to `stage`. If several
rules cover a file, the order is:

1. the rule for the single file
2. the metatarget
3. the longest source directory
4. the longest drawer

An exclusion counts as a rule for a single file or for a drawer. Empty drawers
have no recipe, so they need a drawer rule. Two rules of equal rank in different
packages stop the command. This includes a file that two recipes make.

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
