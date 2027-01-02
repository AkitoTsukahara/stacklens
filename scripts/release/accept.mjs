// Test the unmodified archive from outside the repository. Only the test driver uses Node.
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { request } from 'node:http'
import { tmpdir } from 'node:os'
import { basename, join, resolve } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { setTimeout as delay } from 'node:timers/promises'

const archive=resolve(process.argv[2])
const previous=process.argv[3] ? resolve(process.argv[3]) : archive
const root=realpathSync(mkdtempSync(join(tmpdir(),'stacklens-check-')))
const home=join(root,'fresh home')
const state=join(home,'Library/Application Support/StackLens')
const database=join(state,'storage/stacklens.sqlite')
const project=join(home,'project')
const phar=join(home,'composer.phar')
const host='127.0.0.1:8000'
const origin='http://'+host
const secret='github_pat_only_a_test_value'
const cookies=new Map()
const profile='(version 1)(allow default)(deny network-outbound (remote ip "*:*"))'
let server, log='', db, version

function send(path,headers={},body) {
  return new Promise((resolve,reject)=>{
    const cookie=[...cookies].map(([k,v])=>k+'='+v).join('; ')
    const req=request({hostname:'127.0.0.1',port:8000,path,method:body?'POST':'GET',
      headers:{host,cookie,...headers},agent:false},res=>{
      for(const item of res.headers['set-cookie']??[]){
        const pair=item.split(';')[0],eq=pair.indexOf('=')
        cookies.set(pair.slice(0,eq),pair.slice(eq+1))
      }
      let text=''
      res.setEncoding('utf8')
      res.on('data',v=>{text+=v})
      res.on('end',()=>resolve({status:res.statusCode,body:text,headers:res.headers}))
    })
    req.setTimeout(8000,()=>req.destroy(Error('local request timed out')))
    req.on('error',reject)
    req.end(body)
  })
}
async function dashboard(){
  const page=await send('/',{'X-Inertia':'true','X-Inertia-Version':version})
  assert.equal(page.status,200)
  return JSON.parse(page.body).props
}
async function post(path,data={},headers={},expected=303){
  const token=cookies.get('XSRF-TOKEN')
  assert.ok(token)
  const response=await send(path,{origin,'x-xsrf-token':decodeURIComponent(token),
    'sec-fetch-site':'same-origin','content-type':'application/json',...headers},JSON.stringify(data))
  if(headers.host)assert.ok([400,403].includes(response.status),path)
  else assert.equal(response.status,expected,path)
  assert.ok(!response.body.includes(secret))
}
async function start(directory, source=archive){
  const install=join(root,directory)
  mkdirSync(install)
  execFileSync('/usr/bin/tar',['-xzf',source,'-C',install])
  const app=join(install,basename(source,'.tar.gz'),'stacklens')
  if(source===archive) assert.match(readFileSync(join(install,basename(source,'.tar.gz'),'LICENSE'),'utf8'), /^MIT License\n\nCopyright \(c\) 2027 AkitoTsukahara\n/)
  const env={HOME:home,PATH:'/usr/bin:/bin:/usr/sbin:/sbin',STACKLENS_COMPOSER_PATHS:phar,
    APP_DEBUG:'true',SERVER_HOST:'0.0.0.0',SERVER_PORT:'9876',DATABASE_URL:'sqlite://wrong.sqlite'}
  cookies.clear()
  server=spawn('/usr/bin/sandbox-exec',['-p',profile,app],{cwd:root,env})
  for(const stream of [server.stdout,server.stderr])stream.on('data',d=>{log+=d.toString()})
  for(let i=0;i<250;i++){
    assert.equal(server.exitCode,null,'server startup failed')
    try{
      const page=await send('/')
      assert.equal(page.status,200)
      assert.equal(page.headers['cache-control'],'no-store')
      assert.equal(page.headers['x-frame-options'],'DENY')
      assert.equal(page.headers['referrer-policy'],'no-referrer')
      version=JSON.parse(page.body.match(/<script data-page="app"[^>]*>(.*?)<\/script>/s)[1]).version
      const assets=[...page.body.matchAll(/(?:href|src)="(\/build\/assets\/[^"]+)"/g)]
      assert.ok(assets.length>=2)
      for(const [,path] of assets)assert.equal((await send(path)).status,200)
      const sockets=execFileSync('/usr/sbin/lsof',['-nP','-a','-p',String(server.pid),'-iTCP','-sTCP:LISTEN','-Fn'],{encoding:'utf8'})
      assert.deepEqual(sockets.split('\n').filter(s=>s.startsWith('n')),['n'+host])
      assert.equal(existsSync(join(state,'wrong.sqlite')),false)
      return
    }catch(e){if(e.code!=='ECONNREFUSED')throw e;await delay(100)}
  }
  assert.fail('server did not become ready')
}
async function stop(){
  if(server?.kill('SIGINT'))await once(server,'exit')
  server=undefined
}
function writeComposer(v){
  const u32=n=>{const b=Buffer.alloc(4);b.writeUInt32LE(n);return b}
  const blob=s=>Buffer.concat([u32(s.length),Buffer.from(s)])
  const manifest=[u32(2),Buffer.from([17,0,0,0,0,0]),blob('composer.phar'),blob('')]
  const contents=[]
  for(const [name,body] of [['bin/composer',''],['src/Composer/Composer.php',"public const VERSION = '"+v+"';"]]){
    manifest.push(blob(name),u32(body.length),u32(0),u32(body.length),Buffer.alloc(12))
    contents.push(Buffer.from(body))
  }
  writeFileSync(phar,Buffer.concat([Buffer.from('<?php __HALT_COMPILER(); ?>\r\n'),blob(Buffer.concat(manifest)),...contents]))
}
// Supply a Homebrew observation at the storage boundary. Never write to a real Cellar.
const brew='/fixture/Cellar/composer/2.8.1/bin/composer'
function receipt(scan){
  const {id}=db.prepare("SELECT id FROM collections WHERE scan_id=? AND source='homebrew/composer'").get(scan)
  db.prepare(`INSERT INTO assets(collection_id,name,path,version,evidence,installation,prefix,formula)
    VALUES(?,'composer',?,'2.8.1','receipt','homebrew','/fixture','composer')`).run(id,brew)
}
function cache(sources){
  const insert=db.prepare('INSERT INTO catalogs(id,attempted_at,generation,origin,synced_at,payload) VALUES (?,700,1,?,700,?)')
  const save=(id,value)=>insert.run(id,sources.find(s=>s.id===id).url,Buffer.from(JSON.stringify(value)))
  save('composer',[{
    ghsa_id:'GHSA-test-1234-5678', state:'published', withdrawn_at:null,
    html_url:'https://github.com/composer/composer/security/advisories/GHSA-test-1234-5678',
    identifiers:[{value:'CVE-2000-0001'}],
    vulnerabilities:[{package:{ecosystem:'composer',name:'composer/composer'},
      vulnerable_version_range:'>=2.0.0,<2.8.2',patched_versions:'2.8.2'}]
  }])
  save('npm',[['@demo/lib','GHSA-test-2222-2222',['CVE-2000-0002'],[[['introduced','0'],['fixed','2.0.0']]]]])
}
async function verify(){
  mkdirSync(project,{recursive:true})
  writeComposer('2.8.1')
  writeFileSync(join(project,'package-lock.json'),JSON.stringify({
    lockfileVersion:3,packages:{'node_modules/@demo/lib':{version:'1.0.0',resolved:'https://test:'+secret+'@example.org/lib'}}
  }))
  writeFileSync(join(project,'.nvmrc'),'v20.1.0')
  await start('first install',previous)
  const initial=await dashboard()
  assert.equal(initial.status,'empty')
  assert.deepEqual(initial.repositories,[])
  const sources=initial.checks.sources
  const denied=[{host:'invalid.example'},{origin:'https://invalid.example'}]
  for(const headers of denied)for(const path of ['/','/sbom?scan=1']){
    assert.ok([400,403].includes((await send(path,headers)).status))
  }
  for(const path of ['/projects','/github','/scans','/decisions',...sources.map(s=>'/sync/'+s.id)]){
    for(const headers of [...denied,{'x-xsrf-token':'wrong'}])await post(path,{},headers,403)
  }
  assert.equal(statSync(database).size,0)
  await post('/scans')
  db=new DatabaseSync(database)
  assert.equal(db.prepare('SELECT count(*) n FROM sync_attempts').get().n,0)
  assert.equal(db.prepare('SELECT count(*) n FROM github_history').get().n,0)
  receipt(1)
  cache(sources)
  const first=await dashboard()
  assert.equal(first.status,'observed')
  const copies=first.checks.composer.filter(c=>[brew,phar].includes(c.path))
  assert.equal(copies.length,2)
  assert.ok(copies.every(c=>c.findings.length===1))
  const hit=copies.find(c=>c.path===phar)
  await post('/decisions',{scan:hit.scan,generation:hit.generation,path:phar,
    advisory:hit.findings[0].id,status:'planned',reason:'fixture'})
  if(previous===archive){
    await post('/projects',{action:'add-scan',value:project})
  }else{
    // Older versions registered the folder and scanned it in two steps.
    await post('/projects',{action:'add',value:project})
    await post('/projects',{action:'scan',value:''})
  }
  const local=await dashboard()
  if(previous===archive) assert.equal(local.projects[0].subfolders,true)
  assert.equal(local.projects[0].latest.tools[0].requested,'20.1.0')
  assert.ok(local.checks.packages.some(p=>p.name==='@demo/lib'&&p.hits.length===1))
  await post('/github',{action:'enable',value:'demo/sample'})
  const repo=(await dashboard()).repositories[0]
  const record=db.prepare('INSERT INTO github_history(repo,source,at,failure,payload) VALUES(?,?,?,?,?)')
  record.run(repo.id,'sbom',10,null,JSON.stringify([['SPDXRef-lib','npm','@demo/lib','1.0.0']]))
  record.run(repo.id,'alerts',11,null,JSON.stringify([[1,'package-lock.json','npm','@demo/lib',['CVE-2000-0002'],'fixed']]))
  record.run(repo.id,'alerts',12,'permission',null)
  await post('/github',{action:'disable',value:repo.id})
  await post('/github',{action:'alerts',value:repo.id},{authorization:'Bearer '+secret})
  assert.equal(db.prepare('SELECT count(*) n FROM github_history').get().n,3)
  const key=readFileSync(join(state,'.env'),'utf8').trim().split('base64:')[1]
  assert.equal(key.length,44)
  await stop()
  rmSync(join(root,'first install'),{recursive:true})
  writeComposer('2.8.2')
  await start('replacement')
  // The previous release may predate the offline policies. Verify the new binary only.
  for (const file of ['privacy.html','security.html','style.css','policy.css','mark.svg']) {
    const response=await send('/'+file)
    assert.equal(response.status,200,file)
    assert.equal(response.body,readFileSync(new URL('../../site/'+file,import.meta.url),'utf8'))
  }
  assert.ok(readFileSync(join(state,'.env'),'utf8').includes(key))
  const restored=await dashboard()
  assert.deepEqual(restored.checks.cooldown,{days:7,bypass:true,unavailable:false})
  for(const headers of [...denied,{'x-xsrf-token':'wrong'}])await post('/cooldown',{days:'0',bypass:'false'},headers,403)
  assert.deepEqual((await dashboard()).checks.cooldown,restored.checks.cooldown)
  await post('/cooldown',{days:'3',bypass:'false'})
  assert.deepEqual((await dashboard()).checks.cooldown,{days:3,bypass:false,unavailable:false})
  await post('/cooldown',{days:'7',bypass:'true'})
  assert.equal(restored.attemptedAt,first.attemptedAt)
  assert.equal(restored.checks.decisions[0].status,'planned')
  assert.match(restored.repositories[0].alerts.error,/denied/)
  assert.equal(restored.repositories[0].alerts.success,11)
  assert.equal(restored.repositories[0].active,false)
  // Check after replacement so the original archive can predate package decisions.
  const dependency=restored.checks.packages.find(p=>p.name==='@demo/lib' && p.scope===project)
  const {source,name,version:observed,scope,position,scan,generation,risks}=dependency
  assert.equal(risks[0].severity,'Unknown')
  assert.equal(risks[0].fixed,'2.0.0')
  assert.ok(restored.checks.overview.some(g=>g.id===risks[0].id))
  const decision={source,name,version:observed,scope,position,scan,generation,advisory:risks[0].id,status:'planned',reason:'dependency fixture'}
  for(const headers of [...denied,{'x-xsrf-token':'wrong'}])await post('/package-decisions',decision,headers,403)
  assert.deepEqual((await dashboard()).checks.packageDecisions,[])
  await post('/package-decisions',decision)
  await post('/package-decisions',decision)
  const recorded=await dashboard()
  assert.equal(recorded.checks.packageDecisions.length,1)
  assert.equal(recorded.checks.packageDecisions[0].scope,project)
  assert.deepEqual(recorded.checks.overview,restored.checks.overview)
  const group=restored.checks.impact.products.find(p=>p.name==='@demo/lib').groups[0]
  assert.equal(group.evidence.length,3)
  assert.ok(group.evidence.some(e=>e.inactive&&e.failed&&e.status==='fixed'))
  assert.ok(group.evidence.some(e=>!e.inactive&&e.status==='Affected range'))
  await post('/scans')
  receipt(2)
  const direct=await dashboard()
  // Preserve the observed scope across upgrades, including root-only legacy registrations.
  assert.equal(direct.projects[0].subfolders,local.projects[0].subfolders ?? false)
  mkdirSync(join(project,'scripts'))
  writeFileSync(join(project,'scripts/package-lock.json'),readFileSync(join(project,'package-lock.json')))
  await post('/projects',{action:'root',value:direct.projects[0].id})
  const rootOnly=await dashboard()
  assert.equal(rootOnly.projects[0].subfolders,false)
  assert.ok(rootOnly.checks.packages.some(p=>p.scope===project && p.position.startsWith('package-lock.json · ')))
  assert.ok(!rootOnly.checks.packages.some(p=>p.scope===project && p.position.startsWith('scripts/')))
  await post('/projects',{action:'subfolders',value:direct.projects[0].id})
  const nested=await dashboard()
  assert.equal(nested.projects[0].subfolders,true)
  assert.ok(nested.checks.packages.some(p=>p.position.startsWith('scripts/package-lock.json · ') && p.hits.length))
  await post('/projects',{action:'root',value:direct.projects[0].id})
  const after=await dashboard()
  assert.equal(after.projects[0].subfolders,false)
  assert.ok(!after.checks.packages.some(p=>p.scope===project && p.position.startsWith('scripts/')))
  assert.deepEqual(after.backups,{packaged:true,ids:[]})
  const check=path=>after.checks.composer.find(c=>c.path===path)
  assert.equal(check(brew).findings.length,1)
  assert.equal(check(phar).findings.length,0)
  assert.ok(after.checks.rechecks.some(c=>c.observations[0].path===phar && c.observations[0].status==='Fixed version verified'))
  assert.equal(after.comparison.state,'compared')
  const sbom=await send('/sbom?scan=2')
  assert.equal(sbom.status,200)
  const doc=JSON.parse(sbom.body)
  assert.ok(!sbom.body.includes('dependency fixture'))
  assert.equal(doc.bomFormat,'CycloneDX')
  assert.ok(doc.components.some(c=>c.name==='composer'&&c.version==='2.8.2'))
  writeFileSync(phar,'malformed')
  await post('/scans')
  receipt(3)
  const broken=await dashboard()
  assert.ok(broken.composer.gaps.some(g=>g.path===phar))
  assert.ok(broken.checks.rechecks.some(c=>c.observations[0].status==='Not verified'))
  assert.equal(db.prepare('SELECT count(*) n FROM sync_attempts').get().n,0)
  assert.equal(statSync(database).mode & 0o777,0o600)
  const missing=await send('/sbom?scan=999')
  assert.equal(missing.status,404)
  const launcher=join(root,'replacement',basename(archive,'.tar.gz'),'stacklens')
  const cli=(...args)=>execFileSync(launcher,args,{env:{HOME:home,PATH:'/usr/bin:/bin'},cwd:root,encoding:'utf8',stdio:'pipe'}).trim()
  assert.throws(()=>cli('backup'),/Another instance/)
  db.close()
  db=undefined
  await stop()
  const snapshot=cli('backup')
  assert.match(snapshot,/^sl-\d{10}-\d{3}$/)
  assert.equal(cli('backups'),snapshot)
  assert.throws(()=>cli('restore',snapshot),/Usage/)
  db=new DatabaseSync(database)
  db.exec('CREATE TABLE after_snapshot(value TEXT)')
  db.close()
  db=undefined
  assert.match(cli('restore',snapshot,'--confirm'),/Previous database saved/)
  assert.equal(cli('backups').split('\n').length,2)
  db=new DatabaseSync(database)
  assert.equal(db.prepare("SELECT count(*) n FROM sqlite_master WHERE name='after_snapshot'").get().n,0)
  db.close()
  db=undefined
  for(const value of [secret,key]){
    for(const output of [readFileSync(database),log,JSON.stringify(broken),sbom.body,missing.body]){
      assert.ok(!output.includes(value),'unexpected credential in output')
    }
  }
  for(const output of [sbom.body,log,missing.body]){
    assert.ok(!output.includes(home),'unexpected home path')
  }
  rmSync(state,{recursive:true})
  assert.match(cli('restore',snapshot,'--confirm'),/Restored/)
  assert.equal(readFileSync(join(state,'.env'),'utf8').trim(),'APP_KEY=base64:'+key)
  rmSync(join(root,'replacement'),{recursive:true})
  assert.ok(existsSync(database))
  rmSync(state,{recursive:true})
  assert.ok(!existsSync(database))
  console.log('PASS · loopback, request rejection, offline scans, history, corrections, failed reads, projects, GitHub fixtures, export and removal')
}
try { await verify() } finally {
  db?.close()
  await stop()
  rmSync(root,{recursive:true,force:true})
}
