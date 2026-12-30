#!/usr/bin/env bash

set -euo pipefail

repository_root=${1:-.}
workflow_root="$repository_root/.github/workflows"

[[ -d "$workflow_root" && ! -L "$workflow_root" ]] || {
    printf '::error::AP7040 workflow directory is missing or unsafe: %s\n' "$workflow_root" >&2
    exit 1
}

python3 - "$workflow_root" <<'PY'
import re
import json
import sys
from pathlib import Path

root = Path(sys.argv[1])
errors: list[str] = []
action = re.compile(r"^[^/@\s]+/[^@\s]+@[0-9a-f]{40}$")
digest = re.compile(r"^[^\s]+@sha256:[0-9a-f]{64}$")
trusted_actions = {
    'Homebrew/actions/setup-homebrew',
    'actions/attest-build-provenance',
    'actions/checkout',
    'actions/configure-pages',
    'actions/create-github-app-token',
    'actions/deploy-pages',
    'actions/download-artifact',
    'actions/setup-node',
    'actions/upload-artifact',
    'actions/upload-pages-artifact',
    'github/codeql-action/analyze',
    'github/codeql-action/init',
    'googleapis/release-please-action',
    'metaneutrons/release-hub/request',
    'pnpm/action-setup',
    'sigstore/cosign-installer',
}
local_actions = root.parent / 'actions'
for path in sorted((*root.glob('*.yml'), *root.glob('*.yaml'),
                    *local_actions.rglob('action.yml'), *local_actions.rglob('action.yaml'))):
    lines = path.read_text().splitlines()
    for line_number, line in enumerate(lines, 1):
        uses_match = re.match(r"^\s*-?\s*uses:\s*([^#]+?)\s*(?:#.*)?$", line)
        if uses_match:
            value = uses_match.group(1).strip(" '\"")
            if value.startswith('./'):
                continue
            if not action.fullmatch(value):
                errors.append(
                    f'{path}:{line_number}: external action is not pinned to one full commit SHA: {value}'
                )
            elif value.rsplit('@', 1)[0] not in trusted_actions:
                errors.append(
                    f'{path}:{line_number}: external action is not in the repository trust policy: {value}'
                )
            elif value.rsplit('@', 1)[0] == 'actions/checkout':
                indentation = len(line) - len(line.lstrip())
                block: list[str] = []
                for following in lines[line_number:]:
                    stripped = following.lstrip()
                    following_indentation = len(following) - len(stripped)
                    if stripped and following_indentation <= indentation and re.match(
                        r'-\s+(?:uses|name|run):', stripped
                    ):
                        break
                    block.append(following)
                invocation = '\n'.join(block)
                if re.search(r'^\s+persist-credentials:\s*false\s*$', invocation, re.MULTILINE) is None:
                    errors.append(
                        f'{path}:{line_number}: every checkout must set persist-credentials: false'
                    )
        image_match = re.match(r"^\s*(?:container|image):\s*([^#]+?)\s*(?:#.*)?$", line)
        if image_match:
            value = image_match.group(1).strip(" '\"")
            if not value or value.startswith('${{'):
                continue
            if not digest.fullmatch(value):
                errors.append(
                    f'{path}:{line_number}: container image is not pinned to one SHA-256 digest: {value}'
                )
        if 'gh attestation verify ' in line:
            invocation = '\n'.join(lines[line_number - 1:line_number + 10])
            for flag in (
                '--signer-workflow',
                '--source-ref',
                '--source-digest',
                '--deny-self-hosted-runners',
            ):
                if flag not in invocation:
                    errors.append(
                        f'{path}:{line_number}: attestation verification omits {flag}'
                    )

    # The release contract is independent from a particular GitHub CLI
    # invocation.  Guarding these checks on a legacy command would allow a
    # workflow edit to silently remove the contract together with that
    # command, exactly when a transport migration needs the most scrutiny.
    if path.name == 'release.yml':
        jobs: dict[str, str] = {}
        in_jobs = False
        current_name: str | None = None
        current: list[str] = []
        for line in lines:
            if line == 'jobs:':
                in_jobs = True
                continue
            if not in_jobs:
                continue
            match = re.match(r'^  ([a-z0-9][a-z0-9-]*):\s*$', line)
            if match:
                if current_name is not None:
                    jobs[current_name] = '\n'.join(current)
                current_name = match.group(1)
                current = [line]
            elif current_name is not None:
                current.append(line)
        if current_name is not None:
            jobs[current_name] = '\n'.join(current)

        recovery = jobs.get('release-recovery', '')
        for required in (
            'contents: write',
            '--paginate --slurp',
            '/releases?per_page=100',
            '/releases/${release_id}/assets?per_page=100',
            'recovered-release-state',
        ):
            if required not in recovery:
                errors.append(f'{path}: release recovery omits contract marker: {required}')
        for forbidden in ('id-token: write', 'actions/checkout@'):
            if forbidden in recovery:
                errors.append(f'{path}: release recovery must not contain {forbidden}')

        whole = '\n'.join(lines)
        for required in (
            'create=(gh api --method POST',
            '--input "$RUNNER_TEMP/draft-create-request.json"',
            '2> "$create_error"',
            '--slurp --compact-output --exit-status',
            'draft creation succeeded without an exact bound response',
            'draft create response is not one exact object',
            'resolve_created_draft()',
            'for delay in 0 1 2 4 8 16 32 64 128',
            'create_exact_draft()',
            'draft creation did not yield a tag-addressable draft',
            'if [[ $(jq \'length\' "$RUNNER_TEMP/release-matches.json") == 1 ]]; then',
            'newly created draft did not become tag-addressable',
            'missing-upload-order',
            'https://uploads.github.com/repos/${GITHUB_REPOSITORY}/releases/${release_id}/assets',
            'verify-publication-channels.sh',
            '--mode preflight',
            '--mode exact',
            'RELEASE_ADMIN_READ_TOKEN',
            'release-asset-metadata.py',
            'download-release-assets.sh',
            '--max-filesize',
        ):
            if required not in whole:
                errors.append(f'{path}: hardened release workflow omits {required}')
        if '--generate-notes' in whole:
            errors.append(f'{path}: generated release notes bypass the signed deterministic body')
        for forbidden in ('gh release create', 'gh release upload', 'gh release edit'):
            if forbidden in whole:
                errors.append(
                    f'{path}: tag-addressed release mutation is forbidden: {forbidden}'
                )
        for forbidden in ('gh release download', 'read_bytes('):
            if forbidden in whole:
                errors.append(
                    f'{path}: release body retrieval bypasses bounded API metadata: {forbidden}'
                )
        # Two readers, each one env binding plus its own missing-secret check:
        # the governance job that proves protected main once before any signing,
        # and the immutable-release policy preflight. The count is pinned so the
        # Administration-scoped token cannot spread into checkout, build,
        # signing or publication, which is the isolation the release contract
        # promises.
        if whole.count('RELEASE_ADMIN_READ_TOKEN') != 4:
            errors.append(
                f'{path}: administration-read credential must occur only in two env bindings and two checks'
            )

        secret_domains = {
            'archive': ('secrets.ARCHIVE_DISPATCH_PRIVATE_KEY',),
            'r2': ('secrets.R2_ACCESS_KEY_ID', 'secrets.R2_SECRET_ACCESS_KEY'),
            'apt': ('secrets.APT_GPG_PRIVATE_KEY', 'secrets.APT_GPG_PASSPHRASE'),
            'admin': ('secrets.RELEASE_ADMIN_READ_TOKEN',),
        }
        for job_name, block in jobs.items():
            present = {
                domain
                for domain, markers in secret_domains.items()
                if any(marker in block for marker in markers)
            }
            if len(present) > 1:
                errors.append(
                    f'{path}: job {job_name} mixes secret domains: {sorted(present)}'
                )
            if 'contents: write' in block and 'id-token: write' in block:
                errors.append(
                    f'{path}: job {job_name} combines repository mutation with OIDC signing'
                )

        expected_environments = {
            'release-config-preflight': 'release',
            'archive-credential-preflight': 'apt-archive-publication',
        }
        for job_name, environment in expected_environments.items():
            block = jobs.get(job_name, '')
            measured = re.findall(r'^    environment:\s*([^\s#]+)', block, re.MULTILINE)
            if measured != [environment]:
                errors.append(
                    f'{path}: job {job_name} must bind only environment {environment}'
                )
            for required in ('trap cleanup EXIT', "trap 'exit 130' HUP INT TERM"):
                if required not in block:
                    errors.append(
                        f'{path}: secret preflight {job_name} lacks cleanup marker {required}'
                    )
            if job_name != 'release-config-preflight' and (
                "needs.release-config-preflight.result == 'success'" not in block
                or 'release-config-preflight' not in block
            ):
                errors.append(
                    f'{path}: secret preflight {job_name} can run before validated configuration'
                )
        homebrew_install = jobs.get('homebrew', '')
        metadata = jobs.get('metadata', '')
        for required in (
            'homebrew_matrix: ${{ steps.homebrew-policy.outputs.matrix }}',
            'homebrew_coverage: ${{ steps.homebrew-policy.outputs.coverage }}',
            'id: homebrew-policy', 'python3 scripts/release/homebrew-matrix.py',
            '--event "$GITHUB_EVENT_NAME" --ref-type "$GITHUB_REF_TYPE" --ref "$GITHUB_REF"',
            '--github-output "$GITHUB_OUTPUT" --github-summary "$GITHUB_STEP_SUMMARY"',
        ):
            if required not in metadata:
                errors.append(f'{path}: Homebrew release matrix policy omits {required}')
        matrix_lines = re.findall(r'^      matrix:.*$', homebrew_install, re.MULTILINE)
        if matrix_lines != ['      matrix: ${{ fromJSON(needs.metadata.outputs.homebrew_matrix) }}']:
            errors.append(f'{path}: Homebrew must consume only the validated dynamic matrix')
        if 'continue-on-error:' in metadata or 'continue-on-error:' in homebrew_install:
            errors.append(f'{path}: Homebrew policy and installation must not suppress failure')
        if "needs.metadata.result == 'success'" not in homebrew_install:
            errors.append(f'{path}: Homebrew installation must require successful matrix planning')
        for job_name in ('release-config-preflight', 'channel-preflight', 'publish'):
            condition = jobs.get(job_name, '').split('    needs:', 1)[0]
            for required in ("needs.metadata.outputs.homebrew_coverage == 'release-hosts'",
                             "needs.homebrew.result == 'success'"):
                if required not in condition:
                    errors.append(f'{path}: {job_name} must require full successful Homebrew coverage: {required}')
        policy_path = root.parent.parent / 'scripts/release/homebrew-qualification.json'
        try:
            policy = json.loads(policy_path.read_text(encoding='utf-8'))
            measured_hosts = [(row['name'], row['runner'], row['target']) for row in policy['include']]
        except (OSError, ValueError, KeyError, TypeError):
            measured_hosts = []
        if measured_hosts != [
            ('linux-x86_64', 'ubuntu-24.04', 'x86_64-unknown-linux-gnu'),
            ('linux-aarch64', 'ubuntu-24.04-arm', 'aarch64-unknown-linux-gnu'),
            ('macos-aarch64', 'macos-15', 'aarch64-apple-darwin'),
        ]:
            errors.append(f'{policy_path}: Homebrew install matrix must bind three genuine native release hosts')
        for required in (
            'verify-homebrew-install.py host', 'verify-homebrew-install.py installed',
            "brew ruby -e 'puts Hardware::CPU.arch'", '--brew-prefix "$(brew --prefix)"',
            '--target "$TARGET"', '--manifest "candidate/aros-tools-v${VERSION}-${TARGET}.tar.gz.manifest.json"',
            'bash scripts/release/prepare-homebrew-openssl.sh "$TARGET"',
            'if ! brew install --verbose "$tap/aros-tools"; then',
            'AP7322', 'brew test "$tap/aros-tools"',
        ):
            if required not in homebrew_install:
                errors.append(f'{path}: Homebrew install qualification omits {required}')
        if 'python3 scripts/release/verify-release-hub.py' not in jobs.get('archive-credential-preflight', ''):
            errors.append(f'{path}: release-hub contracts are not verified before publication')
        for job_name in ('channel-preflight', 'publication-preflight'):
            block = jobs.get(job_name, '')
            if re.search(r'^    environment:', block, re.MULTILINE):
                errors.append(f'{path}: credential-free job {job_name} binds an environment')
            if 'secrets.' in block:
                errors.append(f'{path}: credential-free job {job_name} references a secret')

release_scripts = root.parent.parent / 'scripts' / 'release'
transport_paths = [
    *sorted(root.glob('*.yml')),
    *sorted(root.glob('*.yaml')),
    *(path for path in sorted(release_scripts.glob('*.sh'))
      if path.name != 'test-release-policy.sh'),
]
for path in transport_paths:
    lines = path.read_text().splitlines()
    for line_number, line in enumerate(lines, 1):
        # YAML `container:` coverage is insufficient: a shell step can invoke
        # Docker/Podman directly and silently reintroduce a mutable image tag.
        # Treat the bounded multiline invocation as one policy unit and demand
        # a literal digest. Variable-selected images are deliberately rejected.
        if re.search(r'\b(?:docker|podman)\s+(?:[^\s]+\s+)*?(?:run|pull)\b', line):
            invocation = '\n'.join(lines[line_number - 1:line_number + 12])
            if not re.search(r'(?<![A-Za-z0-9_])[^\s"\']+@sha256:[0-9a-f]{64}(?=[\s"\']|$)', invocation):
                errors.append(
                    f'{path}:{line_number}: shell container invocation has no literal SHA-256 image digest'
                )
        # Accept long or short curl options and direct/variable URLs as an
        # invocation.  A policy that noticed only `curl --...` could be bypassed
        # with `curl -L ...` or `curl "$url"`.
        if re.search(r'''\bcurl\s+(?:--?|["'$]|https?://)''', line) is None:
            continue
        invocation = '\n'.join(lines[line_number - 1:line_number + 7])
        if 'http://127.0.0.1' in invocation:
            continue
        for flag in ("--proto '=https'", '--tlsv1.2'):
            if flag not in invocation:
                errors.append(f'{path}:{line_number}: curl transport omits {flag}')
        if '--location' in invocation and "--proto-redir '=https'" not in invocation:
            errors.append(
                f"{path}:{line_number}: redirect-following curl omits --proto-redir '=https'"
            )

# Private publication credentials are separate trust domains.  A job is the
# smallest enforceable GitHub-hosted runner boundary, so no job may combine
# two domains and every secret-bearing step must install fail-safe cleanup.
secret_patterns = {
    'apt-archive-publication': re.compile(r"\$\{\{\s*secrets\.ARCHIVE_DISPATCH_PRIVATE_KEY"),
    'apt-signing': re.compile(r"\$\{\{\s*secrets\.APT_GPG_"),
    'r2-publication': re.compile(r"\$\{\{\s*secrets\.R2_"),
    'docs-publication': re.compile(r"\$\{\{\s*secrets\.VERCEL_TOKEN"),
}

def workflow_jobs(path: Path) -> dict[str, str]:
    if not path.exists():
        return {}
    lines = path.read_text().splitlines()
    try:
        start = lines.index('jobs:') + 1
    except ValueError:
        return {}
    starts: list[tuple[str, int]] = []
    for index in range(start, len(lines)):
        match = re.fullmatch(r"  ([A-Za-z0-9_-]+):", lines[index])
        if match:
            starts.append((match.group(1), index))
    result: dict[str, str] = {}
    for position, (name, index) in enumerate(starts):
        end = starts[position + 1][1] if position + 1 < len(starts) else len(lines)
        result[name] = '\n'.join(lines[index:end])
    return result

def job_steps(job: str) -> list[str]:
    lines = job.splitlines()
    starts = [index for index, line in enumerate(lines)
              if re.match(r"^      - (?:name:|uses:)", line)]
    return [
        '\n'.join(lines[index:(starts[position + 1]
                                 if position + 1 < len(starts) else len(lines))])
        for position, index in enumerate(starts)
    ]

def declared_permissions(source: str, indent: int) -> dict[str, str] | None:
    """Read a workflow or job permissions block at its fixed YAML indentation."""
    lines = source.splitlines()
    marker = ' ' * indent + 'permissions:'
    for index, line in enumerate(lines):
        if line != marker:
            continue
        result: dict[str, str] = {}
        for following in lines[index + 1:]:
            if not following.strip() or following.lstrip().startswith('#'):
                continue
            leading = len(following) - len(following.lstrip())
            if leading <= indent:
                break
            match = re.fullmatch(r' ' * (indent + 2) + r'([a-z-]+): (none|read|write)', following)
            if match:
                result[match.group(1)] = match.group(2)
        return result
    return None

for workflow_name in ('publish-ecosystem.yml',):
    path = root / workflow_name
    if not path.exists():
        continue
    jobs = workflow_jobs(path)
    workflow_text = path.read_text()
    if 'gh release download' in workflow_text or 'read_bytes(' in workflow_text:
        errors.append(f'{path}: unbounded release body retrieval is forbidden')
    for job_name, job in jobs.items():
        domains = {name for name, pattern in secret_patterns.items() if pattern.search(job)}
        if len(domains) > 1:
            errors.append(
                f'{path}: job {job_name} combines private credential domains: '
                + ', '.join(sorted(domains))
            )
        for step in job_steps(job):
            step_domains = {name for name, pattern in secret_patterns.items()
                            if pattern.search(step)}
            if not step_domains:
                continue
            # The pinned hub action issues a token for release-hub alone, which
            # may only start workflows and is revoked at job end.
            if (step_domains == {'apt-archive-publication'} and
                'uses: metaneutrons/release-hub/request@' in step and
                '\n        run:' not in step):
                continue
            for required in (
                'trap cleanup EXIT',
                "trap 'exit 130' HUP INT TERM",
                '--kill gpg-agent',
            ):
                if required not in step:
                    errors.append(
                        f'{path}: secret-bearing step in job {job_name} lacks {required}'
                    )

publish_jobs = workflow_jobs(root / 'publish-ecosystem.yml')
release_jobs = workflow_jobs(root / 'release.yml')
if (root / 'release.yml').exists() and (root / 'publish-ecosystem.yml').exists():
    caller = release_jobs.get('ecosystem', '')
    if 'uses: ./.github/workflows/publish-ecosystem.yml' not in caller:
        errors.append(f'{root / "release.yml"}: ecosystem reusable-workflow call is missing')
    else:
        called_source = (root / 'publish-ecosystem.yml').read_text()
        called_default = declared_permissions(called_source, 0) or {}
        caller_permissions = declared_permissions(caller, 4) or {}
        rank = {'none': 0, 'read': 1, 'write': 2}
        required: dict[str, str] = {}
        for called_job in publish_jobs.values():
            for scope, level in (declared_permissions(called_job, 4) or called_default).items():
                if rank[level] > rank.get(required.get(scope, 'none'), 0):
                    required[scope] = level
        for scope, level in sorted(required.items()):
            actual = caller_permissions.get(scope, 'none')
            if rank[actual] < rank[level]:
                errors.append(
                    f'{root / "release.yml"}: ecosystem reusable-workflow token ceiling '
                    f'lacks {scope}: {level} (has {actual})'
                )
        for scope, actual in sorted(caller_permissions.items()):
            if rank[actual] > rank.get(required.get(scope, 'none'), 0):
                errors.append(
                    f'{root / "release.yml"}: ecosystem reusable-workflow token ceiling '
                    f'grants unneeded {scope}: {actual}'
                )
release_finalizer = release_jobs.get('finalize-release-please', '')
if (root / 'release.yml').exists() and release_finalizer:
    required_finalizer = (
        "needs.metadata.outputs.is_release == 'true'",
        "needs.metadata.outputs.is_stable == 'true'",
        "needs.final-audit.result == 'success'",
        'needs: [metadata, final-audit]',
        'contents: read',
        'issues: write',
        'pull-requests: read',
        'scripts/release/finalize-release-please.sh',
        'TAG: ${{ needs.metadata.outputs.tag }}',
        'SOURCE_COMMIT: ${{ needs.metadata.outputs.source_commit }}',
    )
    for required in required_finalizer:
        if required not in release_finalizer:
            errors.append(
                f'{root / "release.yml"}: Release Please finalizer omits contract marker: {required}'
            )
elif (root / 'release.yml').exists():
    errors.append(f'{root / "release.yml"}: Release Please finalizer is missing')
rp_path = root / 'release-please.yml'
if rp_path.exists():
    rp_jobs = workflow_jobs(rp_path)
    rp_job = rp_jobs.get('release-pr', '')
    required_rp = (
        "if: github.ref == 'refs/heads/main' && github.event_name != 'workflow_run'",
        'actions/create-github-app-token@acaece7d8da19e4b5d04e168913c70a76932682e',
        'client-id: ${{ vars.RELEASE_PLEASE_CLIENT_ID }}',
        'private-key: ${{ secrets.RELEASE_PLEASE_APP_PRIVATE_KEY }}',
        'GH_TOKEN: ${{ steps.app-token.outputs.token }}',
        'installation/repositories?per_page=100',
        '--paginate --slurp',
        'node scripts/release-please/published-baseline.mjs',
        'pnpm --dir scripts/release-please install --frozen-lockfile --ignore-scripts',
        'pnpm --dir scripts/release-please test',
        'pnpm/action-setup@73e46992e05b19abd31f2f3c20e0e7370d762115',
        'scripts/validate-version-contract.py',
    )
    for marker in required_rp:
        if marker not in rp_job:
            errors.append(f'{rp_path}: missing Release Please App contract: {marker}')
    if re.findall(r'^    environment:\s*([^\s#]+)', rp_job, re.MULTILINE) != ['release-please']:
        errors.append(f'{rp_path}: Release Please PR job must bind only environment release-please')
    for field, value in (('owner', 'metaneutrons'), ('repositories', 'aros-tools')):
        if re.findall(rf'^\s+{field}:\s*([^\n]+)', rp_job, re.MULTILINE) != [value]:
            errors.append(f'{rp_path}: Release Please App target must be exactly {field}: {value}')
    if re.findall(r'^\s+(permission-[\w-]+):\s*(\S+)', rp_job, re.MULTILINE) != [
        ('permission-contents', 'write'), ('permission-pull-requests', 'write'),
    ]:
        errors.append(f'{rp_path}: Release Please App must request only Contents and Pull requests write')
    for forbidden in ('github.token', 'secrets.GITHUB_TOKEN', 'skip-token-revoke',
                      'gh workflow run', 'actions: write', 'issues: write',
                      'googleapis/release-please-action@'):
        if forbidden in rp_job:
            errors.append(f'{rp_path}: forbidden Release Please credential or duplicate dispatch: {forbidden}')
    if set(re.findall(r'secrets\.([A-Z_]+)', rp_job)) != {'RELEASE_PLEASE_APP_PRIVATE_KEY'}:
        errors.append(f'{rp_path}: Release Please must use only its own private key')
    if declared_permissions(rp_job, 4) != {'contents': 'read'}:
        errors.append(f'{rp_path}: Release Please PR job must retain contents-read-only job permissions')

    release_admission = rp_jobs.get('release-admission', '')
    required_admission = (
        "if: github.ref == 'refs/heads/main' && github.event_name != 'push'",
        'ready: ${{ steps.admission.outputs.ready }}',
        'candidate: ${{ steps.admission.outputs.candidate }}',
        'ref: main',
        'persist-credentials: false',
        'GH_TOKEN: ${{ github.token }}',
        'trap cleanup EXIT',
        "trap 'exit 130' HUP INT TERM",
        'python3 scripts/release/release-automation.py admit',
        '--output "$RUNNER_TEMP/release-admission.json" --github-output "$GITHUB_OUTPUT"',
    )
    for marker in required_admission:
        if marker not in release_admission:
            errors.append(f'{rp_path}: release-admission contract is missing {marker}')
    if re.findall(r'^    environment:\s*([^\s#]+)', release_admission, re.MULTILINE) != ['release']:
        errors.append(f'{rp_path}: release-admission contract is missing environment: release')
    if re.findall(r'^\s+ref:\s*([^\s#]+)', release_admission, re.MULTILINE) != ['main']:
        errors.append(f'{rp_path}: release-admission must check out only protected main')
    if declared_permissions(release_admission, 4) != {
        'contents': 'read', 'pull-requests': 'read', 'actions': 'read',
    }:
        errors.append(
            f'{rp_path}: release-admission must request exactly Contents, Pull requests and Actions read'
        )
    if 'secrets.' in release_admission or 'GOVERNANCE_TOKEN' in release_admission:
        errors.append(f'{rp_path}: release-admission must use only its read-only job token, without secrets')
    for forbidden in ('actions/create-github-app-token@', 'googleapis/release-please-action@',
                      'gh workflow run', 'git push ', 'issues: write', 'contents: write',
                      'pull-requests: write', 'actions: write'):
        if forbidden in release_admission:
            errors.append(f'{rp_path}: release-admission must remain read-only: {forbidden}')

    release_start = rp_jobs.get('release-start', '')
    ready_guard = "if: github.ref == 'refs/heads/main' && github.event_name != 'push' && needs.release-admission.outputs.ready == 'true'"
    required_start = (
        'needs: release-admission',
        ready_guard,
        'ref: main',
        'persist-credentials: false',
        'GH_TOKEN: ${{ github.token }}',
        'ADMISSION_JSON: ${{ needs.release-admission.outputs.candidate }}',
        'python3 scripts/release/release-automation.py recheck',
        '--output "$RUNNER_TEMP/release-admission.json"',
        'id: candidate',
        'googleapis/release-please-action@27f1e904f8f8f51ba798e71484ab92895a74d0dc',
        'token: ${{ github.token }}',
        'skip-github-pull-request: true',
        'skip-github-release: false',
        'skip-labeling: true',
        'RP_CREATED: ${{ steps.candidate.outputs.release_created }}',
        'RP_TAG: ${{ steps.candidate.outputs.tag_name }}',
        'RP_SHA: ${{ steps.candidate.outputs.sha }}',
        'RP_ID: ${{ steps.candidate.outputs.id }}',
        'RP_VERSION: ${{ steps.candidate.outputs.version }}',
        'python3 scripts/release/release-automation.py start',
        '--admission "$RUNNER_TEMP/release-admission.json"',
    )
    for marker in required_start:
        if marker not in release_start:
            errors.append(f'{rp_path}: release-start contract is missing {marker}')
    if re.findall(r'^    environment:\s*([^\s#]+)', release_start, re.MULTILINE) != ['release-please']:
        errors.append(f'{rp_path}: release-start must bind only environment release-please')
    if re.findall(r'^\s+ref:\s*([^\s#]+)', release_start, re.MULTILINE) != ['main']:
        errors.append(f'{rp_path}: release-start must check out only protected main')
    if 'python3 scripts/release/release-automation.py admit' in release_start:
        errors.append(f'{rp_path}: release-start must consume and recheck read-only admission output')
    if re.search(r'^        if:', release_start, re.MULTILINE):
        errors.append(f'{rp_path}: release-start steps must rely on the job-level ready gate')
    recheck_position = release_start.find('python3 scripts/release/release-automation.py recheck')
    candidate_position = release_start.find('googleapis/release-please-action@')
    start_position = release_start.find('python3 scripts/release/release-automation.py start')
    if not (0 <= recheck_position < candidate_position < start_position):
        errors.append(f'{rp_path}: release-start must recheck admission before Release Please and tag start')
    if declared_permissions(release_start, 4) != {
        'contents': 'write', 'pull-requests': 'write', 'actions': 'write',
    }:
        errors.append(
            f'{rp_path}: release-start must request exactly Contents, Pull requests and Actions write'
        )
    for forbidden in ('actions/create-github-app-token@', 'gh workflow run', 'git push '):
        if forbidden in release_start:
            errors.append(f'{rp_path}: release-start bypasses its single adapter: {forbidden}')
    if re.search(r'\bsecrets\.', release_start):
        errors.append(f'{rp_path}: release-start must not access repository secrets')

    trigger = rp_path.read_text().split('\npermissions:', 1)[0]
    for marker in ('workflow_run:', 'workflows: [Workspace CI, CodeQL]',
                   'types: [completed]', 'branches: [main]'):
        if marker not in trigger:
            errors.append(f'{rp_path}: release-start trigger is missing {marker}')
    if re.search(r'^  pull_request:', trigger, re.MULTILINE):
        errors.append(f'{rp_path}: Release Please must not run on pull requests')
    release_path = root / 'release.yml'
    if release_path.exists():
        release_trigger = release_path.read_text().split('\npermissions:', 1)[0]
        if re.search(r'^  push:', release_trigger, re.MULTILINE) or 'tags:' in release_trigger:
            errors.append(
                f'{release_path}: release-start must be the only production qualification producer'
            )
        if 'workflow_dispatch:' not in release_trigger:
            errors.append(f'{release_path}: explicit recovery dispatch is missing')

# Every release-reference verification states its mode. Identity is re-proved at
# each stage with the workflow token; governance reads the Administration-scoped
# contract and must happen exactly once, before anything is signed. An
# invocation without a mode is refused by the script itself, but catching it
# here fails at review time rather than on an immutable tag.
governance_modes = 0
verifies_release_ref = False
for path in (*root.glob('*.yml'), *root.glob('*.yaml')):
    text = path.read_text()
    for invocation in re.finditer(r'verify-release-ref\.sh"?(?P<rest>[^\n]*)', text):
        verifies_release_ref = True
        rest = invocation.group('rest')
        if '--mode identity' in rest:
            continue
        if '--mode governance' in rest:
            governance_modes += 1
            continue
        errors.append(
            f'{path}: release-reference verification states no mode: '
            'use --mode identity, or --mode governance exactly once'
        )
# Only assert the single reader where release-reference verification exists at
# all; policy fixtures scan workflow sets that contain none of it.
if verifies_release_ref and governance_modes != 1:
    errors.append(
        f'{root}: governance verification must occur exactly once, found {governance_modes}'
    )

for path in (*root.glob('*.yml'), *root.glob('*.yaml')):
    for foreign in ('HOMEBREW_TAP_TOKEN', 'PACKAGE_PUBLISH_TOKEN',
                    'secrets.HOMEBREW_APP_', 'secrets.AUR_'):
        if foreign in path.read_text():
            errors.append(f'{path}: channel credentials belong to release-hub: {foreign}')

docs_jobs = workflow_jobs(root / 'docs.yml')
docs_build = docs_jobs.get('build', '')
docs_deploy = docs_jobs.get('deploy', '')
if docs_jobs:
    if 'secrets.' in docs_build or re.search(r'^    environment:', docs_build, re.MULTILINE):
        errors.append(f'{root / "docs.yml"}: documentation build must remain credential-free')
    if docs_deploy.count('secrets.VERCEL_TOKEN') != 1 or docs_deploy.count('secrets.') != 1:
        errors.append(
            f'{root / "docs.yml"}: deploy must receive only one Vercel documentation secret'
        )
    for required in (
        'vercel deploy --prebuilt --prod',
        'unset VERCEL_TOKEN',
        'trap cleanup EXIT',
        "trap 'exit 130' HUP INT TERM",
        'https://aros.metaneutrons.cc/aros-tools/',
    ):
        if required not in docs_deploy:
            errors.append(f'{root / "docs.yml"}: deploy omits contract marker: {required}')
    for forbidden in ('contents: write', 'id-token: write', 'secrets.R2_'):
        if forbidden in docs_deploy:
            errors.append(f'{root / "docs.yml"}: deploy must not contain {forbidden}')
# Each channel is one request, in this order: a package that does not install
# must stop the later channels.
if (root / 'publish-ecosystem.yml').exists():
    source_path = root / 'publish-ecosystem.yml'
    for job_name, dependency in (('apt', 'recovery'), ('homebrew', 'apt-install'), ('aur', 'homebrew')):
        job = publish_jobs.get(job_name, '')
        if re.findall(r'^    needs: (.+)$', job, re.MULTILINE) != [dependency]:
            errors.append(f'{source_path}: job {job_name} must wait for exactly {dependency}')
        if re.search(r'^    if:|continue-on-error:', job, re.MULTILINE):
            errors.append(f'{source_path}: job {job_name} must not bypass an earlier channel')
        request = job.find('uses: metaneutrons/release-hub/request@')
        for required in ('scripts/release/verify-release-ref.sh --mode identity', '.immutable == true'):
            if not 0 <= job.find(required) < request:
                errors.append(f'{source_path}: job {job_name} requests without first checking {required}')
        for required in (f'          channel: {job_name}\n', '          project: aros-tools\n',
                         '          tag: ${{ inputs.tag }}\n',
                         '          client-id: ${{ vars.ARCHIVE_DISPATCH_CLIENT_ID }}\n'):
            if required not in job[max(request, 0):] + '\n':
                errors.append(f'{source_path}: job {job_name} request omits {required.strip()}')
expected_domains = {
    ('docs.yml', 'build'): set(),
    ('docs.yml', 'deploy'): {'docs-publication'},
    ('publish-ecosystem.yml', 'apt'): {'apt-archive-publication'},
    ('publish-ecosystem.yml', 'homebrew'): {'apt-archive-publication'},
    ('publish-ecosystem.yml', 'aur'): {'apt-archive-publication'},
}
for (workflow_name, job_name), expected in expected_domains.items():
    workflow_path = root / workflow_name
    if not workflow_path.exists():
        continue
    jobs = {
        'docs.yml': docs_jobs,
        'publish-ecosystem.yml': publish_jobs,
    }[workflow_name]
    job = jobs.get(job_name)
    if job is None:
        errors.append(f'{root / workflow_name}: required isolated job is missing: {job_name}')
        continue
    measured = {name for name, pattern in secret_patterns.items() if pattern.search(job)}
    if measured != expected:
        errors.append(
            f'{root / workflow_name}: job {job_name} credential domain is '
            f'{sorted(measured)}, expected {sorted(expected)}'
        )

expected_environments = {
    ('docs.yml', 'deploy'): 'docs-publication',
    ('publish-ecosystem.yml', 'apt'): 'apt-archive-publication',
    ('publish-ecosystem.yml', 'homebrew'): 'apt-archive-publication',
    ('publish-ecosystem.yml', 'aur'): 'apt-archive-publication',
}
for (workflow_name, job_name), environment in expected_environments.items():
    workflow_path = root / workflow_name
    if not workflow_path.exists():
        continue
    jobs = {
        'docs.yml': docs_jobs,
        'publish-ecosystem.yml': publish_jobs,
    }[workflow_name]
    job = jobs.get(job_name, '')
    if f'    environment: {environment}' not in job:
        errors.append(
            f'{workflow_path}: job {job_name} must use isolated environment {environment}'
        )

credential_free_jobs = {
    ('docs.yml', 'build'),
    ('publish-ecosystem.yml', 'apt-verify'),
    ('publish-ecosystem.yml', 'apt-install'),
}
for workflow_name, job_name in credential_free_jobs:
    workflow_path = root / workflow_name
    if not workflow_path.exists():
        continue
    jobs = {
        'docs.yml': docs_jobs,
        'publish-ecosystem.yml': publish_jobs,
    }[workflow_name]
    job = jobs.get(job_name, '')
    if re.search(r'^    environment:', job, re.MULTILINE):
        errors.append(
            f'{workflow_path}: credential-free job {job_name} must not enter an environment'
        )

# Project publication must never regain the central archive's private keys or
# storage permissions, even if a new job happens to isolate those credentials.
for path in sorted(root.glob('*.yml')):
    source = path.read_text()
    for forbidden in ('secrets.APT_GPG_', 'secrets.R2_'):
        if forbidden in source:
            errors.append(f'{path}: central archive credential is forbidden here: {forbidden}')
if (root / 'refresh-apt-metadata.yml').exists():
    errors.append('tools-owned APT refresh must not coexist with the central archive')

if errors:
    for error in errors:
        print(f'::error::{error}', file=sys.stderr)
    raise SystemExit(1)
print(f'validated trusted immutable action and container references in {root}')
PY
