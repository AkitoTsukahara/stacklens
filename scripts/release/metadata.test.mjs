import test from 'node:test'
import assert from 'node:assert/strict'
import { archive, formula, parseChecksums, versionOf } from './metadata.mjs'

const arm = 'a'.repeat(64)
const intel = 'b'.repeat(64)
const lines = [arm + '  ' + archive('arm64'), intel + '  ' + archive('x86_64')]

test('read only stable package versions', () => {
  assert.equal(versionOf('version = "1.2.3"'), '1.2.3')
  for (const invalid of ['01.2.3', '0.1', '1.2.3-rc', '1x2x3', '1.2.3";']) {
    assert.throws(() => versionOf('version = "' + invalid + '"'))
  }
})

test('pair each CPU with its digest regardless of ordering', () => {
  const sums = [...lines].reverse().join('\n') + '\n'
  assert.deepEqual(parseChecksums(sums), { arm64: arm, x86_64: intel })
  const ruby = formula(sums)
  assert.match(ruby, /^  license "MIT"$/m)
  for (const [cpu, hash] of [['arm64', arm], ['x86_64', intel]]) {
    assert.ok(ruby.includes(archive(cpu) + '"\n    sha256 "' + hash + '"'))
  }
  assert.ok(ruby.includes('bin.install_symlink libexec/"stacklens"'))
  assert.doesNotMatch(ruby, /sudo|xattr/)
})

test('reject missing, unexpected, duplicate, malformed and mismatched inputs', () => {
  const sums = lines.join('\n')
  for (const invalid of [lines[0], sums + '\n' + lines[0], sums.replace(arm, intel),
    sums.replace(arm, 'x'), sums.replace('x86_64', 'intel'), sums.replace('stacklens', '../stacklens')]) {
    assert.throws(() => formula(invalid))
  }
  for (const bad of ['888.0.1', '1.2.3"\n  system "bad']) assert.throws(() => formula(sums, bad))
})
