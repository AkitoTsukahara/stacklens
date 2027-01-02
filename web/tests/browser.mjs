// Exercise the production bundle with a fixed Inertia page and no network.
import { chromium } from 'playwright-core'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test, before, after } from 'node:test'

const entry = JSON.parse(readFileSync('public/build/manifest.json'))['resources/js/app.ts']
const origin = 'http://127.0.0.1:8000'
let browser
before(async () => { browser = await chromium.launch({ channel: 'chrome' }) })
after(() => browser?.close())

function fixture() {
  const sources = ['packagist','npm','composer','epss','kev','brew','phar','php','node','macos']
    .map(id => ({ id, title: id, url: 'https://example.org/', syncedAt: null, error: null }))
  return {
    projects: [], repositories: [], groups: [], attemptedAt: 1, observedAt: 1, status: 'observed',
    composer: { copies: [], gaps: [] },
    checks: { sources, overview:[], packages: [], impact: {products: []}, priorities: [], composer: [],
      runtimes: [], packageDecisions: [], decisions: [], rechecks: [], checkedAt: 100, versions: {} },
    comparison: { state: 'compared', scans: [{id:'2',at:2},{id:'1',at:1}],
      before:'1', after:'2', changes:[], warnings:[] },
  }
}

async function dashboard(t, props, refresh, locale = 'en-US', blockStorage = false) {
  const page = await browser.newPage({ locale, viewport: {width: 1100, height: 640} })
  const errors = []
  page.on('pageerror', e => errors.push(e.message))
  t.after(async () => { await page.close(); assert.deepEqual(errors, []) })
  page.setDefaultTimeout(5000)
  await page.route('**/*', async route => {
    const request = route.request()
    const url = new URL(request.url())
    assert.equal(url.origin, origin)
    if ([entry.file, ...entry.css].includes(url.pathname.slice(1))) {
      return route.fulfill({ path: 'public/build' + url.pathname })
    }
    if (request.method() === 'POST') {
      assert.ok(refresh, 'Unexpected POST')
      refresh(url.pathname,request.postDataJSON())
    }
    const data = { component:'Dashboard', props, url:'/' + url.search, version:'test' }
    if (request.headers()['x-inertia']) {
      return route.fulfill({json: data, headers: {'x-inertia':'true'}})
    }
    await route.fulfill({contentType: 'text/html', body: `<!doctype html>
      <meta charset="utf-8"><link rel="stylesheet" href="/${entry.css[0]}">
      <div id="app"></div><script data-page="app" type="application/json">${JSON.stringify(data)}</script>
      <script type="module" src="/${entry.file}"></script>`})
  })
  if (blockStorage) await page.addInitScript(() => {
    Object.defineProperty(window,'localStorage',{get(){ throw new DOMException('Blocked','SecurityError') }})
  })
  await page.goto(origin)
  await page.locator('h1').waitFor()
  return page
}

async function focused(locator) {
  await locator.page().waitForFunction(el => {
    const rect = el.getBoundingClientRect()
    return el === document.activeElement && rect.top >= 0 && rect.bottom <= innerHeight
  }, await locator.elementHandle())
  assert.ok(await locator.evaluate(el => {
    const r = el.getBoundingClientRect()
    return document.activeElement === el && r.top >= 0 && r.bottom <= innerHeight
  }))
}

test('sync retains the source and keyboard focus across layout changes and failures', async t => {
  const props = fixture()
  let count = 0
  const page = await dashboard(t, props, path => {
    assert.equal(path, '/sync/node')
    const source = props.checks.sources.find(s => s.id === 'node')
    if (++count === 1) {
      source.syncedAt = 10
      props.checks.priorities = Array.from({length:3}, () => ({kind:'Update', source:'node', reason:'Review '.repeat(24)}))
    } else source.error = 'Sync failed'
  })
  const row = page.locator('#source-node')
  const button = row.locator('button')
  await button.click()
  await row.getByText(/Last success/).waitFor()
  await focused(button)
  await page.keyboard.press('Enter')
  await row.getByText(/Using saved data/).waitFor()
  await focused(button)
  assert.equal(count, 2)
})

test('GET comparison keeps the selection, result position, reload and back navigation', async t => {
  const props = fixture()
  const page = await dashboard(t, props)
  for (const state of ['unchanged', 'changed', 'invalid']) {
    if (state === 'changed') {
      props.comparison.changes = [{name:'tool', kind:'Added', version:'1.0', origin:'Test', path:'/demo'}]
      props.comparison.warnings = [{message:'Gap',paths:[]}]
    }
    if (state === 'invalid') props.comparison.state = 'invalid'
    await page.getByRole('button', {name:'Compare'}).click()
    await page.waitForURL('**/?before=1&after=2#changes')
    await page.locator('#changes').waitFor()
    await focused(page.locator('#changes'))
    if (state === 'changed') await page.getByText('Incomplete comparison').waitFor()
    if (state === 'invalid') await page.getByText(/Choose two saved scans/).waitFor()
    await page.reload()
    await page.locator('#changes').waitFor()
    await focused(page.locator('#changes'))
    await page.goBack()
    await page.waitForURL(origin + '/')
  }
})

test('package filters retain the query and separate hidden, unsynced and incomplete results', async t => {
  const props = fixture()
  const item = { name:'demo', source:'npm', version:'1.0.0', hits:[], complete:false, reason:'notSynced', observed:1 }
  props.checks.packages = [item, {...item,name:'matched',hits:['GHSA-test-1111-2222'],unverified:['GHSA-test-3333-4444','unlinked'],reason:'ranges'},
    {...item,name:'preview',reason:'version'}, {...item,name:'checked',complete:true,reason:null},
    ...Array.from({length:201},(_,i)=>({...item,name:'many-'+i}))]
  const page = await dashboard(t,props)
  const search = page.getByLabel('Filter packages')
  await search.fill('demo')
  await page.getByText(/1 hidden by/).waitFor()
  assert.equal(await page.getByText('Review npm sync').getAttribute('href'),'#source-npm')
  await page.getByText('Show all results').click()
  assert.equal(await search.inputValue(),'demo')
  await page.getByText(/Not synced/).waitFor()
  await search.fill('absent')
  await page.getByText(/No packages match/).waitFor()
  await search.fill('many-')
  await page.getByText(/Showing 1–200 of 201/).waitFor()
  assert.equal(await page.locator('li').count(),200)
  assert.deepEqual(await page.locator('li strong').allTextContents(),Array.from({length:200},(_,i)=>'many-'+i+' 1.0.0'))
  await page.getByRole('button',{name:'Next page'}).press('Enter')
  await page.getByText('Showing 201–201 of 201').waitFor()
  assert.equal(await page.locator('li strong').textContent(),'many-200 1.0.0')
  assert.equal(await search.inputValue(),'many-')
  await page.getByRole('button',{name:'Previous page'}).press('Enter')
  await page.getByText('Showing 1–200 of 201').waitFor()
  await search.fill('checked')
  await page.getByText(/No match in saved ranges/).waitFor()
  await search.fill('preview')
  await page.getByText(/Version unverified/).waitFor()
  await search.fill('matched')
  await page.getByLabel(/Unverified or incomplete/).check()
  await page.getByText(/ranges could not/).waitFor()
  await page.getByText('GHSA-test-1111-2222').waitFor()
  assert.equal(await page.getByText('GHSA-test-3333-4444').getAttribute('href'),'https://osv.dev/vulnerability/GHSA-test-3333-4444')
  assert.equal(await page.getByRole('link',{name:'unlinked'}).count(),0)
  await page.getByText(/Link unavailable/).waitFor()
  await search.fill('3333')
  assert.equal(await page.locator('li').count(),1)
})

test('review targets the exact copy and advisory, runtime and OS without leaking paths', async t => {
  const props = fixture()
  const paths = ['/demo/first', '/demo/second']
  props.composer.copies = paths.map(path => ({path, aliases:[], version:'1.0'}))
  props.checks.composer = paths.map(path => ({
    path, generation:'2', scan:'3', guidance:{source:'brew',steps:'Verify first'},
    findings:['A','B','C','D'].map(id => ({id,aliases:[],evidence:[],url:'https://example.org/'+id})),
  }))
  props.checks.runtimes = ['php','node'].map(source => ({source,path:'/demo/'+source,name:source}))
  props.checks.os = {reason:'OS candidate'}
  props.checks.priorities = [
    {source:'composer',path:paths[1],advisory:'D'}, {source:'node',path:'/demo/node'},
    {source:'macos'}, {source:'composer',path:paths[1],advisory:'missing'},
    {source:'composer',path:paths[0],advisory:'D'},
  ]
  const page = await dashboard(t,props)
  const review = page.getByRole('button',{name:'Review details'})
  await review.first().click()
  await focused(page.locator('#finding-1-3'))
  const copy = page.locator('article').filter({hasText:paths[1]})
  assert.equal(await copy.locator('details[open]').count(),1)
  assert.equal(await copy.locator('a:focus').textContent(),'D')
  assert.equal(await copy.getByText(/Decision ·/).count(),4)
  await copy.getByText(/Update this copy/).waitFor()
  await review.nth(1).click()
  await focused(page.locator('#runtime-1'))
  await review.nth(2).click()
  await focused(page.locator('#os'))
  await page.setViewportSize({width:390,height:640})
  await page.getByText('Show 2 more').click()
  await page.getByText(/Details unavailable/).waitFor()
  assert.equal(await review.count(),4)
  await review.last().press('Enter')
  await focused(page.locator('#finding-0-3'))
  const back = page.getByRole('button',{name:'Back to review'})
  assert.equal(await back.evaluate(b=>b.previousElementSibling.textContent),paths[0])
  assert.equal(await back.evaluate(b=>b.previousElementSibling.previousElementSibling.textContent),'Composer 1.0')
  await page.keyboard.press('Tab')
  await focused(back)
  await page.keyboard.press('Enter')
  await focused(review.last())
  assert.ok(await page.getByText(/Details unavailable/).isVisible())
  assert.equal(page.url(),origin+'/')
})

test('keyboard section jumps keep filters and open details on small and large screens', async t => {
  const props = fixture()
  props.groups = [{title:'Tools',inventory:{gaps:[],copies:Array.from({length:125},(_,i)=>({name:'demo'+i}))}}]
  const page = await dashboard(t,props)
  const nav = page.getByRole('navigation')
  const select = nav.getByRole('combobox')
  const filter = page.getByLabel('Filter installed packages')
  await filter.fill('demo')
  await page.locator('.package summary').first().click()
  for (const width of [390,1100]) {
    await page.setViewportSize({width,height:640})
    for (const id of ['projects','packages','sources','changes','export','inventory']) {
      await select.selectOption(id)
      await select.focus()
      await page.keyboard.press('Tab')
      await page.keyboard.press('Enter')
      const heading = page.locator('#'+id)
      await focused(heading)
      assert.ok(await heading.evaluate(el =>
        el.getBoundingClientRect().top >= document.querySelector('header').getBoundingClientRect().bottom))
    }
    assert.equal(await filter.inputValue(),'demo')
    assert.equal(await page.locator('.package[open]').count(),1)
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  }
})

test('only rendered sections are offered before a scan', async t => {
  const page = await dashboard(t,{...fixture(), attemptedAt:null, observedAt:null, status:'empty', checks:null, comparison:null})
  const options = await page.locator('nav option').evaluateAll(opts =>
    opts.map(o => document.getElementById(o.value)?.id))
  assert.deepEqual(options,['top','os','projects','github','composer'])
})

test('the scan scope and sharing summary opens locally before any scan', async t => {
  const page = await dashboard(t,{...fixture(), attemptedAt:null, observedAt:null, status:'empty', checks:null, comparison:null})
  await page.setViewportSize({width:375,height:750})
  const requests = []
  page.on('request', request => requests.push(request.method()))
  const summary = page.getByText('What does StackLens scan and share?')
  assert.ok(await summary.evaluate(el => el.getBoundingClientRect().bottom < innerHeight))
  await summary.focus()
  await page.keyboard.press('Enter')
  await page.getByText(/Scan results stay on this Mac/).waitFor()
  await page.getByText(/Sync contacts the selected public feed/).waitFor()
  await page.getByText(/Do not forward the port/).waitFor()
  await summary.click()
  assert.deepEqual(requests,[])
  for (const kind of ['Privacy','Security']) {
    const link = page.getByRole('link',{name:kind+' policy'})
    assert.equal(await link.getAttribute('href'),'/'+kind.toLowerCase()+'.html')
    assert.match(await link.getAttribute('rel'), /noreferrer/)
    assert.ok(await link.evaluate(el => el.getBoundingClientRect().bottom < innerHeight))
  }
  assert.equal(page.url(),origin+'/')
})

function decisionFixture() {
  const p=fixture()
  const path='/demo/composer'
  p.composer.copies=[{path,aliases:[],version:'1.0'}]
  p.checks.composer=[{path,scan:'2',generation:'1',findings:[{id:'GHSA-demo',aliases:[],evidence:[],url:'https://example.org/a'}]}]
  p.checks.priorities=[{path,source:'composer',advisory:'GHSA-demo',kind:'Review'}]
  return p
}

async function editDecision(page) {
  await page.getByText('Review details').first().click()
  await page.locator('summary').filter({hasText:/^Decision ·/}).click()
  return page.locator('form').filter({hasText:'Save decision'})
}

for(const disappears of [false,true]) {
  test('stale submission retains a separate draft after a scan, removed='+disappears,async t=>{
    const p=decisionFixture()
    const page=await dashboard(t,p,(url)=>{
      assert.equal(url,'/decisions')
      p.decisionFailed=true
      p.decisionMessage='This finding changed.'
      p.checks.composer[0].scan='3'
      if(disappears) p.checks.composer=[]
    })
    const form=await editDecision(page)
    await form.locator('select').selectOption('accepted')
    await form.locator('textarea').fill('Draft only')
    await form.locator('input').fill('2099-02-01')
    await form.locator('button').click()
    await focused(page.locator('#unsaved'))
    const panel=page.locator('#unsaved').locator('..')
    for(const s of ['This finding changed.','Draft only','Risk accepted','2099-02-01','Scan #2']) {
      assert.ok((await panel.innerText()).includes(s),s)
    }
    if(!disappears) assert.equal(await form.locator('textarea').inputValue(),'')
    assert.equal(page.url(),origin+'/')
    assert.equal(await page.locator('#decisions').count(),0)
    await panel.getByText('Dismiss draft').click()
    assert.equal(await page.locator('#unsaved').count(),0)
  })
}

test('decision changes require an edit, including after reload',async t=>{
  const p=decisionFixture()
  const page=await dashboard(t,p,(url,body)=>{
    assert.equal(url,'/decisions')
    p.checks.decisions.unshift({...body,at:2,due:false})
    p.decisionMessage='Saved'
  })
  let form=await editDecision(page)
  const save=async()=>{
    const count=p.checks.decisions.length
    await form.locator('button').click()
    await page.locator('#decisions').waitFor()
    await page.waitForFunction(()=>document.querySelector('form textarea')?.disabled===false)
    assert.equal(p.checks.decisions.length,count+1)
    assert.ok(await form.locator('button').isDisabled())
  }
  assert.ok(await form.locator('button').isDisabled())
  await form.locator('select').selectOption('accepted')
  await form.locator('textarea').fill('Fixture')
  await form.locator('input').fill('2099-01-01')
  await save()
  await page.reload()
  form=await editDecision(page)
  assert.equal(await form.locator('select').inputValue(),'accepted')
  assert.ok(await form.locator('button').isDisabled())
  await form.locator('input').fill('2099-01-02')
  await save()
  await form.locator('textarea').fill('New reason')
  await save()
  await form.locator('select').selectOption('open')
  await save()
  assert.deepEqual(p.checks.decisions.map(d=>d.status),['open','accepted','accepted','accepted'])
})

test('priorities show decisions only for the matching copy and advisory', async t=>{
  const p=decisionFixture()
  const row=p.checks.priorities[0]
  p.checks.priorities.push({...row,path:'/demo/other'},{...row,advisory:'other'})
  p.checks.decisions=[{...row,status:'accepted',scan:'1',review:'2000-01-01',due:true,at:1},{...row,status:'done',scan:'1',at:0}]
  const page=await dashboard(t,p)
  const rows=page.locator('#review').locator('..').locator('li')
  assert.match(await rows.first().innerText(),/Risk accepted.*Scan #1.*Review due/)
  assert.equal(await rows.filter({hasText:'No decision recorded'}).count(),2)
  p.checks.decisions=null
  await page.reload()
  await rows.first().waitFor()
  assert.equal(await rows.filter({hasText:'Decision history unavailable'}).count(),3)
})

test('failed locks remain visible across searches until the next successful project scan', async t => {
  const props = fixture()
  const lock = {name:'composer.lock',packages:[],state:'Parsed',incomplete:false}
  props.projects = [{id:'1',root:'/demo',active:true,latest:{at:1,tools:[],locks:[lock]}}]
  const item = {name:'test',source:'npm',observed:1,hits:[],complete:true}
  props.checks.packages = [item]
  let scans = 0
  const page = await dashboard(t,props,() => {
    lock.incomplete = ++scans === 1
    lock.state = lock.incomplete ? 'Invalid JSON' : 'Parsed'
    props.checks.packages = lock.incomplete ? [] : [item]
  })
  const scan = page.getByRole('button',{name:'Scan projects'})
  await scan.click()
  await page.getByText(/Incomplete inventory/).waitFor()
  await page.getByText(/No recorded packages/).waitFor()
  await page.getByRole('link',{name:'/demo · composer.lock'}).click()
  await focused(page.locator('#project-1'))
  await scan.click()
  await page.getByLabel('Filter packages').fill('absent')
  await page.getByText(/No packages match/).waitFor()
  assert.equal(await page.getByText(/Incomplete inventory/).count(),0)
})

test('inactive projects are opt-in before counts, source suggestions and pagination', async t => {
  const props = fixture()
  const item = {scope:'/old',name:'same',source:'npm',observed:1,inactive:true,hits:[],complete:false,reason:'notSynced'}
  props.projects = [{id:'1',root:'/old',active:false,latest:{at:1,tools:[],locks:[{name:'package-lock.json',state:'Unsupported',incomplete:true}]}}]
  props.checks.packages = Array.from({length:200},(_,i)=>({...item,position:String(i)}))
  const page = await dashboard(t,props,()=>props.checks.packages.splice(0,199))
  const toggle = page.getByLabel('Include inactive projects')
  await page.getByText(/No recorded packages/).waitFor()
  await toggle.check()
  await page.getByLabel(/Unverified or incomplete \(200\)/).check()
  await page.getByText('Showing 1–200 of 200').waitFor()
  assert.equal(await page.getByText('Next page').count(),0)
  props.checks.packages.push({...item,inactive:false,scope:'Global',source:'packagist',reason:'ranges',unverified:['GHSA-demo-2222-3333']})
  await page.reload()
  await page.getByLabel('Filter packages').fill('same')
  await page.getByLabel(/Unverified or incomplete \(1\)/).check()
  await page.getByText('GHSA-demo-2222-3333').waitFor()
  assert.equal(await page.getByText('Review npm sync').count(),0)
  assert.equal(await page.getByText(/Incomplete inventory/).count(),0)
  await toggle.check()
  await page.getByText('Review npm sync').waitFor()
  await page.getByText(/Incomplete inventory/).waitFor()
  await page.getByText('Next page').click()
  await page.getByText('Showing 201–201 of 201').waitFor()
  await page.locator('#source-node button').click()
  await page.getByText('Showing 1–2 of 2').waitFor()
  await toggle.uncheck()
  await page.getByText('Showing 1–1 of 1').waitFor()
})

test('comparison recovers from unknown scans and keeps To newer than From', async t => {
  const props = fixture()
  const scans = [{id:'10',at:1},{id:'9',at:3},{id:'8',at:2}]
  props.comparison = {state:'invalid',scans}
  const page = await dashboard(t,props)
  await page.goto(origin+'/?before=99&after=10#changes')
  await focused(page.locator('#changes'))
  const from = page.locator('select[name=before]')
  const to = page.locator('select[name=after]')
  assert.equal(await from.inputValue(),'9')
  assert.equal(await to.inputValue(),'10')
  assert.equal(await to.locator('option:disabled').count(),2)
  await from.selectOption('8')
  await to.selectOption('9')
  await from.selectOption('9')
  assert.equal(await to.inputValue(),'10')
  await from.selectOption('8')
  await to.selectOption('9')
  props.comparison = {...fixture().comparison,scans,before:'8',after:'9'}
  await page.getByRole('button',{name:'Compare'}).press('Enter')
  await page.waitForURL('**/?before=8&after=9#changes')
  await page.reload()
  await focused(page.locator('#changes'))
  assert.equal(await from.inputValue(),'8')
  assert.equal(await to.inputValue(),'9')
  props.comparison = {state:'invalid',scans}
  await page.goto(origin+'/?before=10&after=9#changes')
  props.comparison = {...fixture().comparison,scans,before:'9',after:'10'}
  await page.getByText('Show latest scans').press('Enter')
  await page.waitForURL(origin+'/#changes')
  await focused(page.locator('#changes'))
})

test('empty review distinguishes unavailable sources and gaps from completed checks',async t => {
  const props = fixture()
  props.checks.os = {incomplete:true,reason:'No feed'}
  props.checks.runtimes = [{source:'php',path:'/demo/php',status:'Unknown'}]
  const page = await dashboard(t,props)
  const review = page.locator('section').filter({has:page.locator('#review')})
  await review.getByText(/Assessment incomplete/).waitFor()
  const links = () => review.locator('a').evaluateAll(links=>links.map(a=>a.hash))
  assert.deepEqual(await links(),['#source-php','#source-macos','#os','#runtimes'])
  await review.getByText('php',{exact:true}).click()
  assert.equal(new URL(page.url()).hash,'#source-php')
  const mac = props.checks.sources.find(s=>s.id==='macos')
  const php = props.checks.sources.find(s=>s.id==='php')
  mac.syncedAt = 1
  props.checks.os.incomplete = false
  php.error = 'Failed'
  await page.reload()
  await review.getByText(/No usable copy/).waitFor()
  assert.deepEqual(await links(),['#source-php','#runtimes'])
  php.syncedAt = 1
  props.checks.runtimes[0].status = 'Supported'
  await page.reload()
  await review.getByText(/Using saved data/).waitFor()
  php.error = null
  await page.reload()
  await review.getByText(/No priority candidates/).waitFor()
  assert.deepEqual(await links(),[])
})

test('device and project scan times are independent of registration',async t => {
  const props = {...fixture(),attemptedAt:null,observedAt:null,status:'empty',comparison:null}
  const page = await dashboard(t,props)
  const title = page.locator('.title')
  await title.getByText(/No device scans yet/).waitFor()
  assert.doesNotMatch(await title.innerText(),/project scan/)
  props.projects = [{root:'/demo',id:'1',active:true,latest:null}]
  await page.reload()
  await title.getByText('No project scans yet').waitFor()
  props.projects[0].latest = {at:9000,tools:[],locks:[]}
  await page.reload()
  await title.getByText(/No device scans yet/).waitFor()
  const project = title.locator('p')
  const previous = await project.innerText()
  assert.match(previous,/Last project scan/)
  Object.assign(props,{attemptedAt:123,observedAt:123,status:'observed'})
  await page.reload()
  await title.getByText(/Last device scan/).waitFor()
  assert.equal(await project.innerText(),previous)
  props.projects = []
  await page.reload()
  await title.getByText(/Last device scan/).waitFor()
  assert.doesNotMatch(await title.innerText(),/project scan/)
})

function dependency(scope, overrides={}) {
  const risk={id:'GHSA-demo-1234-5678',severity:'Critical',cvss:9.8,fixed:'2.0.0',evidence:[
    {cve:'CVE-2000-0001',epss:0.0123,listedOn:null},
    {cve:'CVE-2000-0002',epss:null,listedOn:'2025-12-31'}
  ],...overrides}
  return {name:'@demo/parser',version:'1.2.0',source:'npm',position:'package-lock.json · node_modules/@demo/parser',
    scope,observed:1,scan:'1',generation:'1',inactive:false,hits:[risk.id],risks:[risk],complete:true,unverified:[]}
}
test('package evidence keeps CVEs separate, including missing data and stale sources',async t=>{
  const props=fixture()
  props.checks.packages=[dependency('/demo/one'),dependency('/demo/two',{id:'GHSA-zzzz-zzzz-zzzz',severity:'Unknown',cvss:null,fixed:null,evidence:[]})]
  Object.assign(props.checks.sources.find(s=>s.id==='npm'),{syncedAt:10,stale:true,error:'Failed'})
  Object.assign(props.checks,{epssDate:'2026-01-01',kevDate:'2026-01-02'})
  const page=await dashboard(t,props)
  const list=page.locator('#packages').locator('..')
  await list.getByText(/No rating in saved data/).waitFor()
  await list.getByLabel('Filter packages').fill('CVE-2000-0001')
  const row=list.locator('li')
  assert.equal(await row.count(),1)
  const text=await row.innerText()
  assert.match(text,/Critical.*CVSS v3 9.8.*Upstream fix 2.0.0/s)
  assert.match(text,/0001.*1.230%.*Not listed.*0002.*EPSS · Unknown.*confirmed.*2025-12-31/s)
  assert.match(text,/Stale feed.*Last sync failed/)
})

function overviewFixture(){
  const props={...fixture(),attemptedAt:null,observedAt:null,status:'empty',comparison:null}
  const one=dependency('/demo/shop'), two={...dependency('/demo/admin'),version:'1.1.0'}
  const other={...dependency('/demo/other',{id:'GHSA-demo-2222-3333',severity:'Unknown',cvss:null,evidence:[],fixed:null}),name:'@demo/other'}
  const unchecked={...one,hits:[],risks:[],name:'unverified',complete:false,reason:'notSynced',source:'packagist'}
  props.checks.packages=[one,two,other,unchecked,{...one,inactive:true}]
  props.checks.overview=[{source:'npm',name:one.name,rows:[0,1],severity:'Critical',id:one.hits[0],environments:2,exploited:true},
    {source:'npm',name:other.name,rows:[2],severity:'Unknown',id:other.hits[0],environments:1,exploited:false}]
  props.checks.priorities=[{source:'npm',name:two.name,kind:'Security fix',path:two.scope,package:1,advisory:two.hits[0]}]
  return props
}
test('project-only overview keeps scope, severity and exact target across keyboard navigation',async t=>{
  const page=await dashboard(t,overviewFixture())
  await page.setViewportSize({width:390,height:710})
  const card=page.locator('section[aria-labelledby=dependencies]')
  await card.getByText('2 advisories across 4 package entries').waitFor()
  await card.getByRole('button',{name:'Critical 1'}).click()
  assert.equal(await card.locator('summary').count(),1)
  assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
  await card.locator('summary').press('Enter')
  const inspect=card.getByText('Inspect finding').last()
  await inspect.press('Enter')
  const target=page.locator('#dependency-detail')
  await focused(target)
  assert.match(await target.locator('..').innerText(),/1.1.0.*admin/s)
  await page.getByText('Back to list').press('Enter')
  await focused(inspect)
  await card.getByRole('button',{name:'Unknown 1'}).click()
  await card.getByText('@demo/other').waitFor()
  const review=page.getByText('Review details')
  await review.press('Enter')
  await focused(target)
  assert.match(await target.locator('..').innerText(),/admin/)
  await page.getByText('Back to list').press('Enter')
  await focused(review)
  await card.getByText('1 unverified or incomplete entry').click()
  await focused(page.locator('#packages'))
  await page.getByText('Showing 1–1 of 1').waitFor()
  assert.equal(page.url(),origin+'/')
})

test('package decisions stay local to a position, retain drafts and never clear a detection',async t=>{
  const props=overviewFixture()
  const page=await dashboard(t,props,(url,body)=>{
    assert.equal(url,'/package-decisions')
    assert.equal(body.scope,'/demo/admin')
    assert.equal(body.source,'npm')
    assert.equal(body.name,'@demo/parser')
    assert.equal(body.version,'1.1.0')
    assert.equal(body.advisory,'GHSA-demo-1234-5678')
    const stale=!!props.checks.packageDecisions.length
    if(stale) props.checks.packages[1].scan='2'
    else props.checks.packageDecisions.unshift({...body,at:20,due:false})
    Object.assign(props,{decisionFailed:stale,decisionMessage:stale?'Finding changed':'Saved'})
  })
  const detail=page.locator('#dependency-detail').locator('..')
  const open=page.getByText('Review details')
  await open.press('Enter')
  await detail.locator('summary').click()
  await detail.locator('select').selectOption('done')
  await detail.locator('textarea').fill('Check this deployment')
  await detail.getByText('Save decision').click()
  await page.locator('#package-history').waitFor()
  await page.getByText(/Last decision · Done/).waitFor()
  await page.getByText('2 advisories across 4 package entries').waitFor()
  assert.equal(await detail.getByText('Save decision').isDisabled(),true)
  await page.reload()
  await page.getByText('Review decision',{exact:true}).first().click()
  await detail.getByText('Decision · Not recorded').waitFor()
  await open.click()
  await detail.getByText('Decision · Done').click()
  await detail.locator('select').selectOption('investigating')
  await detail.locator('textarea').fill('Keep this draft')
  await detail.getByText('Save decision').click()
  await focused(page.locator('#unsaved'))
  await page.getByText('Keep this draft').waitFor()
  assert.equal(props.checks.packageDecisions.length,1)
  await open.click()
  await detail.locator('summary').click()
  await detail.getByText(/Previous observation/).waitFor()
  assert.equal(await detail.locator('select').inputValue(),'')
  assert.equal(page.url(),origin+'/')
})

test('package review deadlines and unreadable history remain distinct',async t=>{
  const props=overviewFixture()
  const item=props.checks.packages[1]
  props.checks.packageDecisions=[{...item,advisory:item.hits[0],status:'accepted',review:'2026-01-01',due:true,at:1}]
  const page=await dashboard(t,props)
  await page.locator('#review').locator('..').getByText('Review due 2026-01-01 UTC',{exact:false}).waitFor()
  props.checks.packageDecisions=null
  await page.reload()
  await page.getByText('Review details').click()
  await page.getByText(/Saving disabled/).waitFor()
  assert.equal(await page.getByText('Save decision').count(),0)
})

test('Japanese follows the browser, preserves identifiers and switches without navigation or requests', async t => {
  const p = overviewFixture()
  p.githubMessage = 'Select an active repository first.'
  p.checks.sources.find(s=>s.id==='macos').title='macOS releases · SOFA'
  p.projects = [{id:1,root:'/demo/Open',active:true,latest:{at:1,headReason:'Missing .git',tools:[],
    locks:[{name:'composer.lock',state:'Future format'}]}}]
  const page = await dashboard(t,p,null,'ja-JP')
  assert.equal(await page.locator('html').getAttribute('lang'),'ja')
  assert.equal(await page.title(),'StackLens · ソフトウェア資産')
  assert.match(await page.innerText('body'),/先に有効なリポジトリを選択/)
  assert.equal(await page.getByRole('button',{name:'同期する情報源 · macOS のリリース · SOFA'}).count(),1)
  assert.match(await page.innerText('body'),/\.git がありません/)
  assert.match(await page.innerText('body'),/Future format/)
  assert.match(await page.innerText('body'),/\/demo\/Open/)
  const requests = []
  page.on('request', request => requests.push(request.url()))
  await page.getByRole('button',{name:'緊急 1'}).click()
  await page.getByLabel('パッケージを絞り込む').fill('Open')
  for (const width of [390,1100]) {
    await page.setViewportSize({width,height:800})
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    assert.ok(await page.locator("nav select").evaluate(el=>el.offsetWidth > 120))
    assert.equal(await page.locator("nav button").evaluate(el=>getComputedStyle(el).whiteSpace),"nowrap")
  }
  await page.getByRole('button',{name:'English',exact:true}).press('Enter')
  assert.equal(await page.locator('html').getAttribute('lang'),'en')
  assert.equal(await page.getByLabel('Filter packages').inputValue(),'Open')
  assert.equal(await page.getByRole('button',{name:'Critical 1'}).getAttribute('aria-pressed'),'true')
  assert.deepEqual(requests,[])
  await page.reload()
  await page.getByRole('heading',{name:'Local inventory'}).waitFor()
  assert.equal(await page.evaluate(()=>localStorage.getItem('stacklens.language')),'en')
})

test('switching preserves unsaved decisions even without browser storage',async t=>{
  const page=await dashboard(t,decisionFixture(),null,'fr-FR',true)
  const form=await editDecision(page)
  await form.locator('select').selectOption('accepted')
  await form.locator('textarea').fill('Open')
  await form.locator('input').fill('2099-02-01')
  await page.getByRole('button',{name:'日本語',exact:true}).click()
  const translated=page.locator('form').filter({hasText:'判断を保存'})
  assert.equal(await translated.locator('select').inputValue(),'accepted')
  assert.equal(await translated.locator('textarea').inputValue(),'Open')
  assert.equal(await translated.locator('input').inputValue(),'2099-02-01')
  await page.reload()
  await page.getByRole('heading',{name:'Local inventory'}).waitFor()
})

test('GitHub issue inbox distinguishes failed, empty, new and inactive snapshots',async t=>{
  const p=fixture()
  const empty={attempted:null,success:null,rows:null,error:null}
  const repo={active:true,sbom:empty,alerts:empty}
  const rows=Array.from({length:26},(_,i)=>({number:26-i,title:'問い合わせ <b>Open</b>',isNew:i===0,createdAt:100}))
  const snapshot={...empty,success:200,rows}
  p.repositories=[
    {...repo,id:'1',name:'demo/shop',issues:snapshot},
    {...repo,id:'2',name:'demo/empty',issues:{...snapshot,rows:[]}},
    {...repo,id:'3',name:'demo/old',issues:{...snapshot,error:'GitHub request failed or rate limited.'}},
    {...repo,id:'4',name:'demo/off',active:false,issues:snapshot},
    {...repo,id:'5',name:'demo/first',issues:empty}
  ]
  let posted
  const page=await dashboard(t,p,(url,body)=>{posted={url,body}},'ja-JP')
  await page.getByText('直近の取得で見つかった GitHub の新着 Issue · 1').click()
  await focused(page.locator('#github'))
  const issues=page.locator('details.issues')
  assert.match(await issues.first().innerText(),/未完了の Issue · 26.*新着 1/s)
  await issues.first().locator('summary').click()
  const links=issues.first().locator('a')
  assert.equal(await links.count(),25)
  assert.equal(await links.first().getAttribute('href'),'https://github.com/demo/shop/issues/26')
  assert.equal(await links.first().innerText(),'#26 問い合わせ <b>Open</b>')
  await issues.first().getByText('さらに Issue を表示').click()
  assert.equal(await links.count(),26)
  await issues.nth(1).locator('summary').click()
  assert.match(await issues.nth(1).innerText(),/未完了の Issue はありません/)
  await issues.nth(2).locator('summary').click()
  assert.match(await issues.nth(2).innerText(),/前回成功時の結果/)
  assert.match(await issues.nth(4).innerText(),/未取得/)
  assert.equal(await page.locator('button[value=issues]').count(),4)
  await page.getByRole('button',{name:'English',exact:true}).click()
  assert.match(await issues.first().innerText(),/Open issues · 26/)
  const token='github_pat_only_a_fake_value'
  await page.locator('input[type=password]').first().fill(token)
  const response=page.waitForResponse(r=>r.request().method()==='POST')
  await page.locator('button[value=issues]').first().click()
  assert.equal((await response).request().headers().authorization,'Bearer '+token)
  assert.deepEqual(posted,{url:'/github',body:{action:'issues',value:'1'}})
  assert.equal(await page.locator('input[type=password]').first().inputValue(),'')
})

test('cooldown shows security prompts, keeps findings and allows editing in both languages',async t=>{
  const p=overviewFixture()
  p.checks.cooldown={days:7,bypass:true,unavailable:false}
  p.checks.priorities[0].timing='security'
  p.checks.deferred=[{source:'macos',name:'macOS 15.2',kind:'Routine update',timing:'hold',until:1234567},
    {source:'macos',name:'macOS 26',kind:'Routine update',timing:'unknown'}]
  const page=await dashboard(t,p,(url,body)=>{
    assert.equal(url,'/cooldown')
    assert.deepEqual(body,{days:'3',bypass:'false'})
    p.cooldownSaved=true
    p.checks.cooldown={days:3,bypass:false,unavailable:false}
    p.checks.deferred.push({...p.checks.priorities[0],timing:'unknown'})
    p.checks.priorities=[]
  })
  await page.getByText('Security alert · Review now').waitFor()
  await page.locator('.deferred summary').click()
  await page.getByText(/Waiting until/).waitFor()
  await page.getByText(/Release date unknown/).waitFor()
  await page.locator('.cooldown summary').click()
  const days=page.getByRole('spinbutton')
  const bypass=page.locator('.cooldown input[type=checkbox]')
  assert.equal(await days.inputValue(),'7')
  assert.ok(await bypass.isChecked())
  await days.fill('366')
  assert.ok(!await days.evaluate(el=>el.checkValidity()))
  await days.fill('3')
  await bypass.uncheck()
  await page.getByRole('button',{name:'日本語',exact:true}).click()
  await page.getByRole('button',{name:'設定を保存'}).click()
  await page.getByText('設定を保存しました。').waitFor()
  assert.equal(await page.getByText(/今すぐ確認してください/).count(),0)
  assert.equal(await page.getByText(/候補はまだありません/).count(),0)
  assert.equal(await page.locator('[aria-labelledby=dependencies] summary').count(),2)
  await page.reload()
  await page.locator('.cooldown summary').click()
  assert.equal(await days.inputValue(),'3')
  assert.ok(!await bypass.isChecked())
})
