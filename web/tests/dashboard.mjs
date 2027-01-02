import { checkGitHub } from './github.mjs'
import { checkProjects } from './projects.mjs'
import { checkDecisions } from './decisions.mjs'
import { gzipSync } from 'node:zlib'
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { request } from 'node:http'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import test from 'node:test'
import { checkSbom } from './sbom.mjs'
import { setTimeout as delay } from 'node:timers/promises'

const host = '127.0.0.1:8000'
const origin = 'http://' + host

test('only a local, session-protected POST records a scan', async t => {
  const cwd = mkdtempSync(join(tmpdir(), 'stacklens-'))
  const binary = resolve('target/debug/stacklens')
  const options = { cwd, env: { PATH: process.env.PATH }, stdio: 'inherit' }
  const file = join(cwd, 'storage/stacklens.sqlite')
  let version
  let server
  let serverLogs = ""
  async function stop() {
    if (server?.kill()) await once(server, 'exit')
  }
  t.after(async () => {
    await stop()
    rmSync(cwd, { recursive: true, force: true })
  })
  for (const folder of ['public', 'resources']) symlinkSync(resolve(folder), join(cwd, folder))
  mkdirSync(join(cwd, 'storage'))
  const listener = createServer().listen(0, '127.0.0.1')
  await once(listener, 'listening')
  const { port } = listener.address()
  await new Promise(resolve => listener.close(resolve))
  writeFileSync(join(cwd, '.env'), readFileSync('.env.example', 'utf8')
    .replace(/^SERVER_PORT=.*$/m, 'SERVER_PORT=' + port))
  execFileSync(binary, ['key:generate'], options)

  const cookies = new Map()
  function send(path, headers = {}, method = 'GET', payload) {
    return new Promise((resolve, reject) => {
      const cookie = [...cookies].map(([key, value]) => key + '=' + value).join('; ')
      const req = request({ hostname: '127.0.0.1', port, path, method,
        headers: { host, cookie, ...headers }, agent: false }, res => {
        for (const entry of res.headers['set-cookie'] ?? []) {
          const pair = entry.split(';')[0]
          const i = pair.indexOf('=')
          cookies.set(pair.slice(0, i), pair.slice(i + 1))
        }
        let body = ''
        res.setEncoding('utf8')
        res.on('data', chunk => { body += chunk })
        res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body }))
      })
      req.on('error', reject)
      req.end(payload)
    })
  }
  async function start() {
    cookies.clear()
    server = spawn(binary, [], {...options, stdio:['ignore','pipe','pipe']})
    for (const stream of [server.stdout,server.stderr]) {
      stream.on('data', chunk=> {serverLogs += chunk.toString()})
    }
    for (let tries = 0; tries < 100; tries++) {
      assert.equal(server.exitCode, null)
      try {
        const page = await send('/')
        assert.equal(page.status, 200)
        assert.match(page.body, /Dashboard/)
        assert.equal(page.headers['cache-control'],'no-store')
        assert.equal(page.headers['x-frame-options'],'DENY')
        assert.equal(page.headers['referrer-policy'],'no-referrer')
        version = JSON.parse(page.body.match(/<script data-page="app"[^>]*>(.*?)<\/script>/s)[1]).version
        return
      } catch (error) {
        if (error.code !== 'ECONNREFUSED') throw error
        await delay(100)
      }
    }
    assert.fail('dashboard did not start')
  }
  async function dashboard(path = '/') {
    const page = await send(path, { 'X-Inertia': 'true', 'X-Inertia-Version': version })
    assert.equal(page.status, 200)
    return JSON.parse(page.body).props
  }
  function post(headers = {}, path = '/scans', payload) {
    const token = cookies.get('XSRF-TOKEN')
    assert.ok(token)
    return send(path, { origin, 'sec-fetch-site': 'same-origin',
      'x-xsrf-token': decodeURIComponent(token), ...headers }, 'POST', payload)
  }

  const composerHome = join(cwd, 'composer-home')
  mkdirSync(join(composerHome, 'vendor/composer'), { recursive: true })
  writeFileSync(join(composerHome, 'vendor/composer/installed.json'), JSON.stringify({
    packages: [{ name: 'fixture/tool', version: '1.0.1' }],
  }))
  options.env.COMPOSER_HOME = composerHome
  options.env.HOME = cwd
  const npmRoot = join(cwd, 'npm')
  const cli = join(npmRoot, 'lib/node_modules/@fixture/cli')
  mkdirSync(cli, { recursive: true })
  writeFileSync(join(cli, 'package.json'), JSON.stringify({ name: '@fixture/cli', version: '1.0.0' }))
  options.env.STACKLENS_NPM_PREFIXES = npmRoot
  await start()
  assert.equal((await dashboard()).status, 'empty')
  const snapshots = join(cwd,'storage/backups')
  assert.deepEqual((await dashboard()).backups, {packaged:false,ids:[]})
  assert.ok([404,405].includes((await send('/backups')).status))
  assert.ok([404,405].includes((await post({},'/restore')).status))
  assert.equal((await post({},'/backups')).status,303)
  assert.equal((await dashboard()).backupResult,'empty')
  assert.ok(!existsSync(snapshots))
  for (const [asset,type] of Object.entries({
    'privacy.html':'text/html','security.html':'text/html','style.css':'text/css',
    'policy.css':'text/css','mark.svg':'image/svg+xml',
  })) {
    const path = '/' + asset
    const page = await send(path)
    assert.equal(page.status,200,path)
    assert.equal(page.headers['content-type'].split(';')[0],type)
    assert.equal(page.headers['x-content-type-options'],'nosniff')
    assert.equal(page.headers['referrer-policy'],'no-referrer')
    assert.equal(page.body,readFileSync(new URL('../../site/'+asset, import.meta.url),'utf8'))
    for (const headers of [{host:'example.org'},{origin:'https://example.org'}]) {
      assert.equal((await send(path,headers)).status,403,path)
    }
  }
  assert.equal((await dashboard()).status, 'empty')
  assert.equal((await send('/', { host: 'example.org' })).status, 403)
  assert.equal((await send('/', { origin: 'https://example.org' })).status, 403)
  assert.equal((await post({ host: 'example.org' })).status, 403)
  assert.equal((await post({ origin: 'https://example.org' })).status, 403)
  assert.equal((await send('/scans', { origin, 'sec-fetch-site': 'same-origin' }, 'POST')).status, 403)
  assert.equal((await post({ 'x-xsrf-token': 'invalid' })).status, 403)
  assert.equal((await send('/sbom?scan=1')).status, 404)
  assert.ok([404,405].includes((await send('/projects/pick')).status))
  for (const headers of [{host:'other'}, {origin:'https://example.org'}, {'x-xsrf-token':'bad'}]) {
    assert.equal((await post(headers,'/projects/pick')).status,403)
  }
  assert.equal((await send('/projects/pick',{origin},'POST')).status,403)
  assert.deepEqual((await dashboard()).projects,[])
  const sources = (await dashboard()).checks.sources
  for (const {id, attemptedAt} of sources) {
    assert.equal(attemptedAt, null)
    const path = '/sync/' + id
    assert.equal((await post({ host: 'example.org' }, path)).status, 403)
    assert.equal((await post({ origin: 'https://example.org' }, path)).status, 403)
    assert.equal((await post({ 'x-xsrf-token': 'invalid' }, path)).status, 403)
    assert.equal((await send(path, { origin, 'sec-fetch-site': 'same-origin' }, 'POST')).status, 403)
    assert.ok([404, 405].includes((await send(path)).status))
  }
  for (const headers of [{host:'other'}, {origin:'https://example.org'}, {'x-xsrf-token':'bad'}]) {
    assert.equal((await post(headers, '/decisions')).status, 403)
    assert.equal((await post(headers, '/package-decisions')).status, 403)
    assert.equal((await post(headers, '/update-decisions')).status, 403)
  }
  assert.equal((await send('/decisions', {origin}, 'POST')).status, 403)
  assert.ok([404,405].includes((await send('/decisions')).status))
  assert.equal((await send('/package-decisions',{origin},'POST')).status,403)
  assert.ok([404,405].includes((await send('/package-decisions')).status))
  assert.ok([404,405].includes((await send('/update-decisions')).status))
  assert.equal(existsSync(file), false)
  if (process.env.STACKLENS_LIVE_FEEDS === '1') {
    for (const {id} of sources) {
      assert.equal((await post({}, '/sync/' + id)).status, 303)
    }
    await stop()
    await start()
    const after = await dashboard()
    assert.equal(after.status, 'empty')
    for (const source of after.checks.sources) {
      assert.equal(source.error, null, source.id)
      assert.equal(source.generation, '1')
    }
    return
  }

  const accepted = await post()
  assert.equal(accepted.status, 303)
  assert.equal(new URL(accepted.headers.location, origin).pathname, '/')
  const saved = await dashboard()
  assert.equal(saved.status, process.platform === 'darwin' ? 'observed' : 'unsupported')
  assert.ok(saved.attemptedAt > 0)
  assert.equal(saved.saveFailed, false)
  assert.equal(saved.comparison.state, 'first')
  if (process.platform === 'darwin') {
    const global = saved.groups.find(g => g.title === 'Composer global packages')
    assert.equal(global.inventory.copies[0].name, 'fixture/tool')
    const npm = saved.groups.find(g => g.title === 'npm global packages')
    assert.ok(npm.inventory.copies.some(c => c.name === '@fixture/cli'))
  }
  for(const headers of [{host:'other'},{origin:'https://example.org'},{'x-xsrf-token':'invalid'}]){
    assert.equal((await post(headers,'/backups')).status,403)
  }
  assert.ok(!existsSync(snapshots))
  assert.equal((await post({},'/backups')).status,303)
  const page = await dashboard()
  const id = page.backupResult
  assert.match(id,/^sl-\d{10}-\d{3}$/)
  assert.deepEqual(page.backups.ids,[id])
  assert.ok(!JSON.stringify(page).includes(readFileSync(join(snapshots,id,'app-key'),'utf8').trim().split(':')[1]))
  const archiveCommand = (...args)=>execFileSync(binary,args,{...options,stdio:'pipe',encoding:'utf8'})
  assert.throws(()=>archiveCommand('restore',id,'--confirm'),/Cannot lock/)
  await stop()
  assert.equal(archiveCommand('backups').trim(),id)
  assert.throws(()=>archiveCommand('restore',id),/Usage/)
  assert.match(archiveCommand('restore',id,'--confirm'),/Previous database saved/)
  await start()
  assert.equal((await dashboard()).attemptedAt, saved.attemptedAt)
  const db = new DatabaseSync(file)
  try {
    assert.equal(db.prepare('SELECT COUNT(*) AS n FROM os_scans').get().n, 1)
    const sources = db.prepare('SELECT source FROM collections ORDER BY id').all().map(row => row.source)
    assert.deepEqual(sources, process.platform === 'darwin' ? ['homebrew/composer', 'manual/composer', 'homebrew/formulae', 'global/composer', 'global/npm'] : [])
    db.exec(`INSERT INTO os_scans(source, unix_seconds, outcome, version, build)
      VALUES ('fixture', 100, 'observed', '15.1', '24B83'), ('fixture', 200, 'invalid_output', NULL, NULL)`)
    const failed = await dashboard()
    assert.equal(failed.status, 'invalid')
    assert.equal(failed.attemptedAt, 200)
    assert.equal(failed.observedAt, 100)
    assert.equal(failed.version, '15.1')
    assert.equal(failed.build, '24B83')
    assert.equal(failed.composer, null)
    db.exec(`INSERT INTO collections(id, scan_id, source) VALUES
        (901, 3, 'homebrew/composer'), (902, 3, 'manual/composer');
      INSERT INTO assets(id, collection_id, name, path, version, evidence, installation, prefix, formula)
        VALUES (-901, 901, 'composer', '/brew/composer', '2.8.1', 'receipt', 'homebrew', '/brew', 'composer'),
               (-902, 902, 'composer', '/manual/composer', '2.8.1', 'PHAR', 'manual', NULL, NULL);
      INSERT INTO asset_aliases(asset_id, path) VALUES (-901, '/bin/composer');
      INSERT INTO path_choices(asset_id) VALUES (-901);
      INSERT INTO collection_gaps(collection_id, path, reason) VALUES (902, '/broken', 'broken_link');`)
    const { copies, gaps } = (await dashboard()).composer
    assert.equal(copies.length, 2)
    assert.deepEqual(copies[0].aliases, ['/bin/composer'])
    assert.equal(copies[0].preferred, true)
    assert.equal(copies[0].evidence, 'receipt')
    assert.equal(copies[1].preferred, false)
    assert.equal(copies[1].origin, 'Manual PHAR')
    assert.equal(gaps[0].path, '/broken')
    db.exec(`INSERT INTO os_scans(source, unix_seconds, outcome) VALUES
        ('fixture', 300, 'unsupported'), ('fixture', 400, 'unsupported');
      INSERT INTO collections(id, scan_id, source) VALUES
        (903, 4, 'homebrew/composer'), (904, 4, 'manual/composer'),
        (905, 5, 'homebrew/composer'), (906, 5, 'manual/composer');
      INSERT INTO assets(collection_id, name, path, version, evidence, installation, prefix, formula)
        SELECT 903, name, '/brew/new/composer', '2.8.2', evidence, installation, prefix, formula FROM assets WHERE id=-901
        UNION ALL SELECT 904, name, path, version, evidence, installation, prefix, formula FROM assets WHERE id=-902
        UNION ALL SELECT 905, name, '/brew/new/composer', '2.8.2', evidence, installation, prefix, formula FROM assets WHERE id=-901
        UNION ALL SELECT 906, name, path, version, evidence, installation, prefix, formula FROM assets WHERE id=-902;`)
    const latest = (await dashboard()).comparison
    assert.equal(latest.state, 'compared')
    assert.deepEqual([latest.before, latest.after], ['4', '5'])
    assert.deepEqual(latest.changes, [])
    assert.deepEqual(latest.warnings, [])
    const earlier = (await dashboard('/?before=3&after=5')).comparison
    assert.deepEqual(earlier.changes, [{
      name: 'composer', kind: 'Updated', origin: 'Homebrew · composer · /brew', path: '/brew/new/composer', version: '2.8.2',
      previous: { path: '/brew/composer', version: '2.8.1' },
    }])
    assert.deepEqual(earlier.warnings[0].paths, ['/broken'])
    assert.match(earlier.warnings[0].message, /Scan #3/)
    assert.equal((await dashboard('/?before=2&after=4')).comparison.changes.length, 0)
    assert.equal((await dashboard('/?before=3&after=3')).comparison.state, 'invalid')
    assert.equal((await dashboard('/?before=5&after=3')).comparison.state, 'invalid')
    assert.equal((await dashboard('/?before=3&after=99')).comparison.state, 'invalid')
    assert.equal((await send('/?before=x&after=4')).status, 400)
    assert.equal((await send('/?before=3')).status, 400)
    db.exec(`INSERT INTO collections(id, scan_id, source) VALUES
          (907, 4, 'homebrew/formulae'), (908, 5, 'homebrew/formulae');
        INSERT INTO assets(collection_id, name, path, version, evidence, installation, prefix, formula)
          VALUES (907,'PHP','/brew/Cellar/php@8.3/8.3.1','8.3.1','receipt','homebrew','/brew','php@8.3'),
                 (908,'PHP','/brew/Cellar/php@8.3/8.3.2','8.3.2','receipt','homebrew','/brew','php@8.3');`)
    const withPhp = await dashboard()
    assert.equal(withPhp.groups[0].inventory.copies[0].name, 'PHP')
    assert.equal(withPhp.composer.copies.length, 2)
    assert.deepEqual(withPhp.comparison.changes.map(c => [c.name, c.kind]), [['PHP', 'Updated']])
    const legacy = (await dashboard('/?before=3&after=5')).comparison
    assert.equal(legacy.changes.length, 1)
    assert.ok(legacy.warnings.some(w => w.message.includes('Source not scanned')))
    const before = (await dashboard()).checks
    assert.deepEqual(before.composer.map(c => c.status), ['Unknown', 'Unknown'])
    const catalog = before.sources.find(s => s.id === 'composer')
    db.exec("INSERT INTO catalogs(id,attempted_at,error) VALUES ('composer',400,'transport')")
    assert.equal((await dashboard()).checks.composer[0].status, 'Check failed')
    const feed = [{
      ghsa_id: 'GHSA-test-1234-5678', state: 'published', withdrawn_at: null,
      html_url: 'https://github.com/composer/composer/security/advisories/GHSA-test-1234-5678',
      identifiers: [{value: 'CVE-2000-0001'}],
      vulnerabilities: [{package: {ecosystem: 'composer', name: 'composer/composer'},
        vulnerable_version_range: '>=2.0.0,<2.8.2', patched_versions: '2.8.2'}],
    }]
    db.prepare("UPDATE catalogs SET origin=?,generation=2,synced_at=500,attempted_at=500,error=NULL,payload=? WHERE id='composer'")
      .run(catalog.url, Buffer.from(JSON.stringify(feed)))
    const checked = (await dashboard()).checks
    assert.deepEqual(checked.composer.map(c => c.status), ['Checked · no matches', 'Affected'])
    const hit = checked.composer[1]
    assert.deepEqual([hit.scan, hit.generation, hit.findings[0].fixed], ['5', '2', '2.8.2'])
    db.exec("UPDATE catalogs SET attempted_at=600,error='transport' WHERE id='composer'")
    await stop()
    await start()
    const offline = (await dashboard()).checks
    assert.deepEqual(offline.composer, checked.composer)
    const savedSource = offline.sources.find(s => s.id === 'composer')
    assert.equal(savedSource.error, 'Download failed')
    assert.equal(savedSource.syncedAt, 500)
    assert.equal(savedSource.stale, true)
    assert.equal(offline.runtimes[0].status, 'Unknown')
    const insert = db.prepare("INSERT INTO catalogs(id,attempted_at,generation,origin,synced_at,payload) VALUES (?,700,1,?,700,?)")
    function cache(id, data) {
      insert.run(id, offline.sources.find(s => s.id === id).url, Buffer.from(JSON.stringify(data)))
    }
    assert.equal(hit.findings[0].cvss, null)
    assert.equal(hit.findings[0].evidence[0].epss, null)
    const csv = '#model_version:v4,score_date:2026-01-02T12:00:00Z\ncve,epss,percentile\nCVE-2000-0001,0.0123,0.42\n'
    insert.run('epss', offline.sources.find(s => s.id === 'epss').url, gzipSync(csv))
    cache('kev', {dateReleased:'2026-01-03T12:00:00Z',count:1,vulnerabilities:[
      {cveID:'CVE-2000-0002',dateAdded:'2025-12-31'},
    ]})
    feed[0].cvss = {score: 9.1}
    feed[0].updated_at = '2026-01-01T00:00:00Z'
    feed[0].identifiers.push({value:'CVE-2000-0002'})
    db.prepare("UPDATE catalogs SET payload=? WHERE id='composer'").run(Buffer.from(JSON.stringify(feed)))
    db.exec("UPDATE catalogs SET error='transport' WHERE id='epss'")
    const risk = (await dashboard()).checks
    assert.equal(risk.priorities[0].kind, 'Security fix')
    assert.match(risk.priorities[0].reason, /CISA KEV/)
    assert.equal(risk.priorities[0].severity, 'CVSS 9.1')
    const advisory = risk.composer[1].findings[0]
    assert.deepEqual([advisory.cvss,advisory.updated,risk.epssDate,risk.kevDate],[9.1,'2026-01-01','2026-01-02','2026-01-03'])
    assert.deepEqual(advisory.evidence, [
      {cve:'CVE-2000-0001',epss:0.0123,listedOn:null},
      {cve:'CVE-2000-0002',epss:null,listedOn:'2025-12-31'},
    ])
    assert.equal(risk.versions.brew, null)
    assert.equal(risk.composer[0].guidance.source, 'brew')
    assert.equal(risk.composer[1].guidance.source, 'phar')
    assert.equal(risk.composer[1].guidance.command, null)
    assert.notEqual(risk.composer[0].guidance.url, risk.composer[1].guidance.url)
    cache('brew', {name:'composer',tap:'homebrew/core',versions:{stable:'2.8.1'}})
    cache('phar', {stable:[{version:'2.8.3',path:'/download/2.8.3/composer.phar'}]})
    assert.deepEqual((await dashboard()).checks.versions,{brew:['2.8.1'],phar:['2.8.3']})
    cache('php', {result:{name:'php', releases:[
      {name:'8.3', releaseDate:'2023-11-23', eoasFrom:'2025-12-31', eolFrom:'2027-12-31'},
      {name:'7.4', releaseDate:'2019-11-28', eoasFrom:'2021-11-28', eolFrom:'2022-11-28'},
    ]}})
    cache('node', {v18:{start:'2022-04-19', maintenance:'2023-10-18', end:'2025-04-30'}})
    db.exec(`INSERT INTO assets(id,collection_id,name,path,version,evidence,installation,prefix,formula) VALUES
      (-990,908,'PHP','/brew/php74','7.4.1','receipt','homebrew','/brew','php@7.4'),
      (-991,908,'Node.js','/brew/node','18.3.0','receipt','homebrew','/brew','node'),
      (-992,908,'Node.js','/brew/other','28.0.0','receipt','homebrew','/brew','node@28')`)
    const support = (await dashboard()).checks.runtimes
    const ordered = (await dashboard()).checks.priorities
    assert.equal(ordered[0].kind, 'Security fix')
    assert.ok(ordered.slice(1).every(t => t.kind === 'End of life'))
    assert.deepEqual((await dashboard()).checks.priorities, ordered)
    assert.equal(support.length, 4)
    assert.equal(support.find(c => c.series === '7.4').status, 'End of life')
    assert.equal(support.find(c => c.series === '8.3').end, '2027-12-31')
    assert.equal(support.find(c => c.series === '18').status, 'End of life')
    assert.equal(support.find(c => c.series === '28').status, 'Unknown')
    db.exec('DELETE FROM assets WHERE id IN (-990,-991,-992)')
    assert.equal(offline.os, null)
    db.exec("UPDATE os_scans SET outcome='observed', version='15.1', build='24B83' WHERE id=5")
    assert.match((await dashboard()).checks.os.reason, /Sync macOS/)
    function release(ProductVersion, Build) {
      return {ProductName:'macOS', ProductVersion, Build, AllBuilds:[Build], ReleaseType:'OS',ReleaseDate:'2022-01-01T00:00:00Z'}
    }
    cache('macos', {OSVersions:[
      {OSVersion:'Sequoia 15', Latest:release('15.2','24C1'), SecurityReleases:[release('15.1','24B83')]},
      {OSVersion:'Tahoe 26', Latest:release('26.0','25A1'), SecurityReleases:[]},
    ]})
    const policy = async (days,bypass,headers={})=>post({'content-type':'application/json',...headers},'/cooldown',JSON.stringify({days,bypass}))
    const defaults={days:7,bypass:true,unavailable:false}
    assert.deepEqual((await dashboard()).checks.cooldown,defaults)
    for (const headers of [{host:'other'}, {origin:'https://other.test'}, {'x-xsrf-token':'bad'}]) {
      assert.equal((await policy('0','false',headers)).status,403)
    }
    for (const [days,bypass] of [['-1','false'],['31','true'],['365','true'],['1.5','false'],['7','yes']]) {
      assert.equal((await policy(days,bypass)).status,422)
    }
    assert.deepEqual((await dashboard()).checks.cooldown,defaults)
    assert.equal((await policy('30','true')).status,303)
    assert.equal((await dashboard()).checks.cooldown.days,30)
    assert.equal((await policy('7','true')).status,303)
    const today=new Date().toISOString().slice(0,10)+'T00:00:00Z'
    const updateFeed=(security)=>({OSVersions:[
      {OSVersion:'Sequoia 15',Latest:{...release('15.2','24C1'),ReleaseDate:today,UniqueCVEsCount:security?1:0},
        SecurityReleases:[release('15.1','24B83')]},
      {OSVersion:'Tahoe 26',Latest:{...release('26.0','25A1'),ReleaseDate:null},SecurityReleases:[]},
    ]})
    const setOs = value => db.prepare("UPDATE catalogs SET payload=? WHERE id='macos'").run(Buffer.from(JSON.stringify(value)))
    setOs(updateFeed(false))
    const deferred=(await dashboard()).checks.deferred
    assert.equal(deferred.find(i=>i.name==='macOS 15.2').timing,'hold')
    assert.equal(deferred.find(i=>i.name==='macOS 26.0').timing,'unknown')
    setOs(updateFeed(true))
    const update=(await dashboard()).checks.priorities.find(i=>i.name==='macOS 15.2'&&i.timing==='security')
    assert.ok(update?.device)
    const hold=async (extra={})=>{
      const entry={...update.device,source:update.source,path:update.path,name:update.name,
        status:'accepted',reason:'Compatibility test',review:'2099-02-01',...extra}
      assert.equal((await post({'content-type':'application/json'},'/update-decisions',JSON.stringify(entry))).status,303)
      return dashboard()
    }
    for(const bad of [{name:'macOS unknown'},{status:'done'},{reason:' '},{review:'2000-01-01'},{generation:'-1'},{scan:'-1'}]) {
      assert.equal((await hold(bad)).decisionFailed,true)
      assert.equal(db.prepare('SELECT COUNT(*) AS n FROM update_holds').get().n,0)
    }
    assert.equal((await hold()).decisionFailed,false)
    await stop()
    await start()
    const held=(await dashboard()).checks.priorities.filter(i=>i.hold)
    assert.deepEqual(held.map(i=>i.hold),[{reason:'Compatibility test',review:'2099-02-01'}])
    assert.equal(held[0].name,update.name)
    const resumed=await hold({status:'open',reason:'',review:null})
    assert.ok(!resumed.decisionFailed && !resumed.checks.priorities.some(i=>i.hold))
    assert.equal((await policy('7','false')).status,303)
    await stop()
    await start()
    const strict=(await dashboard()).checks
    assert.equal(strict.cooldown.bypass,false)
    assert.ok(strict.deferred.some(i=>i.name==='macOS 15.2'&&i.timing==='hold'))
    assert.equal((await policy('0','false')).status,303)
    assert.equal((await dashboard()).checks.deferred.length,0)
    await policy('7','true')
    setOs({OSVersions:[
      {OSVersion:'Sequoia 15', Latest:release('15.2','24C1'), SecurityReleases:[release('15.1','24B83')]},
      {OSVersion:'Tahoe 26', Latest:release('26.0','25A1'), SecurityReleases:[]},
    ]})
    const mac = (await dashboard()).checks.os
    assert.equal(mac.sameSeries.version, '15.2')
    assert.deepEqual(mac.migration.builds, ['25A1'])
    db.exec("UPDATE catalogs SET error='transport',attempted_at=800 WHERE id='macos'")
    await stop()
    await start()
    const restarted = (await dashboard()).checks
    assert.equal(restarted.priorities.at(-1).kind, 'Routine update')
    assert.deepEqual(restarted.os, mac)
    const sofa = restarted.sources.find(s => s.id === 'macos')
    assert.deepEqual([sofa.stale, sofa.error, sofa.syncedAt], [true, 'Download failed', 700])
    db.exec("UPDATE os_scans SET outcome='unsupported',version=NULL,build=NULL WHERE id=5")
    assert.equal((await dashboard()).checks.os, null)
    await checkDecisions({ post, dashboard, db, stop, start, hit, advisory, feed })
    await checkSbom(send, db)
    const missing = (await dashboard()).checks
    assert.deepEqual(missing.rechecks.map(c=>c.observations[0].status),['Not verified','Not verified'])
    assert.equal(missing.decisions[0].status,'done')
    db.exec("CREATE TRIGGER refuse BEFORE INSERT ON os_scans BEGIN SELECT RAISE(ABORT, 'full'); END")
    assert.equal((await post()).status, 303)
    assert.equal((await dashboard()).saveFailed, true)
    assert.equal((await dashboard()).saveFailed, false)
    assert.equal(db.prepare('SELECT COUNT(*) AS n FROM os_scans').get().n, 7)
    const deviceOnly = (await send('/sbom?scan=3')).body
    await checkProjects({cwd, post, dashboard, db, cache, stop, start})
    await checkGitHub({post,dashboard,send,file,db,logs:()=>serverLogs})
    assert.equal((await send('/sbom?scan=3')).body, deviceOnly)
  } finally {
    db.close()
  }
  writeFileSync(file, 'corrupt database')
  assert.equal((await dashboard()).status, 'unreadable')
  assert.equal((await send('/sbom?scan=2')).status, 500)
})
