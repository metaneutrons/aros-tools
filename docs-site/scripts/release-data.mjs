import { createHash } from 'node:crypto';

export const TOOL_HOSTS = [
  'x86_64-unknown-linux-gnu',
  'aarch64-unknown-linux-gnu',
  'aarch64-apple-darwin',
];
export const TOOLCHAIN_HOSTS = ['linux-x86_64', 'linux-aarch64', 'macos-aarch64'];
export const PROFILES = ['pc-x86_64', 'arm-raspi', 'rpi-aarch64', 'rv32-esp32p4'];
// Upstream's configure names of these profiles; the SDKs are named after them.
export const SDK_TARGETS = ['pc-x86_64', 'raspi-armhf', 'raspi-aarch64', 'esp32p4-riscv'];
export const TOOLCHAIN_INDEX = 'release-index.json';
const digestPattern = /^sha256:([0-9a-f]{64})$/;
const commitPattern = /^[0-9a-f]{40}$/;

function assert(condition, message) {
  if (!condition) throw new Error(`Release status: ${message}`);
}

function assetMap(release, expectedNames) {
  assert(Array.isArray(release.assets), 'assets are missing');
  const found = new Map();
  for (const asset of release.assets) {
    assert(typeof asset.name === 'string' && !found.has(asset.name), 'duplicate or unnamed asset');
    assert(Number.isSafeInteger(asset.size) && asset.size > 0, `invalid size: ${asset.name}`);
    assert(digestPattern.test(asset.digest), `missing SHA-256 digest: ${asset.name}`);
    assert(asset.state === 'uploaded', `asset not uploaded: ${asset.name}`);
    found.set(asset.name, asset);
  }
  assert(found.size === expectedNames.size, `expected ${expectedNames.size} assets, found ${found.size}`);
  for (const name of expectedNames) assert(found.has(name), `missing asset: ${name}`);
  return found;
}

function validateRelease(release, repository) {
  assert(release && !release.draft && !release.prerelease && release.immutable === true,
    `${repository} is not a stable immutable release`);
  assert(/^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(release.tag_name),
    `invalid SemVer tag for ${repository}`);
  assert(Number.isSafeInteger(release.id) && release.id > 0, `invalid release ID for ${repository}`);
  assert(!Number.isNaN(Date.parse(release.published_at)), `missing publication date for ${repository}`);
  const url = `https://github.com/metaneutrons/${repository}/releases/tag/${release.tag_name}`;
  assert(release.html_url === url, `unexpected release URL for ${repository}`);
  return { tag: release.tag_name, url, publishedAt: release.published_at };
}

function toolAssetNames(tag) {
  const version = tag.slice(1);
  const names = new Set();
  for (const host of TOOL_HOSTS) {
    const prefix = `aros-tools-${tag}-${host}`;
    for (const base of [`${prefix}.tar.gz`, `${prefix}.tar.gz.manifest.json`,
      `${prefix}.tar.gz.sha256`, `${prefix}.spdx.json`]) {
      names.add(base);
      names.add(`${base}.sigstore.json`);
    }
  }
  for (const base of ['aros-tools.rb', `aros-tools_${version}_amd64.deb`,
    `aros-tools_${version}_arm64.deb`, `aros-tools_${version}_amd64.spdx.json`,
    `aros-tools_${version}_arm64.spdx.json`, 'PKGBUILD', 'RELEASE_NOTES.md', 'SHA256SUMS',
    // v0.6.29 is the last release without the AUR package description.
    ...(tag === 'v0.6.29' ? [] : ['aros-tools.SRCINFO'])]) {
    names.add(base);
    names.add(`${base}.sigstore.json`);
  }
  return names;
}

const sha256Pattern = /^[0-9a-f]{64}$/;

function toolchainAssetNames(index) {
  const names = new Set([TOOLCHAIN_INDEX, 'SHA256SUMS', 'toolchain-provenance.sigstore.json',
    index.sources.archive]);
  for (const item of index.compilers) {
    for (const suffix of ['', '.manifest.json', '.sha256', '.spdx.json']) {
      names.add(`${item.archive}${suffix}`);
    }
  }
  for (const item of index.sdks) {
    names.add(item.archive);
    names.add(item.archive.replace(/\.tar\.xz$/, '.json'));
  }
  return names;
}

function assertMeasured(item, label) {
  assert(typeof item?.archive === 'string' && item.archive.endsWith('.tar.xz'),
    `invalid archive name: ${label}`);
  assert(sha256Pattern.test(item.sha256) && Number.isSafeInteger(item.bytes) && item.bytes > 0,
    `invalid artifact measurement: ${label}`);
}

export function buildReleaseStatus(toolsRelease, toolchainsRelease, indexBytes) {
  const tools = validateRelease(toolsRelease, 'aros-tools');
  const toolchains = validateRelease(toolchainsRelease, 'aros-toolchains');
  assetMap(toolsRelease, toolAssetNames(tools.tag));
  const indexAsset = toolchainsRelease.assets.find(asset => asset.name === TOOLCHAIN_INDEX);
  assert(indexAsset, 'toolchain index asset is missing');
  assert(indexBytes.length === indexAsset.size, 'toolchain index size differs from GitHub metadata');
  assert(`sha256:${createHash('sha256').update(indexBytes).digest('hex')}` === indexAsset.digest,
    'toolchain index digest differs from GitHub metadata');
  const index = JSON.parse(indexBytes.toString('utf8'));
  assert(index.schema === 'aros-toolchains-release-v1', 'unexpected toolchain index schema');
  assert(index.release === toolchains.tag, 'toolchain index release ID mismatch');
  assert(commitPattern.test(index.upstream?.commit)
    && commitPattern.test(index.compiler_run?.producer_commit)
    && commitPattern.test(index.compiler_run?.tools_commit), 'toolchain index has invalid commit identity');
  assert(Array.isArray(index.compilers) && Array.isArray(index.sdks),
    'toolchain index lacks its compiler or SDK list');
  const lanes = new Set();
  for (const item of index.compilers) {
    // Releases up to 0.3.0 contain GNU compilers only and do not name the family.
    const family = item.family ?? 'gnu';
    assert(['gnu', 'llvm'].includes(family), `unexpected compiler family: ${family}`);
    const lane = `${family}/${item.host}/${item.profile}`;
    assert(TOOLCHAIN_HOSTS.includes(item.host) && PROFILES.includes(item.profile),
      `unexpected toolchain lane: ${lane}`);
    assert(!lanes.has(lane), `duplicate lane: ${lane}`);
    assertMeasured(item, lane);
    assert(item.archive.startsWith('aros-toolchain-v2-')
      && item.archive.endsWith(`-${item.host}-${item.profile}.tar.xz`),
      `unexpected archive name: ${lane}`);
    lanes.add(lane);
  }
  for (const host of TOOLCHAIN_HOSTS) for (const profile of PROFILES) {
    assert(lanes.has(`gnu/${host}/${profile}`), `missing toolchain lane: ${host}/${profile}`);
  }
  for (const item of index.sdks) {
    assertMeasured(item, `SDK ${item?.target}`);
    assert(SDK_TARGETS.includes(item.target) && item.archive.endsWith(`-${item.target}.tar.xz`),
      `unexpected SDK archive: ${item.archive}`);
  }
  assertMeasured(index.sources, 'sources');
  const assets = assetMap(toolchainsRelease, toolchainAssetNames(index));
  for (const item of [...index.compilers, ...index.sdks, index.sources]) {
    const asset = assets.get(item.archive);
    assert(asset.size === item.bytes && asset.digest === `sha256:${item.sha256}`,
      `archive measurement differs from index: ${item.archive}`);
  }
  return {
    tools: { ...tools, hosts: TOOL_HOSTS },
    toolchains: { ...toolchains, hosts: TOOLCHAIN_HOSTS, profiles: PROFILES,
      sourceCommit: index.upstream.commit, producerCommit: index.compiler_run.producer_commit,
      toolsCommit: index.compiler_run.tools_commit },
  };
}
