import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import { buildReleaseStatus, PROFILES, SDK_TARGETS, TOOL_HOSTS, TOOLCHAIN_HOSTS, TOOLCHAIN_INDEX } from './release-data.mjs';

const sha = value => createHash('sha256').update(value).digest('hex');
const asset = (name, content = name) => ({ name, size: Buffer.byteLength(content),
  digest: `sha256:${sha(content)}`, state: 'uploaded' });

function fixture() {
  const toolsTag = 'v1.2.3';
  const toolchainTag = 'v1.2.4';
  const toolAssets = [];
  for (const host of TOOL_HOSTS) {
    const prefix = `aros-tools-${toolsTag}-${host}`;
    for (const name of [`${prefix}.tar.gz`, `${prefix}.tar.gz.manifest.json`,
      `${prefix}.tar.gz.sha256`, `${prefix}.spdx.json`]) {
      toolAssets.push(asset(name), asset(`${name}.sigstore.json`));
    }
  }
  for (const name of ['aros-tools.rb', 'aros-tools_1.2.3_amd64.deb',
    'aros-tools_1.2.3_arm64.deb', 'aros-tools_1.2.3_amd64.spdx.json',
    'aros-tools_1.2.3_arm64.spdx.json', 'PKGBUILD', 'aros-tools.SRCINFO', 'RELEASE_NOTES.md', 'SHA256SUMS']) {
    toolAssets.push(asset(name), asset(`${name}.sigstore.json`));
  }
  const measured = archive => ({ archive, bytes: Buffer.byteLength(archive), sha256: sha(archive) });
  const compilers = [];
  const chainAssets = [];
  for (const host of TOOLCHAIN_HOSTS) for (const profile of PROFILES) {
    const name = `aros-toolchain-v2-gcc16.2.0-binutils2.47-${host}-${profile}.tar.xz`;
    compilers.push({ ...measured(name), host, profile });
    for (const suffix of ['', '.manifest.json', '.sha256', '.spdx.json']) {
      chainAssets.push(asset(`${name}${suffix}`));
    }
  }
  // LLVM compilers may cover fewer targets than GNU.
  const llvm = 'aros-toolchain-v2-llvm23.1.0-linux-x86_64-pc-x86_64.tar.xz';
  compilers.push({ ...measured(llvm), family: 'llvm', host: 'linux-x86_64', profile: 'pc-x86_64' });
  for (const suffix of ['', '.manifest.json', '.sha256', '.spdx.json']) {
    chainAssets.push(asset(`${llvm}${suffix}`));
  }
  const sdks = SDK_TARGETS.map(target => ({ name: `aros-sdk-gcc16.2.0-${target}`, target }));
  const sources = `aros-toolchains-${toolchainTag}-sources.tar.xz`;
  const index = { schema: 'aros-toolchains-release-v1', release: toolchainTag,
    upstream: { commit: 'a'.repeat(40) },
    compiler_run: { producer_commit: 'b'.repeat(40), tools_commit: 'c'.repeat(40) },
    compilers, sdks: sdks.map(({ name, target }) => ({ ...measured(`${name}.tar.xz`), target })),
    sources: measured(sources) };
  const indexBytes = Buffer.from(JSON.stringify(index));
  for (const name of [...sdks.flatMap(({ name }) => [`${name}.tar.xz`, `${name}.json`]), sources, 'SHA256SUMS',
    'toolchain-provenance.sigstore.json']) chainAssets.push(asset(name));
  chainAssets.push(asset(TOOLCHAIN_INDEX, indexBytes));
  const release = (repository, tag_name, assets) => ({ id: 100, tag_name,
    html_url: `https://github.com/metaneutrons/${repository}/releases/tag/${tag_name}`,
    published_at: '2026-01-01T00:00:00Z', draft: false, prerelease: false,
    immutable: true, assets });
  return {
    tools: release('aros-tools', toolsTag, toolAssets),
    toolchains: release('aros-toolchains', toolchainTag, chainAssets), indexBytes,
  };
}

test('complete stable releases produce the closed host/profile matrix', () => {
  const { tools, toolchains, indexBytes } = fixture();
  const status = buildReleaseStatus(tools, toolchains, indexBytes);
  assert.equal(status.tools.tag, 'v1.2.3');
  assert.equal(status.toolchains.tag, 'v1.2.4');
  assert.deepEqual(status.toolchains.profiles, PROFILES);
  assert(!status.toolchains.profiles.includes('opensbi-riscv64'));
});

for (const field of ['draft', 'prerelease', 'immutable']) {
  test(`${field} rejects an unqualified release`, () => {
    const { tools, toolchains, indexBytes } = fixture();
    tools[field] = field !== 'immutable';
    assert.throws(() => buildReleaseStatus(tools, toolchains, indexBytes), /not a stable immutable release/);
  });
}

test('missing native archive rejects release', () => {
  const { tools, toolchains, indexBytes } = fixture();
  tools.assets = tools.assets.filter(item => !item.name.endsWith('aarch64-apple-darwin.tar.gz'));
  assert.throws(() => buildReleaseStatus(tools, toolchains, indexBytes), /expected 42 assets/);
});

test('missing AUR package description rejects release', () => {
  const { tools, toolchains, indexBytes } = fixture();
  tools.assets = tools.assets.filter(item => !item.name.startsWith('aros-tools.SRCINFO'));
  assert.throws(() => buildReleaseStatus(tools, toolchains, indexBytes), /expected 42 assets/);
});

for (const [title, change, message] of [
  ['unmeasured toolchain lane', index => { index.compilers[0].bytes = 0; }, /invalid artifact measurement/],
  ['missing toolchain lane', index => { index.compilers.shift(); }, /missing toolchain lane/],
  ['unknown index schema', index => { index.schema = 'other'; }, /unexpected toolchain index schema/],
]) {
  test(`${title} rejects release`, () => {
    const { tools, toolchains, indexBytes } = fixture();
    const index = JSON.parse(indexBytes.toString());
    change(index);
    const modified = Buffer.from(JSON.stringify(index));
    const indexAsset = toolchains.assets.find(item => item.name === TOOLCHAIN_INDEX);
    indexAsset.size = modified.length;
    indexAsset.digest = `sha256:${sha(modified)}`;
    assert.throws(() => buildReleaseStatus(tools, toolchains, modified), message);
  });
}

test('changed index bytes reject release before parsing', () => {
  const { tools, toolchains, indexBytes } = fixture();
  const modified = Buffer.from(indexBytes);
  modified[0] ^= 1;
  assert.throws(() => buildReleaseStatus(tools, toolchains, modified), /index digest/);
});

test('archive hash must match the signed release index', () => {
  const { tools, toolchains, indexBytes } = fixture();
  const item = toolchains.assets.find(entry => entry.name.endsWith('pc-x86_64.tar.xz'));
  item.digest = `sha256:${'e'.repeat(64)}`;
  assert.throws(() => buildReleaseStatus(tools, toolchains, indexBytes), /measurement differs/);
});
