# Releasing aros-tools

Release Please prepares the SemVer/changelog pull request. After the reviewed
PR is merged, a read-only admission job waits for successful Workspace CI and
CodeQL runs on that exact protected-main commit. A separate, gated write job
rechecks admission, asks Release Please for the private draft, creates one
annotated tag on the admitted source commit, and dispatches qualification once.
The qualification workflow has no tag-push trigger; it rechecks the annotated
tag, its timestamp, and its exact source identity before publication.

## 1. Review and merge the release pull request

The SHA-pinned Release Please workflow runs on `main`. Review its pull request
like any other change. Before merge, require:

- the intended SemVer in `Cargo.toml`, `Cargo.lock` and
  `.release-please-manifest.json`;
- a complete matching `CHANGELOG.md` entry;
- updated release status and installation documentation;
- the complete workspace, Rustdoc, dependency and documentation gates; and
- an explicit source-contract update if the toolchain producer changed.

Merging the reviewed release pull request is the human promotion decision. The
automation proceeds only after Workspace CI and CodeQL both complete
successfully for the same protected-main merge commit. Never hand-edit a version
or create a production tag manually.

Main pushes that change `.release-please-manifest.json` run the complete
three-host Workspace CI matrix. Ordinary main checkpoints stay Linux-only;
they cannot satisfy release admission. This keeps the admission evidence on the
exact release merge without expanding every routine integration checkpoint.

## 2. Automated admission and candidate tag

The read-only `release-admission` job runs on protected `main` after either
Workspace CI or CodeQL completes. It admits only the exact merged
Release-Please-authored PR, its four version/changelog files, the pending label,
and successful Workspace CI and CodeQL runs for that SHA. It requires the
workspace, manifest, and lockfile versions to agree, and refuses an existing
tag or release. A newer main commit makes the event stale; it cannot authorize
the older candidate.

Admission also requires an active `refs/tags/v*` ruleset forbidding updates and
deletions, with no exclusions and an explicitly visible empty bypass list.
Admission uses its repository-scoped job token, not a separate privileged
governance credential. It joins the exact REST ruleset ID and node identity
to the GraphQL `RepositoryRuleset` identity and requires a complete empty
bypass connection: zero actors, no nodes and no next page. A hidden, malformed,
errored or inconsistent GraphQL bypass response fails closed; an omitted REST
bypass list alone is not proof that no bypass exists. The `release` environment must allow
protected `main` for admission and the `v*` tag pattern for qualification; its
secret list is unchanged. The read-only job exercises the governance check on
ordinary qualified main checkpoints too, before any release merge is needed.
The job emits a short-lived receipt containing the candidate identity and a
ruleset policy digest and check time, but no credential.

The separate `release-start` job runs only when admission reports ready. It has
the narrow Contents, Pull requests, and Actions write permissions, receives no
repository secret, and checks out protected `main`. Before invoking Release
Please, it validates the receipt's freshness (at most 15 minutes) and rechecks
the candidate and ruleset policy with its job token. This recheck independently
repeats the strict REST/GraphQL identity and complete empty-bypass check, then
compares the fresh receipt's ruleset identity and policy digest. A ruleset
mismatch, hidden bypass metadata or unverified admission fails closed. No
separate privileged governance credential is used as a fallback. Release Please
then creates only the admitted private draft. The
adapter compares its tag, source SHA, release ID, and version with the saved
admission, repeats admission after draft creation, verifies that the draft is
fresh and empty, canonicalizes its title and notes, then creates the annotated
tag and dispatches `Release qualification` once. The tag must point directly to
the admitted commit. Qualification independently checks the remote tag object,
tagger timestamp, version, changelog, protected-main reachability, and live
immutable tag ruleset, including the explicit empty bypass list, before
publication.

Release Please remains authoritative for candidate selection and SemVer. Its
`force-tag-creation` option creates lightweight refs, which lack the tagger
timestamp required by this repository's provenance contract. Therefore
`draft: true` and `force-tag-creation: false` are required, and the adapter is
the narrow exception that creates the annotated tag from Release Please's exact
outputs. There is no independent versioning path or manual production-tag
path.

The repository must already have an active tag ruleset covering
`refs/tags/v*` with both update and deletion forbidden. Qualification checks
the live ruleset as well as the tag object; branch protection alone is not a
release-tag immutability control.

Never retarget, delete, or reuse a release tag. The release-start producer does
not retry after a draft, tag, or dispatch has been consumed or partially
created. Inspect that state before deciding the next action. If qualification
exposes a source defect, fix it through a new pull request and choose a new
SemVer. For an infrastructure failure after the annotated tag exists, an
operator may explicitly dispatch `Release qualification` at that exact tag;
the workflow must byte-verify the existing release and public channel state
before continuing. Do not rerun release-start or issue tag commands as a
recovery shortcut.

## 3. Qualification

The tag workflow must prove all of the following before any publication
credential becomes available:

1. the annotated tag peels to a commit still reachable from protected `main`;
2. every native archive builds and passes its host smoke tests;
   Linux builds install no moving apt packages, and every host statically uses
   the `Cargo.lock`-selected vendored XZ implementation;
3. releases selected by the risk policy compile a second time on independent
   runners and reproduce archives, manifests and checksums byte-for-byte;
4. SPDX 2.3 SBOM subjects bind the measured artifact and exactly eight shipped
   binary paths and SHA-256 digests;
5. signatures and GitHub attestations verify in an isolated download against
   the exact signer workflow, tag ref and source commit, while self-hosted
   provenance is rejected;
6. Debian, Homebrew and AUR candidates derive from the same native payloads;
7. the complete three-host candidate is sealed as the immutable, run-scoped
   `qualified-release-staging` Actions artifact;
8. package installations pass on every claimed platform; and
9. every archive and package contains `THIRD-PARTY-NOTICES`, the license texts
   of the linked crates and of the Rust standard library.

Full A/B is mandatory for the first trusted stable baseline, every `X.Y.0`,
every release/build-graph or dependency change, every path outside the closed
low-risk application-source/documentation allowlist, and every annotated tag containing the exact line
`AROS-Release-Qualification: full-ab`. An ordinary patch may use one native
build per host only when the previous baseline is an immutable published stable
release and `Cargo.toml`/`Cargo.lock` differ solely in workspace-local release
versions; deterministic packaging fixtures still run. Missing or malformed
history, unknown paths and semantic manifest/lockfile changes select full A/B.
Security or other high-risk patch releases must carry that tag line. The
workflow records the selected reason. This is a cost policy, not a claim that
an unselected patch received independent reproduction.

The Actions artifact is the private immutable staging object set. It is not a
GitHub Release, is not publicly addressable as a package source, and makes no
partial-release claim.

## 4. Protected publication

Stable package promotion is globally serialized. Two protected environments
isolate the Administration-read immutable-release check (`release`) and the
requests to `metaneutrons/release-hub` (`apt-archive-publication`). The hub
publishes APT, Homebrew and AUR and alone holds their credentials. This
repository can only ask: each request uses a short-lived GitHub App token
restricted to `metaneutrons/release-hub`, with Actions write. The preflight
token additionally has Contents read. The token is revoked at job completion.
No signing key, storage credential, tap token or AUR key belongs here.

`RELEASE_ADMIN_READ_TOKEN` remains a repository-only Administration-read
credential used by release qualification's tag-governance job and the separate
checkout-free immutable-release preflight. It is not used by Release Please
admission/start or passed to build, signing or publication jobs.
A user-owned repository cannot enable owner-enforced immutable releases, so
the supported repository `enabled=true` policy is required. PR and ordinary
qualification jobs receive neither OIDC nor publication permissions.

The archive's public contract is in `contracts/apt-archive-v1.toml`: primary
and domain-subkey fingerprints, keyring, origin, suite, architectures, validity
and retention. Preflight (`scripts/release/verify-release-hub.py`) reads the
manifests on the hub's protected main as inert data. It requires an exact match
with that contract, a Homebrew and an AUR entry for exactly what this repository
releases, and three active publication workflows. It does not execute hub code,
sign anything or request publication.

An OIDC-free, checkout-free `contents:write` recovery job lists every release
page, resolves a private draft by numeric release ID, and downloads every
asset by numeric ID before any signing job runs. Signing jobs receive only that
verified handoff and either reuse its valid historical Sigstore bundles or fail
closed. The workflow creates a metadata-only private GitHub draft, uploads
subjects and bundles by numeric release ID, and uploads `SHA256SUMS` plus its
bundle last so an interrupted partial draft remains recoverable without
changing already checksummed keyless evidence. It uses the signed deterministic
`RELEASE_NOTES.md` as both asset and
exact release body, downloads and verifies it in isolation, and publishes it
exactly once with its final status. A stable tag is published stable/latest in that one operation; a
prerelease tag is published as a non-latest prerelease. GitHub immutable
releases do not permit a later prerelease-to-stable transition, so the workflow
never attempts one.

For a stable release, package channels roll forward from the same sealed
staging bytes. The central archive fetches the public, attested `.deb` files
and exclusively owns rendering, signing, retention, refresh and storage writes.
The tools ask for it with the commit-pinned `metaneutrons/release-hub/request`
action, which follows only the run ID that GitHub returns for the dispatch.
The action does not bind that run to a hub commit: the hub's protected main is
part of the trust base. Every request job first proves the tag identity and
that the release is immutable, because the hub does not check immutability.

A separate credential-free job verifies what clients receive: the exact
primary and domain signing subkey, active key status, both Release signatures,
publication/expiry times, the complete four-index SHA-256/SHA-512 by-hash
matrix, matching compressed/uncompressed indexes and both exact candidate
packages. Retained older versions are allowed; a newer version, mixed
architecture versions or changed same-version bytes fail. Both native Linux
architectures install via an isolated signed APT source and compare all eight
installed binaries with the release candidate.

Homebrew and AUR are requested the same way, one after the other, and only
after the public APT package installed on both architectures. The hub accepts
the released `aros-tools.rb`, `PKGBUILD` and `aros-tools.SRCINFO` only with an
attestation of this release workflow at the tagged commit, compares every
archive digest, refuses downgrades and changed same-version bytes, and reads
the public result back. `aros-tools.SRCINFO` is generated from the `PKGBUILD`
in the pinned Arch image before signing, because the hub never runs one.

Merging the reviewed Release Please pull request is the single human promotion
gate. The release-start workflow creates the immutable annotated tag only after
the exact main commit passes both required workflows and admission checks.
Homebrew adds no redundant self-review ceremony:
the protected `Formula qualification` check must pass on every maintained
release host (Linux x86-64, Linux ARM64 and macOS Apple silicon). The hub
requires that check to be mandatory on the tap and merges only the qualified SHA
through GitHub's `match-head-commit` precondition. It does not compare the
tap's complete branch protection with `contracts/repository-governance-v1.toml`;
`scripts/release/verify-branch-protection.sh --repository
metaneutrons/homebrew-tap` does that on request. Do not push a follow-up commit or merge the PR manually. If
qualification or publication stops after tag creation, use an explicit dispatch
at the unchanged tag only after reviewing the recorded state. Recovery
requests the same release again; the hub renews its own branch and pull request.

Before stable exposure, a credential-free gate examines GitHub, signed APT
(including by-hash), Homebrew and AUR. A newer public version rejects the run;
an existing same version is accepted only with exact candidate bytes. The
final audit repeats the four-channel check after convergence. Prereleases never
update stable APT, Homebrew or AUR channels.

## 5. Recovery and rollback

Explicitly dispatching qualification at the exact tag accepts an existing
draft or immutable final release only when every remote asset is byte-identical
to the candidate inventory and the tag still peels to the same protected
commit. The release-start producer never retries after a tag or draft is
consumed; do not invoke it again to recover. Existing
keyless Sigstore bundles are copied only after their certificate identity and
subject verify and the freshly reproduced subject is byte-identical. A missing
bundle in an immutable release is fatal; it is never regenerated or replaced.
Repeating a channel request is harmless: the hub changes nothing once a channel
carries the released files.

Releases up to v0.6.29 have no `aros-tools.SRCINFO`. The channel recovery on
main rejects them; they can only be recovered by their own tagged workflow.

The seven-day tag window protects creation and publication of the GitHub
Release. Once that canonical immutable release exists, package-channel recovery
may continue later: every write still rechecks the tag, protected source and
complete immutable GitHub asset inventory. This is necessary for honest
roll-forward after a remote outage.

Cross-service atomic publication is impossible. GitHub is canonical and becomes
public first; APT, Homebrew and AUR are an ordered saga. A failure after any
commit point can therefore leave later channels behind. Do not delete or
rewrite successful immutable state and do not describe it as rolled back.
Rerun the exact tag to roll the remaining stages forward, record an incident if
convergence is delayed, and publish a new fixed version for a payload defect.

Channel recovery, APT refresh and damaged-index recovery belong to `metaneutrons/release-hub`.
There is no project-owned scheduled refresh or second signing key. If its
publication fails after the immutable GitHub release is public, diagnose the
exact archive run and recover there; rerunning the unchanged tools tag can
request a new archive run and must reverify all public bytes before continuing.
Do not delete or overwrite successful immutable release assets.

The initial untagged 0.1.0 PR was superseded before publication. Its pending
label was retired with an audit comment, and Release Please prepared a fresh
0.1.1 candidate including later fixes. Retiring a pending label does not mark a
version published, create or mutate a tag, or bypass review and qualification
for a later release PR. The release-start admission refuses a retired
candidate.
