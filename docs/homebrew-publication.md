# Homebrew qualification and publication

Maintainer contract for the Homebrew channel. This does not change how users
install aros-tools.

## Trust boundary

[`metaneutrons/release-hub`](https://github.com/metaneutrons/release-hub)
publishes the formula. It alone holds the credential of the Homebrew tap. This
repository generates, signs and attests `aros-tools.rb`, qualifies it on every
release host and then asks the hub to publish it. See section 4 of
[RELEASING.md](../RELEASING.md) for the request and its checks.

## Diagnostics and verification

Native package qualification uses `macos-15` for Apple silicon and native Linux
runners for the two Linux payloads. The gate measures the OS, process
architecture, Homebrew CPU and default prefix, rejects translated execution,
then compares all eight installed executables to the selected host's
already-verified staging manifest. Native Mach-O/ELF headers, regular executable
files, the exact bin inventory, sizes and SHA-256 must agree before the formula
test and version checks run. Dependency or post-install failure remains a failed
install, even if the aros-tools files already exist.

macOS Intel is not an `aros-tools` Homebrew or native archive target. It is
therefore absent from the permanent three-host matrix rather than covered by a
temporary exception. See the [release-target policy](macos-intel-release-policy.md).

| Code | Failed guarantee |
| --- | --- |
| AP7030 | Effective protection differs from the governance contract |
| AP7252 | release-hub does not accept this repository's channels |
| AP7320 | Actual host, Homebrew architecture/prefix or translation state differs |
| AP7321 | Installed native files do not match the selected staging manifest |
| AP7322 | Homebrew installation or dependency post-install failed |
| AP7330 | Invalid or unsafe release-host matrix |
| AP7332 | Unknown or contradictory qualification event/ref |
| AP7333 | Policy read/parse or diagnostic-output I/O failed |

```sh
python3 scripts/release/test-homebrew-app.py
python3 scripts/release/test-homebrew-matrix.py
python3 scripts/release/test-release-hub.py
bash scripts/release/test-governance-policy.sh
bash scripts/release/test-release-policy.sh
bash scripts/release/check-actions-policy.sh
actionlint
```

Fixtures reject channel credentials in this repository, an unpinned hub action,
a changed order of the channels and a request without the preceding release
checks. The normal workspace quality gate runs these tests.
