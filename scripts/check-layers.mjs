import { execFileSync } from 'node:child_process'
import assert from 'node:assert/strict'
import { realpathSync } from 'node:fs'

const allowed = {
  'stacklens-domain': [],
  'stacklens-app': ['stacklens-domain'],
  'stacklens-infra': ['stacklens-app', 'stacklens-domain', 'rusqlite', 'rustix', 'toml', 'sha2', 'zip', 'flate2', 'serde_json', 'tempfile'],
  stacklens: ['stacklens-app', 'stacklens-infra', 'laravel-rust', 'tokio', 'serde_json'],
}
const seen = new Map()
for (const manifest of ['Cargo.toml', 'web/Cargo.toml']) {
  const metadata = JSON.parse(execFileSync('cargo', [
    'metadata', '--offline', '--no-deps', '--format-version=1', '--manifest-path', manifest,
  ]))
  for (const pkg of metadata.packages) {
    assert(Object.hasOwn(allowed, pkg.name) && !seen.has(pkg.name), pkg.name)
    seen.set(pkg.name, pkg.manifest_path)
    // Include optional, target-specific, build, and test dependencies.
    for (const dep of pkg.dependencies) {
      assert(allowed[pkg.name].includes(dep.name), pkg.name + ' -> ' + dep.name)
      if (dep.name === 'tempfile') assert.equal(dep.kind, 'dev')
      if (dep.name.startsWith('stacklens-')) {
        assert.equal(realpathSync(dep.path + '/Cargo.toml'), seen.get(dep.name) ??
          realpathSync('crates/' + dep.name.slice('stacklens-'.length) + '/Cargo.toml'))
      } else {
        assert(dep.source?.startsWith('registry+'), dep.name)
      }
    }
  }
}
assert.deepEqual([...seen.keys()].sort(), Object.keys(allowed).sort())
console.log('Layer dependencies OK')
