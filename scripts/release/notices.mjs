// Ship the upstream license texts, including alternative licenses and notices.
import { execFileSync } from 'node:child_process'
import { dirname, join } from 'node:path'
import { readFileSync, readdirSync, statSync, copyFileSync, writeFileSync } from 'node:fs'

const [destination, target] = process.argv.slice(2)
const metadata = JSON.parse(execFileSync('cargo', [
  'metadata', '--manifest-path', 'web/Cargo.toml', '--format-version', '1',
  '--locked', '--filter-platform', target
], { maxBuffer: 32 * 1024 * 1024 }))
const lock = JSON.parse(readFileSync('web/package-lock.json'))
const lines = ['Third-party software. Each component retains its own license.']
function read(path) {
  if (statSync(path).isDirectory()) return readdirSync(path).sort().map(file=>read(join(path,file))).join('\n')
  return readFileSync(path, 'utf8')
}
function include(name, version, license, directory) {
  if (!license) throw Error('Check license for '+name)
  lines.push('\n----- '+name+' '+version+' ('+license+') -----\n')
  const files = readdirSync(directory).filter(n=>/^(licen[cs]e|copying|notice)/i.test(n)).sort()
  if (!files.length && ['is-reference','locate-character'].includes(name) && license==='MIT') {
    // npm publishes only an MIT declaration in these two packages.
    const author = JSON.parse(readFileSync(join(directory,'package.json'))).author
    if (author!=='Rich Harris') throw Error(name)
    const mit = read('web/node_modules/svelte/LICENSE.md')
    if (!mit.includes('Permission is hereby granted')) throw Error('Missing MIT text')
    lines.push('Copyright (c) '+author+'\n\n'+mit.slice(mit.indexOf('Permission is hereby granted')))
    return
  }
  if (!files.length) throw Error('Check license text for '+name)
  for (const file of files) lines.push(read(join(directory,file)))
}
for (const p of metadata.packages) {
  if (p.source) include('crate '+p.name,p.version,p.license,dirname(p.manifest_path))
}
for (const [key,p] of Object.entries(lock.packages)) {
  if (!key || p.dev) continue
  include(key.split('node_modules/').at(-1),p.version,p.license,join('web',key))
}
writeFileSync(join(destination,'THIRD-PARTY.txt'),lines.join('\n'))
const sysroot=execFileSync('rustc',['--print','sysroot'],{encoding:'utf8'}).trim()
copyFileSync(join(sysroot,'share/doc/rust/COPYRIGHT-library.html'),join(destination,'RUST-LIBRARY.html'))
