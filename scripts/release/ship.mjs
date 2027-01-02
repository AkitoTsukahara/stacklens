// Maintainer CLI. Never expose cross-repository credentials to a build or a PR.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { architectures, archive, formula, repository, version } from './metadata.mjs'

const tag = 'v' + version
const tap = 'AkitoTsukahara/homebrew-stacklens'
const base = 'https://github.com/' + repository
const workflow = '.github/workflows/release.yml'
const files = architectures.map(cpu => archive(cpu))
const assets = [...files, 'SHA256SUMS']
const digest = path => createHash('sha256').update(readFileSync(path)).digest('hex')
const execute = (command, args, input) =>
  execFileSync(command, args, { encoding: 'utf8', input, stdio: ['pipe', 'pipe', 'inherit'] }).trim()
const gh = (...args) => execute('gh', [...args, '-R', repository])
const api = path => JSON.parse(execute('gh', ['api', 'repos/' + path]))
const git = (...args) => execute('git', args)

function requireThat(ok, message) {
  if (!ok) throw Error(message)
}

export function checkRun(run, sha, published) {
  requireThat(run.head_sha === sha && run.head_branch === 'main' && run.path === workflow &&
    run.event === 'workflow_dispatch' && run.conclusion === 'success', 'Unverified workflow or source')
  const names = ['macos-15, arm64', 'macos-15-intel, x86_64', 'macos-26, arm64', 'macos-26-intel, x86_64']
  const required = names.map(name => 'verify (' + name + ')')
  if (!published) required.push('provenance', ...names.slice(0, 2).map(name => 'package (' + name + ')'))
  else requireThat(run.jobs.some(j => j.name === 'package' && j.conclusion === 'skipped'), 'Expected public check')
  for (const name of required) {
    requireThat(run.jobs.some(j => j.name === name && j.conclusion === 'success'), 'Missing check: ' + name)
  }
}

function checkMain(sha) {
  requireThat(api(repository + '/commits/main').sha === sha, 'main moved')
  const ci = api(repository + '/actions/workflows/check.yml/runs?branch=main&event=push&head_sha=' + sha)
  requireThat(ci.workflow_runs[0]?.conclusion === 'success', 'Wait for successful main CI')
}

function verify(sha, published, resume) {
  const url = resume ? base + '/actions/runs/' + resume :
    gh('workflow', 'run', 'release.yml', '--ref', 'main', '-f', 'published=' + published)
  console.log(published ? 'Public verification' : 'Candidate', url)
  const id = url.match(/\/runs\/(\d+)$/)?.[1]
  requireThat(id, 'Use the Actions run ID to resume')
  const path = repository + '/actions/runs/' + id
  if (api(path).status !== 'completed') {
    execFileSync('gh', ['run', 'watch', id, '-R', repository, '--interval', '30', '--exit-status'],
      { stdio: ['ignore', 'ignore', 'inherit'] })
  }
  checkRun({ ...api(path), jobs: api(path + '/jobs').jobs }, sha, published)
  return id
}

export function checkRelease(release, sha, hashes) {
  requireThat(release.target_commitish === sha && !release.prerelease, 'Release belongs to another commit')
  for (const asset of release.assets) {
    requireThat(Object.hasOwn(hashes, asset.name) && asset.state === 'uploaded' &&
      asset.digest === 'sha256:' + hashes[asset.name], 'Unexpected or changed asset: ' + asset.name)
  }
  const missing = Object.keys(hashes).filter(file => !release.assets.some(a => a.name === file))
  requireThat(release.draft || !missing.length, 'Incomplete public release')
  return missing
}

// GitHub may acknowledge a write before its list endpoint reflects it.
// Never retry a write or treat an error response as an empty release.
export async function waitForRelease(read, expected, complete, pause = sleep) {
  const { sha, hashes, body, id } = expected
  for (const delay of [0, 1000, 2000, 4000, 8000, 15000]) {
    if (delay) await pause(delay)
    const release = read()
    if (!release) continue
    requireThat(release.body?.replaceAll('\r\n', '\n').trim() === body, 'Release notes or candidate changed')
    const missing = checkRelease(release, sha, hashes)
    if (!complete || !missing.length) return { release, missing }
  }
  throw Error('Check GitHub release state, then resume with: node scripts/release/ship.mjs --publish ' + tag + ' ' + id)
}

async function publish(sha, id, dir, notes) {
  gh('run', 'download', id, '-D', dir, '-p', 'macos-*')
  const paths = files.map((file, i) => join(dir, 'macos-' + architectures[i], file))
  const sums = paths.map((path, i) => digest(path) + '  ' + files[i] + '\n').join('')
  const ruby = formula(sums)
  for (const path of paths) {
    execute('gh', ['attestation', 'verify', path, '--repo', repository, '--source-digest', sha,
      '--signer-workflow', repository + '/' + workflow])
  }
  paths.push(join(dir, 'SHA256SUMS'))
  writeFileSync(paths.at(-1), sums)
  const hashes = Object.fromEntries(assets.map((file, i) => [file, digest(paths[i])]))
  const body = notes.trim() + '\n\n[Source](' + base + '/commit/' + sha + ') · [Build and verification](' +
    base + '/actions/runs/' + id + ')\n\n~~~text\n' + sums + '~~~'
  checkMain(sha)
  const find = () => api(repository + '/releases?per_page=100').find(r => r.tag_name === tag)
  if (!find()) {
    requireThat(!git('ls-remote', '--tags', base + '.git', 'refs/tags/' + tag), 'Existing tag')
    gh('release', 'create', tag, '--target', sha, '--draft', '--title', 'StackLens ' + tag + ' · macOS', '--notes', body)
  }
  const expected = { sha, hashes, body, id }
  const { missing } = await waitForRelease(find, expected, false)
  for (const file of missing) {
    gh('release', 'upload', tag, paths[assets.indexOf(file)])
  }
  const { release } = await waitForRelease(find, expected, true)
  if (release.draft) {
    checkMain(sha)
    requireThat(!git('ls-remote', '--tags', base + '.git', 'refs/tags/' + tag), 'Existing tag')
    gh('release', 'edit', tag, '--draft=false', '--latest')
  }
  console.log(base + '/releases/tag/' + tag)
  requireThat(api(repository + '/commits/' + tag).sha === sha, 'Tag mismatch')
  const downloaded = join(dir, 'downloaded')
  gh('release', 'download', tag, '-D', downloaded)
  for (const name of assets) {
    requireThat(digest(join(downloaded, name)) === hashes[name], 'Public download mismatch: ' + name)
  }
  return ruby
}

export function nextFormula(previous, next) {
  if (previous === next) return false
  if (previous !== undefined) {
    const old = previous.match(/^  version "(\d+\.\d+\.\d+)"$/m)?.[1]
    requireThat(old && old.localeCompare(version, 'en', { numeric: true }) < 0, 'Unexpected tap version or downgrade')
  }
  return true
}

function updateTap(ruby) {
  const file = 'Formula/stacklens.rb'
  const tree = api(tap + '/git/trees/main?recursive=1')
  requireThat(!tree.truncated, 'Incomplete tap tree')
  const current = tree.tree.find(entry => entry.path === file)
  const previous = current && Buffer.from(api(tap + '/git/blobs/' + current.sha).content, 'base64').toString()
  if (!nextFormula(previous, ruby)) return
  const request = { branch: 'main', message: 'StackLens ' + tag, sha: current?.sha,
    content: Buffer.from(ruby).toString('base64') }
  const result = execute('gh', ['api', 'repos/' + tap + '/contents/' + file, '-X', 'PUT', '--input', '-'],
    JSON.stringify(request))
  console.log(JSON.parse(result).commit.html_url)
}

if (import.meta.main) {
  const [flag, requested, resume, ...extra] = process.argv.slice(2)
  requireThat(flag === '--publish' && requested === tag && !extra.length &&
    (resume === undefined || /^\d+$/.test(resume)), 'Usage: node scripts/release/ship.mjs --publish ' + tag + ' [candidate-run-id]')
  const sha = git('rev-parse', 'HEAD')
  requireThat(git('branch', '--show-current') === 'main' && !git('status', '--porcelain'), 'Use a clean main checkout')
  checkMain(sha)
  const notes = readFileSync('docs/releases/' + tag + '.md', 'utf8')
  api(tap + '/branches/main')
  const id = verify(sha, false, resume)
  const dir = mkdtempSync(join(tmpdir(), 'stacklens-ship-'))
  try {
    const ruby = await publish(sha, id, dir, notes)
    checkMain(sha)
    updateTap(ruby)
    verify(sha, true)
    console.log('Verified release and Homebrew tap', tag, sha)
    console.log('Documentation deployment', gh('workflow', 'run', 'pages.yml', '--ref', 'main'))
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}
