#!/usr/bin/env bash
set -euo pipefail

repository_root=${1:-.}
python3 - "$repository_root" <<'PY'
import re
import sys
from pathlib import Path

root = Path(sys.argv[1])
workflows = root / '.github/workflows'
errors = []
texts = {}
for name in ('release.yml', 'publish-ecosystem.yml'):
    path = workflows / name
    if not path.is_file() or path.is_symlink():
        errors.append(f'{name}: missing regular workflow')
    else:
        texts[name] = path.read_text()
if (workflows / 'refresh-apt-metadata.yml').exists():
    errors.append('tools-owned APT refresh remains; the central archive owns refresh')

for name, text in texts.items():
    for forbidden in (
        'secrets.APT_GPG_', 'secrets.R2_', 'environment: apt-signing',
        'environment: apt-publication', 'build-apt-repository.sh',
        'download-verify-apt-publication.sh', 'dists/stable',
    ):
        if forbidden in text:
            errors.append(f'{name}: obsolete archive ownership: {forbidden}')

def block(text, name):
    match = re.search(rf'(?ms)^  {re.escape(name)}:\n.*?(?=^  [a-z][a-z0-9-]*:\n|\Z)', text)
    return match.group() if match else ''

preflight = block(texts.get('release.yml', ''), 'archive-credential-preflight')
for marker in (
    'environment: apt-archive-publication',
    'actions/create-github-app-token@acaece7d8da19e4b5d04e168913c70a76932682e',
    'client-id: ${{ vars.ARCHIVE_DISPATCH_CLIENT_ID }}',
    'private-key: ${{ secrets.ARCHIVE_DISPATCH_PRIVATE_KEY }}',
    'owner: metaneutrons', 'repositories: release-hub',
    'permission-actions: write', 'permission-contents: read',
    'python3 scripts/release/verify-release-hub.py',
):
    if marker not in preflight:
        errors.append(f'release.yml/archive-credential-preflight: missing scoped request contract: {marker}')
permissions = re.findall(r'^          permission-([a-z-]+): ([a-z]+)$', preflight, re.M)
if sorted(permissions) != [('actions', 'write'), ('contents', 'read')]:
    errors.append('release.yml/archive-credential-preflight: archive App token has excess permissions')
if 'skip-token-revoke' in preflight:
    errors.append('release.yml/archive-credential-preflight: ephemeral token revocation may not be disabled')
request = block(texts.get('publish-ecosystem.yml', ''), 'apt')
for marker in (
    'environment: apt-archive-publication', 'uses: metaneutrons/release-hub/request@',
    'channel: apt\n', 'project: aros-tools\n',
):
    if marker not in request:
        errors.append(f'publish-ecosystem.yml/apt: missing scoped request contract: {marker.strip()}')

publication = texts.get('publish-ecosystem.yml', '')
for name, dependency in (('apt-verify', 'apt'), ('apt-install', 'apt-verify')):
    text = block(publication, name)
    for marker in (f'needs: {dependency}', 'verify-central-apt.py --mode exact',
                   '--candidate-dir candidate'):
        if marker not in text:
            errors.append(f'{name}: missing public consumer gate: {marker}')
    if 'secrets.' in text or re.search(r'^    environment:', text, re.M):
        errors.append(f'{name}: public verification must remain credential-free')
install = block(publication, 'apt-install')
for marker in (
    'sourceparts="$apt_root/system-sources"',
    '/etc/apt/sources.list.d/ubuntu.sources',
    'AP7233 no Ubuntu dependency source is available on this runner',
    'Dir::Etc::sourcelist="$archive_source"',
    'Dir::Etc::sourceparts="$sourceparts"',
    'Dir::State::lists="$lists"',
    'Dir::Cache::archives="$archives"',
    'Signed-By: %s',
):
    if marker not in install:
        errors.append(f'apt-install: missing isolated dependency-resolution contract: {marker}')
for forbidden in (
    'Dir::Etc::sourceparts=-',
    '/etc/apt/sources.list.d/aros-tools.sources',
    '/usr/share/keyrings/$keyring',
):
    if forbidden in install:
        errors.append(f'apt-install: host APT state mutation or dependency isolation failure: {forbidden}')
if 'verify-release-ref.sh' not in block(publication, 'apt') or '.immutable == true' not in block(publication, 'apt'):
    errors.append('central dispatch must follow immutable source-release validation')
if errors:
    for error in errors:
        print(f'::error::AP7238 {error}', file=sys.stderr)
    raise SystemExit(1)
print('validated central APT ownership, scoped dispatch and credential-free consumer gates')
PY
