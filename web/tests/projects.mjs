import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync, existsSync, symlinkSync } from 'node:fs'
import { join } from 'node:path'

export async function checkProjects({cwd, post, dashboard, db}) {
  const a = join(cwd,'first'), b = join(cwd,'second')
  mkdirSync(join(a,'.git/refs/heads'),{recursive:true})
  mkdirSync(b)
  const sha='a'.repeat(40)
  writeFileSync(join(a,'.git/HEAD'),'ref: refs/heads/main')
  writeFileSync(join(a,'.git/refs/heads/main'),sha)
  writeFileSync(join(a,'composer.lock'),'{}')
  writeFileSync(join(a,'package.json'),'{"scripts":{"preinstall":"touch marker"}}')
  symlinkSync(join(a,'composer.lock'),join(b,'composer.lock'))
  symlinkSync(join(a,'.git'),join(b,'.git'))
  const update = (action,value='',headers={}) => post({'content-type':'application/json',...headers},'/projects',JSON.stringify({action,value}))
  for (const headers of [{host:'example.org'}, {origin:'https://example.org'}, {'x-xsrf-token':'invalid'}]) {
    assert.equal((await update('add',a,headers)).status,403)
  }
  for (const path of ['relative','/',join(a,'composer.lock')]) await update('add',path)
  assert.deepEqual((await dashboard()).projects,[])
  for (const path of [a,b]) assert.equal((await update('add',path)).status,303)
  await update('scan')
  const [one,two]=(await dashboard()).projects
  assert.equal(one.latest.head,sha)
  assert.equal(two.latest.head,null)
  assert.match(two.latest.locks[0].state,/unsafe/)
  assert.equal(two.latest.locks[1].state,'Missing')
  await update('remove',two.id)
  writeFileSync(join(a,'composer.lock'),'{"packages":[]}')
  await update('scan')
  const [changed,disabled]=(await dashboard()).projects
  assert.notEqual(changed.latest.locks[0].digest,one.latest.locks[0].digest)
  assert.equal(disabled.active,false)
  assert.equal(db.prepare('SELECT COUNT(*) n FROM project_scans').get().n,3)
  assert.equal(existsSync(join(a,'marker')),false)
}
