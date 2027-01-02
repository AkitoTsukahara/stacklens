import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'

export async function checkGitHub({post,dashboard,send,file,db,logs}){
  const token = 'github_pat_only_a_fake_value'
  const request = (action,value,headers={}) => post({'content-type':'application/json',...headers},'/github',JSON.stringify({action,value}))
  const list=(page,headers={})=>post({'content-type':'application/json',...headers},'/github/repositories',JSON.stringify({page}))
  for (const headers of [{host:'other'}, {origin:'https://other.test'}, {'x-xsrf-token':'bad'}]){
    assert.equal((await list('1',headers)).status,403)
  }
  assert.equal((await list('0')).status,422)
  assert.equal((await list('1001')).status,422)
  const missing=await list('1')
  assert.equal(missing.headers['cache-control'],'no-store')
  assert.match(JSON.parse(missing.body).error,/token/)
  const sync=(action,value,headers={})=>post({'content-type':'application/json',authorization:'Bearer '+token,...headers},'/github/sync',JSON.stringify({action,value}))
  for(const headers of [{host:'other'},{origin:'https://other.test'},{'x-xsrf-token':'bad'}]){
    assert.equal((await sync('issues','1',headers)).status,403)
  }
  assert.equal((await sync('verify','1')).status,422)
  assert.equal((await sync('issues','-1')).status,422)
  assert.match(JSON.parse((await sync('issues','1')).body).error,/active repository/)
  assert.equal(JSON.parse((await sync('alerts','1',{authorization:''})).body).stop,true)
  await request('select_many',JSON.stringify(['demo/would-save','../bad']))
  assert.deepEqual((await dashboard()).repositories,[])
  for (const headers of [{host:'other'}, {origin:'https://other.test'}, {'x-xsrf-token':'bad'}]) {
    assert.equal((await request('enable','org/sample',headers)).status,403)
  }
  await request('enable','other/../repo')
  assert.deepEqual((await dashboard()).repositories,[])
  assert.equal((await request('enable','org/sample')).status,303)
  const [repo]=(await dashboard()).repositories
  assert.equal(repo.active,true)
  await request('verify',repo.id)
  assert.match((await dashboard()).githubMessage,/token/)
  assert.equal(repo.issues.rows,null)
  for(const headers of [{host:'other'}, {origin:'https://other.test'}, {'x-xsrf-token':'bad'}]){
    assert.equal((await request('issues',repo.id,headers)).status,403)
  }
  await request('issues',repo.id)
  assert.match((await dashboard()).githubMessage,/token/)
  await request('disable',repo.id)
  await request('verify',repo.id,{authorization:'Bearer '+token})
  for(const action of ['alerts','sbom','issues']) await request(action,repo.id,{authorization:'Bearer '+token})
  assert.equal(db.prepare('SELECT COUNT(*) n FROM github_history').get().n,0)
  const record=db.prepare('INSERT INTO github_history(repo,source,at,failure,payload) VALUES(?,?,?,?,?)')
  record.run(repo.id,'sbom',10,null,JSON.stringify([['SPDXRef-lib','npm','@org/lib','1.0.0']]))
  record.run(repo.id,'alerts',11,null,JSON.stringify([[5,'package-lock.json','npm','@org/lib',['GHSA-b','CVE-2026-1001'],'fixed']]))
  record.run(repo.id,'sbom',12,'permission',null)
  const title='問い合わせ <表示用> & example'
  record.run(repo.id,'issues',13,null,JSON.stringify([[12,title,12,true]]))
  record.run(repo.id,'issues',14,'permission',null)
  const disabled=await dashboard()
  assert.deepEqual(disabled.repositories[0].issues.rows,[{number:12,title,createdAt:12,isNew:true}])
  assert.match(disabled.repositories[0].issues.error,/denied/)
  assert.ok(!(await send('/')).body.includes('<表示用>'))
  assert.equal(disabled.repositories[0].sbom.rows[0].name,'@org/lib')
  assert.equal(disabled.repositories[0].sbom.success,10)
  assert.match(disabled.repositories[0].sbom.error,/denied/)
  assert.equal(disabled.repositories[0].alerts.rows[0].number,5)
  assert.ok(!disabled.checks.impact.github[repo.id])
  const product=disabled.checks.impact.products.find(p=>p.name==='@org/lib')
  const finding=product.groups.find(g=>g.ids.includes('GHSA-b'))
  assert.ok(finding.ids.includes('CVE-2026-1001'))
  assert.ok(!finding.ids.includes('GHSA-a')) // same alias on a different product
  assert.equal(finding.evidence.length,3)
  assert.equal(finding.evidence.find(e=>e.source==='Dependabot #5').status,'fixed')
  assert.ok(finding.evidence.some(e=>e.failed && e.inactive && e.observed===10))
  assert.ok(finding.evidence.some(e=>!e.inactive && e.status==='Affected range'))
  assert.ok(product.other.some(e=>e.version==='2.0.0'))
  assert.equal(disabled.repositories[0].active,false)
  assert.match(disabled.githubMessage,/active repository/)
  const sbom=await send('/sbom?scan=1')
  assert.equal(sbom.status,200)
  assert.ok(!sbom.body.includes("問い合わせ"))
  db.exec("CREATE TRIGGER reject_selection BEFORE INSERT ON repositories WHEN NEW.slug='demo/fail' BEGIN SELECT RAISE(ABORT, 'fixture'); END")
  await request('select_many',JSON.stringify(['demo/test','demo/fail']))
  assert.equal((await dashboard()).repositories.length,1)
  await request('select_many',JSON.stringify(['demo/test','Demo/Test','org/sample']))
  assert.deepEqual((await dashboard()).repositories.map(r=>[r.name,r.active]),[['org/sample',true],['demo/test',true]])
  const lookup=(name,headers={})=>post({'content-type':'application/json',...headers},'/github/versions',JSON.stringify({name,repo:repo.id,ecosystem:'npm',observed:'["1.0.0"]'}))
  assert.equal((await dashboard()).checks.registryAllowed,false)
  assert.equal(JSON.parse((await lookup('@org/lib')).body).error,'disabled')
  for(const headers of [{host:'other'},{origin:'https://other.test'},{'x-xsrf-token':'bad'}]){
    assert.equal((await request('registry','allow',headers)).status,403)
    assert.equal((await lookup('@org/lib',headers)).status,403)
  }
  await request('registry','yes')
  assert.equal((await dashboard()).checks.registryAllowed,false)
  await request('registry','allow')
  assert.equal((await dashboard()).checks.registryAllowed,true)
  assert.equal((await lookup('@org/lib',{authorization:'Bearer '+token})).status,422)
  for(const name of ['../bad','unobserved','@org/lib']){
    // No request may leave the process for stale/failed or unobserved SBOMs.
    assert.equal(JSON.parse((await lookup(name)).body).error,'unavailable')
  }
  await request('registry','deny')
  assert.equal((await dashboard()).checks.registryAllowed,false)
  const prior=(await dashboard()).checks.impact.github[repo.id]
  assert.equal(prior.findings.length,1)
  assert.equal(prior.findings[0].evidence.length,1) // fixed alert excluded
  assert.equal(prior.unverified,1)
  assert.equal(prior.findings[0].evidence[0].version,'1.0.0')
  assert.equal(prior.findings[0].evidence[0].fixed,'2.0.0')
  assert.equal(prior.findings[0].evidence[0].failed,true)
  record.run(repo.id,'alerts',20,null,JSON.stringify([
    [6,'package-lock.json','npm','@org/lib',['CVE-2000-0001'],'open','2.0.1'],
    [7,'Cargo.lock','rust','library',['GHSA-separate'],'open',null],
    [8,'Cargo.lock','rust','other',['GHSA-dismissed'],'dismissed',null]
  ]))
  record.run(repo.id,'sbom',21,null,JSON.stringify([
    ['a','npm','@org/lib','1.0.0'],['b','npm','@org/lib','1.2.3'],['c','cargo','library','3.0.0']
  ]))
  const merged=(await dashboard()).checks.impact.github[repo.id]
  assert.equal(merged.findings.length,2)
  assert.equal(merged.unsupported,1)
  const packages=(await dashboard()).repositories[0].sbom.rows
  assert.equal(packages[0].registry,'registry.npmjs.org')
  assert.equal(packages[2].registry,null)
  assert.equal(JSON.parse((await lookup('@org/lib')).body).error,'disabled')
  const match=merged.findings.find(f=>f.ids.includes('GHSA-b'))
  assert.equal(match.evidence.length,3)
  assert.equal(match.evidence.find(e=>e.alert===6).fixed,'2.0.1')
  assert.ok(match.evidence.some(e=>e.severity==='Critical'))
  // Existing databases remain readable without a write migration.
  db.exec('DROP TABLE removed_repositories')
  assert.equal((await dashboard()).repositories.length,2)
  for(const headers of [{host:'other'},{origin:'https://other.test'},{'x-xsrf-token':'bad'}]){
    assert.equal((await request('remove',repo.id,headers)).status,403)
  }
  assert.equal(db.prepare("SELECT count(*) AS n FROM sqlite_master WHERE name='removed_repositories'").get().n,0)
  await request('remove','99999')
  assert.equal((await dashboard()).githubFailed,true)
  db.exec("CREATE TRIGGER reject_removal BEFORE INSERT ON removed_repositories BEGIN SELECT RAISE(ABORT, 'fixture'); END")
  await request('remove',repo.id)
  const rollback=await dashboard()
  assert.ok(rollback.githubFailed && rollback.repositories[0].active)
  db.exec('DROP TRIGGER reject_removal')
  await request('remove',repo.id)
  const removed=await dashboard()
  assert.ok(!removed.checks.impact.github[repo.id])
  assert.deepEqual(removed.repositories.map(r=>r.name),['demo/test'])
  assert.ok(!JSON.stringify(removed.checks.impact).includes('org/sample'))
  assert.equal(db.prepare('SELECT active FROM repositories WHERE id=?').get(repo.id).active,0)
  assert.match(JSON.parse((await sync('issues',repo.id)).body).error,/active repository/)
  await request('remove',repo.id)
  assert.equal((await dashboard()).githubFailed,true)
  await request('enable','org/sample')
  assert.deepEqual((await dashboard()).repositories[0].issues,disabled.repositories[0].issues)
  await request('disable',repo.id)
  await request('remove',repo.id)
  assert.equal((await dashboard()).repositories.length,1)
  await request('select_many',JSON.stringify(['org/sample']))
  assert.equal((await dashboard()).repositories[0].id,repo.id)
  for(const output of [readFileSync(file),JSON.stringify(disabled),logs(),sbom.body]){
    assert.equal(output.includes(token),false)
  }
}
