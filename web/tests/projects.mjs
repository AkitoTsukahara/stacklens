import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync, existsSync, symlinkSync } from 'node:fs'
import { join } from 'node:path'

export async function checkProjects({cwd, post, dashboard, db, cache}) {
  const a = join(cwd,'first'), b = join(cwd,'second')
  mkdirSync(join(a,'.git/refs/heads'),{recursive:true})
  mkdirSync(b)
  writeFileSync(join(a,'.tool-versions'),'nodejs 20.0.0 system # private-value')
  writeFileSync(join(a,'.nvmrc'),'lts/*')
  writeFileSync(join(a,'mise.toml'),'[tools]\nphp = "8.4.1"\n[env]\nKEY="private-value"')
  const sha='a'.repeat(40)
  writeFileSync(join(a,'.git/HEAD'),'ref: refs/heads/main')
  writeFileSync(join(a,'.git/refs/heads/main'),sha)
  const url = 'https://dummy:private-value@example.org/archive'
  const lock = version => JSON.stringify({packages:[{name:'org/package',version,dist:{url}}]})
  writeFileSync(join(a,'composer.lock'),lock('1.0.1'))
  const npmLock = JSON.stringify({lockfileVersion:3, packages:{
    'node_modules/@org/lib':{version:'1.0.0',resolved:url},
    'node_modules/a/node_modules/@org/lib':{version:'2.0.0',dev:true}
  }})
  writeFileSync(join(a,'package-lock.json'),npmLock)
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
  assert.deepEqual(one.latest.tools.map(t=>t.requested),['8.4.1','20.0.0',null,null])
  assert.equal(two.latest.head,null)
  assert.equal(one.latest.headReason,null)
  assert.match(two.latest.headReason,/safely read/)
  // Simulate a v0.1.1 database with existing project scans.
  db.exec('DROP TABLE project_revision_gaps')
  const legacy = (await dashboard()).projects
  assert.equal(legacy[0].latest.head,sha)
  assert.match(legacy[1].latest.headReason,/No reason recorded/)
  assert.equal(db.prepare("SELECT count(*) n FROM sqlite_master WHERE name='project_revision_gaps'").get().n,0)
  assert.match(two.latest.locks[0].state,/unsafe/)
  assert.deepEqual(two.latest.locks.map(l=>l.incomplete),[true,false])
  assert.equal(two.latest.locks[1].state,'Missing')
  assert.deepEqual(one.latest.locks[1].packages.map(p=>p.version),['1.0.0','2.0.0'])
  assert.equal(one.latest.locks[0].packages[0].version,'1.0.1')
  assert.ok(!JSON.stringify(one).includes('private-value'))
  assert.ok(!JSON.stringify(db.prepare('SELECT * FROM project_packages').all()).includes('private-value'))
  const unsynced = (await dashboard()).checks.packages.find(p=>p.name==='@org/lib')
  assert.equal(unsynced.reason,'notSynced')
  assert.equal(unsynced.complete,false)
  const events = [[['introduced','0'],['fixed','2.0.0']]]
  cache('packagist',[['org/package','GHSA-a',['CVE-2026-1001'],events]])
  cache('npm',[['@org/lib','GHSA-b',['CVE-2000-0001','CVE-2000-0002'],events,98,null],['@org/lib','GHSA-unparsed',[],[],null,null]])
  const checks=(await dashboard()).checks.packages
  assert.deepEqual(checks.filter(p=>p.hits.length).map(p=>p.name),['org/package','@org/lib'])
  assert.deepEqual(checks.find(p=>p.name==='@org/lib').risks,[{id:'GHSA-b',severity:'Critical',cvss:9.8,fixed:'2.0.0',evidence:[
    {cve:'CVE-2000-0001',epss:0.0123,listedOn:null},{cve:'CVE-2000-0002',epss:null,listedOn:'2025-12-31'}]}])
  assert.equal(checks.find(p=>p.name==='org/package').risks[0].severity,'Unknown')
  assert.deepEqual(checks.find(p=>p.version==='2.0.0').risks,[])
  assert.equal(checks.find(p=>p.version==='2.0.0').hits.length,0)
  assert.ok(checks.filter(p=>p.name==='@org/lib').every(p=>!p.complete && p.reason==='ranges'))
  assert.deepEqual(checks.filter(p=>p.name==='@org/lib').map(p=>p.unverified),[['GHSA-unparsed'],['GHSA-unparsed']])
  assert.equal(checks.find(p=>p.name==='org/package').reason,null)
  await update('remove',two.id)
  writeFileSync(join(a,'composer.lock'),'{"packages":[]}')
  await update('scan')
  const [changed,disabled]=(await dashboard()).projects
  assert.notEqual(changed.latest.locks[0].digest,one.latest.locks[0].digest)
  assert.equal(disabled.active,false)
  assert.equal(db.prepare('SELECT COUNT(*) n FROM project_scans').get().n,3)
  assert.equal(changed.latest.locks[0].incomplete,false)
  writeFileSync(join(a,'package-lock.json'),'{')
  await update('scan')
  const failed = await dashboard()
  assert.equal(failed.projects[0].latest.locks[1].incomplete,true)
  assert.equal(failed.projects[0].latest.locks[1].state,'Invalid JSON')
  assert.ok(!failed.checks.packages.some(p=>p.name==='@org/lib'))
  writeFileSync(join(a,'package-lock.json'),npmLock)
  await update('scan')
  const recovered = await dashboard()
  assert.equal(recovered.projects[0].latest.locks[1].incomplete,false)
  assert.equal(recovered.checks.packages.find(p=>p.name==='@org/lib').hits.length,1)
  await update('remove',one.id)
  assert.equal((await dashboard()).checks.packages.find(p=>p.name==='@org/lib').inactive,true)
  await update('add',a)
  assert.equal((await dashboard()).checks.packages.find(p=>p.name==='@org/lib').inactive,false)
  // Same Composer product in two working trees and two independent global environments.
  const c = join(cwd,'third')
  mkdirSync(c)
  writeFileSync(join(c,'composer.lock'),lock('2.0.0'))
  writeFileSync(join(a,'composer.lock'),lock('1.0.1'))
  await update('add',c)
  await update('scan')
  db.exec(`INSERT INTO collections(id,scan_id,source) VALUES(9901,7,'global/composer');
    INSERT INTO global_packages(collection_id,manager,environment,name,version,path,evidence)
    VALUES(9901,'composer','/older','org/package','1.2.0','/older/lib','installed.json'),
          (9901,'composer','/newer','org/package','2.0.0','/newer/lib','installed.json')`)
  const report = await dashboard()
  assert.match(report.projects[2].latest.headReason,/No .git in the selected folder. Parent folders were not searched/)
  assert.equal(report.projects[2].latest.locks[0].state,'Parsed')
  assert.match(report.projects[1].latest.headReason,/No reason recorded/)
  const product=report.checks.impact.products.find(p=>p.name==='org/package')
  assert.equal(product.groups.length,1)
  const rows=product.groups[0].evidence
  assert.equal(rows.length,2)
  assert.ok(rows.some(e=>e.scope.endsWith('/first') && e.revision.includes(sha)))
  assert.ok(rows.some(e=>e.scope.endsWith('/older')))
  assert.deepEqual(product.other.map(e=>e.version),['2.0.0','2.0.0'])
  assert.equal(existsSync(join(a,'marker')),false)
}
