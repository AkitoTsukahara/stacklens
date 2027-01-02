import test from 'node:test'
import assert from 'node:assert/strict'
import { checkRelease, checkRun, nextFormula, waitForRelease } from './ship.mjs'
import { version } from './metadata.mjs'

test('require the selected main commit and every matrix job before publishing', () => {
  const jobs = ['provenance', 'package (macos-15, arm64)', 'package (macos-15-intel, x86_64)',
    'verify (macos-15, arm64)', 'verify (macos-15-intel, x86_64)',
    'verify (macos-26, arm64)', 'verify (macos-26-intel, x86_64)'].map(name => ({ name, conclusion: 'success' }))
  const run = { head_sha: 'a', head_branch: 'main', path: '.github/workflows/release.yml',
    event: 'workflow_dispatch', conclusion: 'success', jobs }
  checkRun(run, 'a', false)
  for (const patch of [{ head_sha: 'b' }, { head_branch: 'fork' }, { path: 'other' },
    { event: 'pull_request' }, { conclusion: 'cancelled' }, { jobs: jobs.slice(1) }, { jobs: jobs.slice(0, -1) }]) {
    assert.throws(() => checkRun({ ...run, ...patch }, 'a', false))
  }
  const live = { ...run, jobs: [...jobs.slice(3), { name: 'package', conclusion: 'skipped' }] }
  checkRun(live, 'a', true)
  assert.throws(() => checkRun(live, 'a', false))
  assert.throws(() => checkRun(run, 'a', true))
})

test('only fill missing draft files, never overwrite any asset', () => {
  const existing = { target_commitish: 'a', assets: [{ name: 'one', state: 'uploaded', digest: 'sha256:123' }] }
  const hashes = { one: '123', two: '456' }
  assert.deepEqual(checkRelease({ ...existing, draft: true }, 'a', hashes), ['two'])
  assert.deepEqual(checkRelease(existing, 'a', { one: '123' }), [])
  assert.throws(() => checkRelease(existing, 'a', hashes))
  assert.throws(() => checkRelease(existing, 'b', hashes))
  assert.throws(() => checkRelease({ ...existing, draft: true }, 'a', { one: '789' }))
  assert.throws(() => checkRelease(existing, 'a', { other: '123' }))
})

test('an identical formula is a no-op, changed or newer releases are protected', () => {
  const current = '  version "' + version + '"'
  assert.equal(nextFormula(undefined, current), true)
  assert.equal(nextFormula(current, current), false)
  assert.equal(nextFormula('  version "0.0.1"', current), true)
  for (const old of [current + '\nchanged', '  version "500.0.1"', 'bad']) {
    assert.throws(() => nextFormula(old, current))
  }
})

test('retry only missing reads, with a fixed deadline and a candidate-specific resume command', async () => {
  const expected = { sha: 'a', id: '123', body: 'notes', hashes: { one: '123' } }
  const draft = { target_commitish: 'a', draft: true, body: 'notes', assets: [] }
  const ready = { ...draft, assets: [{ name: 'one', state: 'uploaded', digest: 'sha256:123' }] }
  const delays = []
  const pause = ms => delays.push(ms)
  const read = (get, complete = true) => waitForRelease(get, expected, complete, pause)
  assert.deepEqual((await read(() => draft, false)).missing, ['one'])
  assert.deepEqual((await read(() => ready)).missing, [])
  await assert.rejects(read(() => ({ ...draft, body: 'other' })), /notes/)
  await assert.rejects(read(() => ({ ...draft, target_commitish: 'b' })), /another commit/)
  await assert.rejects(read(() => { throw Error('network') }), /network/)
  assert.deepEqual(delays, [])
  const sequence = [undefined, draft, ready]
  assert.equal((await read(() => sequence.shift())).release, ready)
  assert.deepEqual(delays, [1000, 2000])
  delays.length = 0
  await assert.rejects(read(() => draft), /--publish v[\d.]+ 123/)
  assert.equal(delays.reduce((sum, ms) => sum + ms, 0), 30000)
})
