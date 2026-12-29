'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const {packageVersion, lockVersion, checkTag, checkAssets, pluginNotes} = require('./release-check.cjs');

const cargo = '[package]\nname = "preagent"\nversion = "0.1.0"\n\n[dependencies]\n';
const locked = 'version = 3\n\n[[package]]\nname = "preagent"\nversion = "0.1.0"\n';

test('release tags must match Cargo.toml and Cargo.lock exactly', () => {
  assert.equal(packageVersion(cargo), '0.1.0');
  assert.equal(lockVersion(locked), '0.1.0');
  assert.equal(checkTag('v0.1.0', cargo, locked), '0.1.0');
  for (const tag of ['v0.1.1', 'v0.1', 'v0.1.0-extra', '0.1.0', 'v0.1.0; echo unsafe']) {
    assert.throws(() => checkTag(tag, cargo, locked));
  }
  assert.throws(() => checkTag('v0.1.0', cargo, locked.replace('0.1.0', '0.2.0')));
  assert.throws(() => checkTag('v0.1.0', cargo.replace('version = "0.1.0"', ''), locked));
});

function fixture(t) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'preagent-release-check-'));
  t.after(() => fs.rmSync(directory, {recursive: true, force: true}));
  const tag = 'v0.1.0';
  for (const platform of ['Linux-X64', 'Windows-X64', 'macOS-ARM64']) {
    const file = 'preagent-' + tag + '-' + platform + '.tar.gz';
    const bytes = Buffer.from('test-archive-' + platform);
    const sha = crypto.createHash('sha256').update(bytes).digest('hex');
    fs.writeFileSync(path.join(directory, file), bytes);
    fs.writeFileSync(path.join(directory, file + '.sha256'), sha + '  ' + file + '\n');
  }
  return directory;
}

test('publish gate requires a complete exact three-platform asset set', t => {
  const directory = fixture(t);
  assert.equal(checkAssets(directory, 'v0.1.0').length, 6);
  const filename = 'preagent-v0.1.0-Windows-X64.tar.gz.sha256';
  fs.unlinkSync(path.join(directory, filename));
  assert.throws(() => checkAssets(directory, 'v0.1.0'), /incomplete or unexpected/);
});

test('publish gate rejects corrupted archives and incorrect checksum filenames', t => {
  const directory = fixture(t);
  const archive = path.join(directory, 'preagent-v0.1.0-Linux-X64.tar.gz');
  fs.appendFileSync(archive, 'corrupted');
  assert.throws(() => checkAssets(directory, 'v0.1.0'), /checksum mismatch/);
  const bytes = fs.readFileSync(archive);
  const hash = crypto.createHash('sha256').update(bytes).digest('hex');
  fs.writeFileSync(archive + '.sha256', hash + '  other.tar.gz\n');
  assert.throws(() => checkAssets(directory, 'v0.1.0'), /checksum mismatch/);
});

test('publish gate rejects extra assets and empty archives', t => {
  const directory = fixture(t);
  fs.writeFileSync(path.join(directory, 'unexpected.txt'), 'not allowed');
  assert.throws(() => checkAssets(directory, 'v0.1.0'), /incomplete or unexpected/);
  fs.unlinkSync(path.join(directory, 'unexpected.txt'));
  fs.writeFileSync(path.join(directory, 'preagent-v0.1.0-macOS-ARM64.tar.gz'), '');
  assert.throws(() => checkAssets(directory, 'v0.1.0'), /empty/);
});

const commit = 'a'.repeat(40);
const other = 'b'.repeat(40);
const pluginFiles = ['integrations/opencode/package.json', 'integrations/opencode/session.mjs'];

function pluginFixture(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'preagent-plugin-notes-'));
  t.after(() => fs.rmSync(root, {recursive: true, force: true}));
  fs.writeFileSync(path.join(root, 'Cargo.toml'), cargo);
  fs.writeFileSync(path.join(root, 'Cargo.lock'), locked);
  fs.mkdirSync(path.join(root, 'integrations/opencode'), {recursive: true});
  const blobs = new Map([[pluginFiles[0], Buffer.from('abc')], [pluginFiles[1], Buffer.from('xyz')]]);
  for (const [file, bytes] of blobs) fs.writeFileSync(path.join(root, file), bytes);
  const state = {head: commit, remote: commit + '\trefs/tags/v0.1.0\n', mode: '100644'};
  const git = args => {
    if (args[0] === 'rev-parse') return Buffer.from(state.head + '\n');
    if (args[0] === 'ls-remote') {
      assert.deepEqual(args, ['ls-remote', '--exit-code', 'origin', 'refs/tags/v0.1.0', 'refs/tags/v0.1.0^{}']);
      return Buffer.from(state.remote);
    }
    if (args[0] === 'ls-tree') {
      assert.equal(args[1], commit);
      return Buffer.from(state.mode + ' blob ' + other + '\t' + args[3] + '\n');
    }
    assert.deepEqual(args.slice(0, 2), ['cat-file', 'blob']);
    assert.ok(args[2].startsWith(commit + ':'));
    return blobs.get(args[2].slice(commit.length + 1));
  };
  return {root, state, notes: (tag = 'v0.1.0', sha = commit) => pluginNotes(root, tag, sha, git)};
}

test('plugin notes pin both raw files and the full commit for lightweight and annotated tags', t => {
  const {state, notes} = pluginFixture(t);
  const expected = [
    '### Optional OpenCode plugin', '', 'Source: `v0.1.0` at `' + commit + '`.',
    'SHA-256 of the extracted files:', '',
    '- `integrations/opencode/package.json` — `ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad`',
    '- `integrations/opencode/session.mjs` — `3608bca1e44ea6c4d268eb6db02260269892c0b42b86bbf1e77a6fa16c3c9282`',
    '',
  ].join('\n');
  assert.equal(notes(), expected);
  state.remote = other + '\trefs/tags/v0.1.0\n' + commit + '\trefs/tags/v0.1.0^{}\n';
  assert.equal(notes(), expected);
});

test('plugin notes reject the wrong checkout, tag, version or remote identity', t => {
  const {state, notes} = pluginFixture(t);
  assert.throws(() => notes('v0.1.1'), /does not match Cargo.toml/);
  assert.throws(() => notes('v0.1.0', other), /HEAD/);
  assert.throws(() => notes('v0.1.0', commit.slice(0, 7)), /HEAD/);
  state.head = other;
  assert.throws(() => notes(), /HEAD/);
  state.head = commit;
  for (const remote of [
    other + '\trefs/tags/v0.1.0\n',
    commit + '\trefs/tags/v0.1.0\n' + other + '\trefs/tags/v0.1.0^{}\n',
    commit + '\trefs/tags/v0.1.0^{}\n',
    commit + '\trefs/tags/v0.1.0\n' + commit + '\trefs/tags/v0.1.0\n',
    commit + '\trefs/tags/v0.1.1\n',
  ]) {
    state.remote = remote;
    assert.throws(() => notes(), /remote release tag/);
  }
});

test('plugin notes reject missing, altered, swapped and symlinked files', t => {
  const {root, state, notes} = pluginFixture(t);
  const [manifest, adapter] = pluginFiles.map(file => path.join(root, file));
  for (const file of [manifest, adapter]) {
    const original = fs.readFileSync(file);
    fs.unlinkSync(file);
    assert.throws(() => notes(), /ENOENT/);
    fs.writeFileSync(file, Buffer.concat([original, Buffer.from('\n')]));
    assert.throws(() => notes(), /differs from release commit/);
    fs.writeFileSync(file, original);
  }
  fs.writeFileSync(manifest, 'xyz');
  fs.writeFileSync(adapter, 'abc');
  assert.throws(() => notes(), /differs from release commit/);
  fs.writeFileSync(manifest, 'abc');
  fs.writeFileSync(adapter, 'xyz');
  state.mode = '120000';
  assert.throws(() => notes(), /regular file/);
  state.mode = '100644';
  if (process.platform === 'win32') {
    // File symlinks require an optional Windows privilege.
    const lstat = fs.lstatSync;
    t.mock.method(fs, 'lstatSync', file => file === adapter ? {isFile: () => false} : lstat(file));
  } else {
    fs.renameSync(adapter, adapter + '.real');
    fs.symlinkSync(adapter + '.real', adapter);
  }
  assert.throws(() => notes(), /regular file/);
});

test('plugin notes reject a linked parent even when the file bytes match', t => {
  const {root, notes} = pluginFixture(t);
  const directory = path.join(root, 'integrations/opencode');
  fs.renameSync(directory, directory + '.real');
  fs.symlinkSync(directory + '.real', directory, process.platform === 'win32' ? 'junction' : 'dir');
  assert.throws(() => notes(), /real directory/);
});
