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
      await refresh(url.pathname,request.postDataJSON())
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

async function visit(page, id) {
  const nav = page.locator('nav')
  if (!await nav.isVisible()) await page.locator('header .toggle').click()
  await nav.locator('a[href="#'+id+'"]').click()
  await page.locator('#'+id).waitFor()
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

for (const locale of ['ja-JP','en-US']) test('first visit to offline restore instructions · '+locale, async t=>{
  const props={...fixture(),attemptedAt:null,observedAt:null,status:'empty',comparison:null,composer:null,backups:{packaged:true,ids:[]}}
  const requests=[]
  const ids=['sl-1785650401-000','sl-1785650400-000']
  const page=await dashboard(t,props,path=>{
    requests.push(path)
    if(path==='/scans') Object.assign(props,{status:'observed',attemptedAt:100,observedAt:100,version:'15.1',build:'fixture'})
    if(path==='/sync/macos') props.checks.sources.at(-1).syncedAt=120
    if(path==='/backups'){
      if(props.backupResult==='failed') {props.backups.ids=ids;props.backupResult=ids[0]}
      else props.backupResult='failed'
    }
  },locale)
  if(locale==='ja-JP') await page.setViewportSize({width:375,height:730})
  await page.locator('.start summary').first().click()
  assert.deepEqual(requests,[])
  await page.locator('button.scan').click()
  await page.locator('.start').waitFor({state:'detached'})
  assert.deepEqual(requests,['/scans'])
  await visit(page,'sources')
  await page.locator('#source-macos button').click()
  await page.waitForFunction(()=>!document.querySelector('#source-macos button').disabled)
  await visit(page,'settings')
  const backups=page.locator('.backups')
  await backups.locator('button').click()
  await backups.getByText(/空き容量|free space/).waitFor()
  await backups.locator('button').click()
  await backups.locator('summary').click()
  assert.match(await backups.locator('details code').innerText(),/sl-1785650401-000/)
  await backups.locator('select').selectOption(ids[1])
  assert.equal(await backups.locator('details code').innerText(),'stacklens restore '+ids[1]+' --confirm')
  assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
  assert.deepEqual(requests,['/scans','/sync/macos','/backups','/backups'])
})

test('setup tracks a successful check, separates stale data and ignores inactive folders',async t=>{
  const props=fixture()
  props.projects=[{id:'1',active:false,root:'/demo/inactive',latest:{at:50,locks:[],tools:[]}}]
  const feed=props.checks.sources.at(-1)
  const page=await dashboard(t,props,path=>{
    assert.equal(path,'/sync/macos')
    feed.syncedAt=50
    props.checks.os={incomplete:false,reason:'current'}
  },'ja-JP')
  const setup=page.locator('.setup')
  await setup.getByText(/1 \/ 2/).waitFor()
  assert.match(await page.locator('.steps a[href="#projects"]').innerText(),/任意/)
  await setup.getByRole('button').click()
  await setup.getByText(/基本設定完了/).waitFor()
  assert.ok(!await setup.locator('details').evaluate(d=>d.open))
  await visit(page,'settings')
  await page.locator('a[href="#setup"]').click()
  await setup.locator('details[open]').waitFor()
  feed.error='offline'
  await page.reload()
  await setup.getByText(/同期失敗/).waitFor()
  Object.assign(props,{status:'invalid',attemptedAt:99})
  await page.reload()
  await setup.getByText(/0 \/ 2/).waitFor()
  await page.getByText(/直近のスキャン失敗/).waitFor()
})

test('project controls stay separated',async t=>{
  const props=fixture()
  props.projects=[{id:'1',active:true,root:'/demo/shop',latest:{at:1785650400,head:'ab12cd',tools:[],locks:[]}}]
  for(const locale of ['ja-JP','en-US']){
    const page=await dashboard(t,props,null,locale)
    await visit(page,'projects')
    const row=page.locator('#project-1')
    for(const width of [1280,375,320]){
      await page.setViewportSize({width,height:720})
      const boxes=await row.locator('button').evaluateAll(buttons=>buttons.map(b=>{
        const {left,right,top,bottom}=b.getBoundingClientRect()
        return {left,right,top,bottom}
      }))
      const [a,b]=boxes
      assert.equal(boxes.length,3)
      const c=boxes[2]
      assert.ok(Math.max(c.left-b.right,c.top-b.bottom)>=16)
      assert.ok(Math.max(b.left-a.right,b.top-a.bottom)>=16,locale+' '+width)
      assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    }
    // Simulate an even narrower column so the second control wraps.
    await row.locator('.project-actions').evaluate(el=>{el.style.width='6rem'})
    const gap=await row.locator('button').evaluateAll(([first,second])=>
      second.getBoundingClientRect().top-first.getBoundingClientRect().bottom)
    assert.ok(gap>=16)
    const review=row.getByRole('button',{name:locale==='ja-JP'?'検出を確認':'Review findings'})
    const remove=row.getByRole('button',{name:locale==='ja-JP'?'削除':'Remove'})
    await review.focus()
    await review.press('Tab')
    await focused(row.getByRole('button',{name:locale==='ja-JP'?'このフォルダをスキャン':'Scan this folder'}))
    await page.keyboard.press('Tab')
    await focused(remove)
  }
})

test('folder findings stay in place and isolate decisions, filters and scroll',async t=>{
  const p=overviewFixture()
  p.projects=[{id:'1',root:'/demo/shop',active:true,latest:{at:1,tools:[],locks:[]}}]
  const page=await dashboard(t,p)
  await visit(page,'projects')
  const review=page.locator('#project-1 .review-findings')
  const drawer=page.getByRole('dialog',{name:'Review findings · /demo/shop'})
  for(const width of [1280,320]){
    await page.setViewportSize({width,height:720})
    await review.focus()
    const before=await page.evaluate(()=>[location.href,scrollY,history.length])
    await review.press('Enter')
    const close=drawer.getByRole('button',{name:'Close',exact:true})
    await focused(close)
    await drawer.evaluate(el=>Promise.all(el.getAnimations().map(a=>a.finished)))
    const box=await drawer.boundingBox()
    assert.equal(box.x+box.width,width)
    assert.equal(box.width,Math.min(704,width))
    assert.equal(await drawer.locator('.content').evaluate(el=>el.scrollWidth<=el.clientWidth),true)
    assert.doesNotMatch(await drawer.innerText(),/demo\/admin|@demo\/other/)
    await drawer.getByLabel('Filter packages').fill('parser')
    await drawer.getByText(/Decision ·/).click()
    await drawer.getByLabel('Reason').fill('local note')
    await drawer.getByText(/Ask an agent/).click()
    await drawer.getByLabel('Review and edit the prompt').waitFor()
    if(width===320) await close.click()
    else await page.mouse.click(50,300)
    await focused(review)
    assert.deepEqual(await page.evaluate(()=>[location.href,scrollY,history.length]),before)
  }
  await review.click()
  await drawer.getByText(/Decision ·/).click()
  assert.equal(await drawer.getByLabel('Reason').inputValue(),'local note')
  await drawer.locator('a[href="#source-npm"]').first().click()
  await drawer.waitFor({state:'hidden'})
  await focused(page.locator('#source-npm'))
})

test('a decision in the folder drawer saves in place and a rejected edit remains recoverable',async t=>{
  const props=overviewFixture()
  props.projects=[{id:'1',root:'/demo/shop',active:true,latest:{at:1,tools:[],locks:[]}}]
  const page=await dashboard(t,props,(url,body)=>{
    assert.equal(url,'/package-decisions')
    assert.equal(body.scope,'/demo/shop')
    assert.equal(body.position,props.checks.packages[0].position)
    const stale=!!props.checks.packageDecisions.length
    if(stale) props.checks.packages[0].scan='2'
    else props.checks.packageDecisions.push({...body,at:20,due:false})
    Object.assign(props,{decisionFailed:stale,decisionMessage:stale?'Finding changed':'Saved'})
  })
  await visit(page,'projects')
  await page.locator('#project-1 .review-findings').click()
  const drawer=page.getByRole('dialog')
  await drawer.getByText(/Decision ·/).click()
  await drawer.locator('select').selectOption('done')
  await drawer.getByText('Save decision').click()
  await drawer.getByText('Saved',{exact:true}).waitFor()
  assert.equal(new URL(page.url()).hash,'#projects')
  await drawer.getByLabel('Reason').fill('Keep this draft')
  await drawer.getByText('Save decision').click()
  await drawer.waitFor({state:'hidden'})
  await focused(page.locator('#unsaved'))
  await page.getByText('Keep this draft',{exact:true}).waitFor()
  assert.equal(new URL(page.url()).hash,'#projects')
})

test('subfolder scope rescans the selected project and surfaces incomplete traversal',async t=>{
  const props=fixture()
  const project={id:'1',active:true,root:'/demo/shop',subfolders:false,searchIncomplete:false,latest:null}
  props.projects=[project]
  const actions=[]
  const page=await dashboard(t,props,(path,body)=>{
    assert.equal(path,'/projects')
    assert.equal(body.value,'1')
    actions.push(body.action)
    project.subfolders=body.action==='subfolders'
    project.searchIncomplete=project.subfolders
    project.latest={at:100,head:'fixture',tools:[],locks:project.subfolders?[{
      name:'scripts/package-lock.json',state:'Parsed',packages:[],incomplete:false
    }]:[]}
  },'ja-JP')
  await visit(page,'projects')
  const toggle=page.getByRole('checkbox',{name:'サブフォルダのロックファイルもスキャン'})
  await toggle.click()
  await page.locator('#project-1 summary').filter({hasText:'scripts/package-lock.json'}).waitFor()
  assert.ok(await toggle.isChecked())
  assert.match(await page.locator('#project-1 .result').innerText(),/解析済みファイル 1.*パッケージ数 0/)
  await visit(page,'packages')
  await page.locator('[data-panel=packages]').getByText(/未確認のサブフォルダ/).waitFor()
  await visit(page,'projects')
  await toggle.click()
  await page.locator('#project-1 summary').filter({hasText:'scripts/package-lock.json'}).waitFor({state:'detached'})
  await page.locator('#project-1 .result').getByText(/対応するロックファイルは見つかりません/).waitFor()
  assert.ok(!await toggle.isChecked())
  assert.deepEqual(actions,['subfolders','root'])
})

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
  await visit(page,'sources')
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

test('sync all visits each public source once and reports failed downloads and saves',async t=>{
  const props=fixture()
  const calls=[]
  const gate=Promise.withResolvers()
  const page=await dashboard(t, props, async (path,body)=>{
    calls.push(path)
    assert.deepEqual(body,{})
    if(calls.length===1) await gate.promise
    const source=props.checks.sources.find(s=>path==='/sync/'+s.id)
    assert.ok(source)
    props.syncFailed=source.id==='brew'
    source.syncedAt=source.id==='npm'?1:2
    source.error=source.id==='npm'?'Download failed':null
  },'ja-JP')
  await page.setViewportSize({width:320,height:740})
  await visit(page,'sources')
  const all=page.getByRole('button',{name:'すべて同期',exact:true})
  assert.equal(calls.length,0)
  await all.click()
  await page.getByText(/1 \/ 10 · packagist/).waitFor()
  assert.ok(await all.isDisabled())
  assert.equal(await page.locator('[id^=source-] button:enabled').count(),0)
  assert.ok(await page.locator('.scan').isDisabled())
  assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
  gate.resolve()
  const result=page.locator('.sync-report')
  await result.getByText(/同期完了/).waitFor()
  assert.deepEqual(calls,props.checks.sources.map(s=>'/sync/'+s.id))
  assert.match(await result.innerText(),/成功 8 · 失敗 2/)
  assert.deepEqual(await result.locator('a').evaluateAll(links=>links.map(a=>a.hash)),['#source-npm','#source-brew'])
  await focused(all)
  await result.getByText(/失敗した情報源だけ再試行/).click()
  await result.getByText(/同期完了 · 2 \/ 2/).waitFor()
  assert.deepEqual(calls.slice(10),['/sync/npm','/sync/brew'])
  assert.equal(new URL(page.url()).hash,'#sources')
  await result.getByText('npm',{exact:true}).click()
  await focused(page.locator('#source-npm'))
  assert.ok(await page.locator('#source-npm button').isEnabled())
  await page.locator('#source-node button').click()
  await focused(page.locator('#source-node button'))
  assert.equal(await result.count(),0)
  assert.equal(calls.length,13)
})

test('stopping a batch waits for the current source and leaves other sources untouched',async t=>{
  const props=fixture()
  const gate=Promise.withResolvers()
  const calls=[]
  const page=await dashboard(t,props,async path=>{
    calls.push(path)
    await gate.promise
    props.checks.sources[0].syncedAt=10
  })
  await visit(page,'sources')
  const all=page.getByRole('button',{name:'Sync all',exact:true})
  await all.click()
  await page.getByRole('button',{name:'Stop after this source'}).click()
  assert.ok(await all.isDisabled())
  gate.resolve()
  await page.getByText('Sync stopped · 1 / 10').waitFor()
  assert.deepEqual(calls,['/sync/packagist'])
  await focused(all)
  assert.ok(await page.locator('#source-node button').isEnabled())
})

test('an interrupted connection stops the batch and releases the buttons',async t=>{
  const page=await dashboard(t,fixture())
  await visit(page,'sources')
  const all=page.getByRole('button',{name:'Sync all',exact:true})
  await page.route('**/sync/packagist',route=>route.abort())
  await all.click()
  await page.getByText(/Sync interrupted/).waitFor()
  await focused(all)
  assert.ok(await all.isEnabled())
  assert.match(await page.locator('.sync-report').innerText(),/Sync stopped · 0 \/ 10/)
})

test('GET comparison keeps the selection, result position, reload and back navigation', async t => {
  const props = fixture()
  const page = await dashboard(t, props)
  await visit(page,'changes')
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
    await page.waitForURL(origin + '/#changes')
  }
})

test('package filters retain the query and separate hidden, unsynced and incomplete results', async t => {
  const props = fixture()
  const item = { name:'demo', source:'npm', version:'1.0.0', hits:[], complete:false, reason:'notSynced', observed:1 }
  props.checks.packages = [item, {...item,name:'matched',hits:['GHSA-test-1111-2222'],unverified:['GHSA-test-3333-4444','unlinked'],reason:'ranges'},
    {...item,name:'preview',reason:'version'}, {...item,name:'checked',complete:true,reason:null},
    ...Array.from({length:201},(_,i)=>({...item,name:'many-'+i}))]
  const page = await dashboard(t,props)
  await visit(page,'packages')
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
  assert.equal(await page.locator('.action').count(),4)
  await page.getByText('View advisories').click()
  const review = page.getByRole('button',{name:'Review details'})
  await review.first().click()
  await focused(page.locator('#finding-1-3'))
  const copy = page.locator('article').filter({hasText:paths[1]})
  assert.equal(await copy.locator('details[open]').count(),1)
  assert.equal(await copy.locator('a:focus').textContent(),'D')
  assert.equal(await copy.getByText(/Decision ·/).count(),4)
  await copy.getByText(/Update this copy/).waitFor()
  await page.getByText('Back to review').click()
  await review.nth(1).click()
  await focused(page.locator('#runtime-1'))
  await page.getByText('Back to review').click()
  await review.nth(2).click()
  await focused(page.locator('#os'))
  await page.setViewportSize({width:390,height:640})
  await page.getByText('Back to review').click()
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
  await visit(page,'inventory')
  const filter = page.getByLabel('Filter installed packages')
  await filter.fill('demo')
  await page.locator('.package summary').first().click()
  for (const width of [390,1100]) {
    await page.setViewportSize({width,height:640})
    for (const id of ['projects','packages','sources','changes','export','inventory']) {
      if (width===390) await page.getByRole('button',{name:'Menu',exact:true}).press('Enter')
      await nav.locator('a[href="#'+id+'"]').press('Enter')
      await page.locator('#'+id).waitFor()
      assert.equal(await nav.isVisible(),width===1100)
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
  const options = await page.locator('nav a').evaluateAll(opts =>
    opts.map(o => document.getElementById(o.hash.slice(1))?.id))
  assert.deepEqual(options,['top','os','composer','projects','github','settings'])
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
    await page.locator('#decisions').waitFor({state:'attached'})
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
  await page.getByText('View advisories').click()
  const rows=page.locator('#review').locator('..').locator('li')
  assert.match(await rows.first().innerText(),/Risk accepted.*Scan #1.*Review due/)
  assert.equal(await rows.filter({hasText:'No decision recorded'}).count(),1)
  p.checks.decisions=null
  await page.reload()
  await page.getByText('View advisories').click()
  await rows.first().waitFor()
  assert.equal(await rows.filter({hasText:'Decision history unavailable'}).count(),2)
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
  await visit(page,'projects')
  const scan = page.getByRole('button',{name:'Scan projects'})
  await scan.click()
  await visit(page,'packages')
  await page.getByText(/Incomplete inventory/).waitFor()
  await page.getByText(/No recorded packages/).waitFor()
  await page.getByRole('link',{name:'/demo · composer.lock'}).click()
  await focused(page.locator('#project-1'))
  await scan.click()
  await visit(page,'packages')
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
  await visit(page,'packages')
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
  await visit(page,'sources')
  await page.locator('#source-node button').click()
  await visit(page,'packages')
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
  await focused(page.locator('#changes'))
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
  await focused(page.locator('#source-php'))
  await visit(page,'top')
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
  const title = page.locator('.title, section[aria-label="Check next steps"]').filter({visible:true})
  await title.getByText(/No device scans yet/).waitFor()
  assert.doesNotMatch(await title.innerText(),/project scan/)
  props.projects = [{root:'/demo',id:'1',active:true,latest:null}]
  await page.reload()
  await title.getByText('No project scans yet').waitFor()
  props.projects[0].latest = {at:9000,tools:[],locks:[]}
  await page.reload()
  await title.getByText(/No device scans yet/).waitFor()
  const project = title.locator('a[href="#projects"]')
  const previous = await project.innerText()
  assert.match(previous,/Last project scan/)
  Object.assign(props,{attemptedAt:123,observedAt:123,status:'observed'})
  await page.reload()
  await title.getByText(/Last device scan/).waitFor()
  assert.equal(await project.innerText(),previous)
  props.projects = []
  await page.reload()
  await title.getByText(/Last device scan/).waitFor()
  assert.doesNotMatch(await title.locator('a[href="#projects"]').innerText(),/Last project scan/)
})

function dependency(scope, overrides={}) {
  const risk={id:'GHSA-demo-1234-5678',severity:'Critical',cvss:9.8,fixed:'2.0.0',evidence:[
    {cve:'CVE-2000-0001',epss:0.0123,listedOn:null},
    {cve:'CVE-2000-0002',epss:null,listedOn:'2025-12-31'}
  ],...overrides}
  return {name:'@demo/parser',version:'1.2.0',source:'npm',position:'package-lock.json · node_modules/@demo/parser',
    scope,observed:1,scan:'1',generation:'1',inactive:false,hits:[risk.id],risks:[risk],complete:true,unverified:[]}
}
test('missing advisory data explains counts by source and links to manual sync',async t=>{
  const props = fixture()
  const pending = {...dependency('/demo/shop'),hits:[],risks:[],complete:false,reason:'notSynced'}
  props.checks.packages = [pending,{...pending,scope:'/demo/admin'},
    {...pending,source:'packagist',reason:'unavailable'}, {...pending,inactive:true}]
  props.checks.sources.find(s=>s.id==='packagist').error='Failed'
  const page = await dashboard(t,props,null,'ja-JP')
  const review = page.locator('[data-panel=top] .package-gaps')
  assert.match(await review.innerText(),/3 件が未確認/)
  assert.match(await review.innerText(),/npm · 2 件 · 脆弱性データが未同期/)
  assert.match(await review.innerText(),/packagist · 1 件 · 同期に失敗/)
  await review.getByRole('link',{name:/npm/}).click()
  await focused(page.locator('#source-npm'))
  await visit(page,'dependencies')
  const card = page.locator('[aria-labelledby=dependencies]')
  assert.equal(await card.locator('[data-level]').count(),0)
  assert.match(await card.innerText(),/公開データの同期が必要です/)
  await card.getByRole('button',{name:/3 件が未確認/}).click()
  await focused(page.locator('#packages'))
  const list = page.locator('[data-panel=packages]')
  await list.getByRole('searchbox').fill('/demo/admin')
  assert.match(await list.locator('.package-gaps').innerText(),/npm · 1 件/)
  assert.equal(await list.locator('.gap-row').count(),1)
  props.checks.packages = ['version','identity','ranges'].map(reason=>({...pending,reason}))
  await page.goto(origin+'/#dependencies')
  await page.reload()
  await visit(page,'dependencies')
  await page.getByRole('button',{name:'English'}).click()
  const summary = await card.locator('.package-gaps').innerText()
  assert.match(summary,/Version missing or unsupported/)
  assert.match(summary,/Package could not be identified/)
  assert.match(summary,/Some affected versions could not be determined/)
  assert.equal(await card.locator('.gap-row a').count(),0)
})

test('inputs use the available space and filters fit narrow panels on the 8px grid',async t=>{
  const page=await dashboard(t,overviewFixture(),null,'ja-JP')
  for(const width of [320,390,896,1280,1600]){
    await page.setViewportSize({width,height:760})
    for(const panel of ['packages','github','dependencies']){
      await visit(page,panel)
      const area=page.locator('[data-panel="'+panel+'"]')
      assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),panel+' '+width)
      if(panel!=='dependencies'){
        const field=area.locator('input:not([type=radio],[type=checkbox])').first()
        const sizes=await field.evaluate(input=>[input.offsetWidth,input.parentElement.offsetWidth])
        assert.ok(sizes[0]>=sizes[1]-1,panel+' '+sizes)
      }
      const section=area.locator('section').first()
      assert.equal(await section.evaluate(el=>parseFloat(getComputedStyle(el).paddingLeft)%8),0)
      if(panel==='packages'){
        const search=area.getByRole('searchbox')
        assert.ok(await search.evaluate(el=>el.offsetWidth>=el.closest('section').clientWidth-48))
        const fieldset=area.locator('fieldset')
        assert.ok(await fieldset.evaluate(el=>el.scrollWidth<=el.clientWidth && getComputedStyle(el).columnGap==='16px'))
      }
    }
  }
})

test('package evidence keeps CVEs separate, including missing data and stale sources',async t=>{
  const props=fixture()
  props.checks.packages=[dependency('/demo/one'),dependency('/demo/two',{id:'GHSA-zzzz-zzzz-zzzz',severity:'Unknown',cvss:null,fixed:null,evidence:[]})]
  Object.assign(props.checks.sources.find(s=>s.id==='npm'),{syncedAt:10,stale:true,error:'Failed'})
  Object.assign(props.checks,{epssDate:'2026-01-01',kevDate:'2026-01-02'})
  const page=await dashboard(t,props)
  await visit(page,'packages')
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
  await visit(page,'dependencies')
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
  await visit(page,'top')
  const review=page.getByText('Review details')
  await review.press('Enter')
  await focused(target)
  assert.match(await target.locator('..').innerText(),/admin/)
  await page.getByText('Back to list').press('Enter')
  await focused(review)
  await visit(page,'dependencies')
  await card.getByText('1 unverified or incomplete entry').click()
  await focused(page.locator('#packages'))
  await page.getByText('Showing 1–1 of 1').waitFor()
  assert.equal(await page.locator('#packages').isVisible(),true)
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
  await page.locator('#package-history').waitFor({state:'attached'})
  await visit(page,'top')
  await page.getByText(/Last decision · Done/).waitFor()
  assert.equal(await detail.getByText('Save decision').isDisabled(),true)
  await visit(page,'dependencies')
  await page.getByText('2 advisories across 4 package entries').waitFor()
  await page.reload()
  await visit(page,'packages')
  await page.getByText('Review decision',{exact:true}).first().click()
  await detail.getByText('Decision · Not recorded').waitFor()
  await visit(page,'top')
  await open.click()
  await detail.getByText('Decision · Done').click()
  await detail.locator('select').selectOption('investigating')
  await detail.locator('textarea').fill('Keep this draft')
  await detail.getByText('Save decision').click()
  await focused(page.locator('#unsaved'))
  await page.getByText('Keep this draft').waitFor()
  assert.equal(props.checks.packageDecisions.length,1)
  await visit(page,'top')
  await open.click()
  await detail.locator('summary').click()
  await detail.getByText(/Previous observation/).waitFor()
  assert.equal(await detail.locator('select').inputValue(),'')
  assert.equal(await detail.isVisible(),true)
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
  assert.equal(await page.title(),'StackLens · ダッシュボード')
  await visit(page,'github')
  assert.match(await page.innerText('body'),/先に有効なリポジトリを選択/)
  await visit(page,'sources')
  assert.equal(await page.getByRole('button',{name:'同期する情報源 · macOS のリリース · SOFA'}).count(),1)
  await visit(page,'projects')
  await page.getByText('Git の記録と確認範囲').click()
  assert.match(await page.innerText('body'),/\.git がありません/)
  assert.match(await page.innerText('body'),/Future format/)
  assert.match(await page.innerText('body'),/\/demo\/Open/)
  const requests = []
  page.on('request', request => requests.push(request.url()))
  await visit(page,'dependencies')
  await page.getByRole('button',{name:'緊急 1'}).click()
  await visit(page,'packages')
  await page.getByLabel('パッケージを絞り込む').fill('Open')
  for (const width of [390,1100]) {
    await page.setViewportSize({width,height:800})
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    assert.equal(await page.locator('nav').isVisible(),width===1100)
  }
  await page.getByRole('button',{name:'English',exact:true}).press('Enter')
  assert.equal(await page.locator('html').getAttribute('lang'),'en')
  assert.equal(await page.getByLabel('Filter packages').inputValue(),'Open')
  await visit(page,'dependencies')
  assert.equal(await page.getByRole('button',{name:'Critical 1'}).getAttribute('aria-pressed'),'true')
  assert.deepEqual(requests,[])
  await visit(page,'top')
  await page.reload()
  await page.getByRole('heading',{name:'Dashboard'}).waitFor()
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
  await page.getByRole('heading',{name:'Dashboard'}).waitFor()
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
  const page=await dashboard(t,p,null,'ja-JP')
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
  assert.match(await issues.nth(3).innerText(),/未取得/)
  assert.match(await issues.last().innerText(),/未完了の Issue · 26/)
  assert.equal(await page.locator('[data-panel=github] article button[value]').count(),0)
  assert.equal(await page.locator('input[type=password]').count(),1)
  await page.getByRole('button',{name:'English',exact:true}).click()
  assert.match(await issues.first().innerText(),/Open issues · 26/)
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
  await visit(page,'settings')
  await page.locator('.cooldown summary').click()
  const days=page.getByRole('spinbutton')
  const bypass=page.locator('.cooldown input[type=checkbox]')
  assert.equal(await days.inputValue(),'7')
  assert.ok(await bypass.isChecked())
  await days.fill('30')
  assert.ok(await days.evaluate(el=>el.checkValidity()))
  await days.fill('31')
  assert.ok(!await days.evaluate(el=>el.checkValidity()))
  await days.fill('3')
  await bypass.uncheck()
  await page.getByRole('button',{name:'日本語',exact:true}).click()
  await page.getByRole('button',{name:'設定を保存'}).click()
  await page.getByText('設定を保存しました。').waitFor()
  await visit(page,'top')
  assert.equal(await page.getByText(/今すぐ確認してください/).count(),0)
  assert.equal(await page.getByText(/候補はまだありません/).count(),0)
  assert.equal(await page.locator('[aria-labelledby=dependencies] summary').count(),2)
  await page.reload()
  await visit(page,'settings')
  await page.locator('.cooldown summary').click()
  assert.equal(await days.inputValue(),'3')
  assert.ok(!await bypass.isChecked())
})

test('dashboard groups actions by installation and environment, with exact update steps', async t => {
  const p = decisionFixture()
  const path = p.composer.copies[0].path
  const check = p.checks.composer[0]
  check.guidance = {source:'brew',steps:'Check this prefix',command:'brew upgrade composer',url:'https://example.org'}
  p.checks.versions.brew = ['2.0.1']
  p.checks.sources.forEach(s=>s.syncedAt=1)
  p.checks.runtimes = [{source:'php',path:'/demo/php',name:'PHP',version:'8.5.0',status:'Active'}]
  p.checks.cooldown={days:7,bypass:true,unavailable:false}
  p.groups=[{title:'Tools',inventory:{gaps:[],copies:[]}}]
  const scope='Global · /demo/node/v18.0.0'
  p.checks.packages = ['parser','tool','cli'].map((name,i)=>({
    ...dependency(i===2 ? '/demo/app' : scope),name:'@demo/'+name,position:'node_modules/'+name,
  }))
  check.findings = Array.from({length:11},(_,i)=>({...check.findings[0],id:'GHSA-demo-'+i}))
  p.checks.priorities = [
    ...check.findings.map(f=>({path,source:'composer',name:'Composer',timing:'security',advisory:f.id,kind:'Verify distribution fix',severity:'CVSS 8.8'})),
    ...p.checks.packages.map((pkg,i)=>({source:'npm',name:pkg.name,kind:'Security fix',timing:'security',
      path:pkg.scope+' · '+pkg.position,package:i,advisory:pkg.hits[0]}))
  ]
  const page = await dashboard(t,p,null,'ja-JP')
  const guide=page.getByRole('link',{name:'使い方'})
  assert.equal(await guide.getAttribute('href'),'https://akitotsukahara.github.io/stacklens/docs/')
  assert.equal(await guide.getAttribute('target'),'_blank')
  assert.match(await guide.getAttribute('rel'),/noreferrer/)
  assert.equal(await page.locator('.action').count(),3)
  assert.equal(await page.locator('#dependencies').isVisible(),false)
  assert.equal(await page.locator('#projects').isVisible(),false)
  assert.match(await page.locator('.action').first().innerText(),/2.0.1.*11 件の勧告/s)
  await page.getByText('更新手順を見る').click()
  await focused(page.locator('#guide-0'))
  await page.getByText('brew upgrade composer',{exact:true}).waitFor()
  await page.getByText('優先候補に戻る').click()
  await page.getByText('対象パッケージを見る').click()
  await page.locator('.action').nth(1).getByText('詳細を確認').last().click()
  await focused(page.locator('#dependency-detail'))
  assert.match(await page.locator('#dependency-detail').innerText(),/@demo\/tool/)
})

test('folder picker is explicit, cancel is inert, only confirmation registers a folder', async t=>{
  const props = fixture()
  const changes=[]
  const page=await dashboard(t,props,(url,data)=>{
    changes.push({url,data})
    props.projects.push({id:'1',root:data.value,active:true,subfolders:true,searchIncomplete:false,latest:null})
  })
  const results=[{path:null},{path:'/demo/日本語 project'},{unavailable:true}]
  await page.context().addCookies([{url:origin,name:'XSRF-TOKEN',value:'test%3D'}])
  await page.route('**/projects/pick',route=>{
    assert.equal(route.request().method(),'POST')
    assert.equal(route.request().headers()['x-xsrf-token'],'test=')
    return route.fulfill({json:results.shift()})
  })
  await visit(page,'projects')
  const add=page.getByRole('button',{name:'Add',exact:true})
  const input=page.getByLabel('Project folder')
  await add.click()
  await add.waitFor()
  assert.ok(!await input.isVisible())
  await add.click()
  await input.waitFor()
  assert.equal(await input.inputValue(),'/demo/日本語 project')
  assert.deepEqual(changes,[])
  assert.ok(await page.getByLabel('Scan lockfiles in subfolders').isChecked())
  await page.getByText('Register and scan this folder').click()
  await page.locator('#project-1').waitFor()
  assert.ok(await page.getByLabel('Scan lockfiles in subfolders').isChecked())
  assert.deepEqual(changes,[{url:'/projects',data:{action:'add-scan',value:'/demo/日本語 project'}}])
  await add.click()
  await page.getByText(/Could not open the folder picker/).waitFor()
  await input.fill('/demo/manual')
  await page.getByText('Cancel',{exact:true}).click()
  await page.getByText('Enter path manually').click()
  assert.equal(await input.inputValue(),'')
  assert.equal(changes.length,1)
})

test('UX recovery blocks raw HTTP errors and retains unsaved notes',async t=>{
  const page=await dashboard(t,decisionFixture(),null,'ja-JP')
  const deny=r=>r.fulfill({status:403,contentType:'text/plain',body:'CSRF token mismatch.'})
  await page.route('**/scans',deny)
  await page.locator('button.scan').click()
  await page.locator('.toast').getByText('スキャンを開始できませんでした。').waitFor()
  assert.equal(await page.locator('iframe').count(),0)
  await page.getByRole('button',{name:'通知を閉じる'}).click()
  await page.route('**/decisions',deny)
  await page.getByText('詳細を確認').first().click()
  await page.locator('summary').filter({hasText:/対応判断 ·/}).click()
  const form=page.locator('form').filter({hasText:'判断を保存'})
  await form.locator('select').selectOption('planned')
  await form.locator('textarea').fill('Draft')
  await form.locator('button').click()
  await page.locator('.toast').getByText('再読み込み',{exact:true}).waitFor()
  assert.equal(await form.locator('textarea').inputValue(),'Draft')
  assert.equal(await page.locator('iframe').count(),0)
  assert.doesNotMatch(await page.locator('body').innerText(),/CSRF/)
})

test('UX recovery retains a draft per exact observation and supports browser back',async t=>{
  const page=await dashboard(t,overviewFixture())
  await visit(page,'projects')
  await visit(page,'dependencies')
  const area=page.locator('[data-panel=dependencies]')
  await area.getByRole('button',{name:'Critical 1'}).click()
  await area.locator('summary').first().click()
  const inspect=area.getByText('Inspect finding')
  const detail=page.locator('[data-panel=dependency-detail]')
  const edit=async i=>{
    await inspect.nth(i).click()
    await focused(page.locator('#dependency-detail'))
    await detail.locator('summary').click()
    return detail.locator('textarea')
  }
  await (await edit(0)).fill('Private memo')
  await page.goBack()
  await focused(inspect.first())
  assert.equal(new URL(page.url()).hash,'#dependencies')
  assert.equal(await (await edit(1)).inputValue(),'')
  await detail.getByText('Back to list').click()
  await focused(inspect.last())
  assert.equal(await (await edit(0)).inputValue(),'Private memo')
  await detail.getByText('Discard draft').click()
  assert.equal(await detail.locator('textarea').inputValue(),'')
})

const fakeToken='github_pat_only_a_fake_value'
const emptyGitHub={attempted:null,success:null,error:null,rows:null}
function githubRepo(name,id){
  return {id:String(id),name,active:true,issues:emptyGitHub,alerts:emptyGitHub,sbom:emptyGitHub}
}
test('registry checks require permission and explicit selection, deduplicate names and compare each version',async t=>{
  const props=fixture()
  const npm=(name,version)=>({name,version,registry:'registry.npmjs.org',ecosystem:'npm',key:name})
  const composer={name:'example/shop',version:'1.0.0',registry:'repo.packagist.org',ecosystem:'composer',key:'shop'}
  const repo=(id,rows)=>({...githubRepo('demo/item'+id,id),sbom:{rows,success:100,error:null}})
  props.repositories=[repo(1,[npm('@demo/ui','1.2.0'),composer,{...npm('unknown','1'),registry:null}]),
    repo(2,[npm('@demo/ui','2.0.0'),npm('private','1.0.0')]),{...repo(3,[npm('disabled','0.1.0')]),active:false}]
  const changes=[]
  const page=await dashboard(t,props,(url,body)=>{
    assert.equal(url,'/github')
    assert.equal(body.action,'registry')
    props.githubFailed=false
    props.checks.registryAllowed=body.value==='allow'
    changes.push(body.value)
  },'ja-JP')
  const queries=[]
  await page.route('**/github/versions',route=>{
    const request=route.request()
    assert.equal(request.headers().authorization,undefined)
    assert.equal(request.method(),'POST')
    const params=request.postDataJSON()
    queries.push(params)
    return route.fulfill({json:params.name==='@demo/ui'?{latest:'2.0.0',states:['behind','same']}:{error:'unavailable'}})
  })
  await page.setViewportSize({width:375,height:740})
  await visit(page,'github')
  const versions=page.locator('details.versions')
  await versions.locator('summary').first().click()
  assert.equal(await versions.getByRole('checkbox').count(),0)
  await versions.getByText('設定で外部へのバージョン照会を許可する').click()
  const allow=page.locator('#registry-permission input')
  await allow.waitFor()
  assert.ok(!await allow.isChecked())
  await allow.click()
  await page.locator('#registry-permission a[href="#github"]').click()
  await versions.locator('summary').first().click()
  const send=versions.getByRole('button',{name:/選択した名前を送信して確認/})
  assert.ok(await send.isDisabled())
  await versions.getByText(/すべて選択.*3/).click()
  await versions.getByText('選択を解除').click()
  assert.ok(await send.isDisabled())
  await versions.getByText(/すべて選択.*3/).click()
  await versions.getByLabel('private').uncheck()
  await versions.getByText('送信する名前と送信先を確認').click()
  const outgoing=await versions.locator('.outgoing').innerText()
  assert.match(outgoing,/registry.npmjs.org\/@demo\/ui/)
  assert.match(outgoing,/repo.packagist.org\/example\/shop/)
  assert.ok(!outgoing.includes('private'))
  assert.deepEqual(queries,[])
  await send.click()
  await versions.getByText(/バージョン照会.*2 \/ 2/).waitFor()
  assert.deepEqual(queries.map(p=>p.name),['@demo/ui','example/shop'])
  assert.deepEqual(JSON.parse(queries[0].observed),['1.2.0','2.0.0'])
  assert.match(await versions.innerText(),/1.2.0.*2.0.0.*更新あり.*同じ版/s)
  await versions.getByLabel('新しい版があるものだけ表示').check()
  assert.equal(await versions.locator('.package').count(),1)
  assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
  await visit(page,'settings')
  await allow.click()
  await page.locator('#registry-permission a[href="#github"]').waitFor({state:'detached'})
  await visit(page,'github')
  await versions.locator('summary').first().click()
  assert.equal(await versions.getByRole('checkbox').count(),0)
  assert.deepEqual(changes,['allow','deny'])
  assert.equal(queries.length,2)
})

test('cancelling an external check stops the rest of the selection',async t=>{
  const props=fixture()
  props.checks.registryAllowed=true
  const repo=githubRepo('demo/project',1)
  repo.sbom={success:123,error:null,rows:['alpha','beta'].map(name=>({
    name,key:name,ecosystem:'npm',registry:'registry.npmjs.org',version:'1.0.0'
  }))}
  props.repositories=[repo]
  const page=await dashboard(t,props)
  const requests=[]
  let finish
  const wait=new Promise(resolve=>{finish=resolve})
  await page.route('**/github/versions',async route=>{
    requests.push(route.request().postDataJSON().name)
    await wait
    await route.fulfill({json:{latest:'1.2.0',states:['behind']}})
  })
  await visit(page,'github')
  const versions=page.locator('details.versions')
  await versions.locator('summary').first().click()
  await versions.getByText(/Select all packages/).click()
  const first=page.waitForRequest('**/github/versions')
  await versions.getByText(/Send selected names and check/).click()
  await first
  await versions.getByText('Cancel').click()
  finish()
  await versions.getByText(/Sync stopped/).waitFor()
  assert.deepEqual(requests,['alpha'])
  await visit(page,'top')
  await visit(page,'github')
  await versions.locator('summary').first().click()
  assert.ok(await versions.getByText(/Send selected names and check/).isDisabled())
})

test('GitHub issue-only success is independent and alerts can run alone',async t=>{
  const p=fixture()
  p.repositories=[{...githubRepo('demo/empty',1),issues:{attempted:20,success:20,error:null,rows:[]}}]
  p.checks.impact.github={}
  const page=await dashboard(t,p,null,'ja-JP')
  const summary=page.locator('.github-overview')
  assert.match(await summary.innerText(),/依存関係の確認は未実施/)
  assert.doesNotMatch(await summary.innerText(),/確認が不完全|保存済みの検出/)
  await visit(page,'github')
  const picker=page.locator('.picker')
  assert.ok(!await picker.locator('input[type=password]').isVisible())
  await page.getByText(/Issue 取得成功/).waitFor()
  await picker.locator('button[aria-expanded]').click()
  await picker.getByLabel('未完了の Issue').uncheck()
  await picker.getByLabel('Dependabot アラート').check()
  const actions=[]
  await page.route('**/github/sync',r=>{actions.push(r.request().postDataJSON().action);return r.fulfill({json:{stop:false,error:null}})})
  await picker.locator('input[type=password]').fill(fakeToken)
  await picker.getByText(/選択したリポジトリを同期/).click()
  await picker.getByText(/同期完了/).waitFor()
  assert.deepEqual(actions,['alerts'])
})

test('GitHub dashboard links saved findings to the correct repository and warns about gaps',async t=>{
  const props=fixture()
  const shop=githubRepo('demo/frontend',1)
  shop.sbom={...emptyGitHub,rows:[],success:100,error:'Feature disabled.'}
  shop.alerts={...emptyGitHub,rows:[],success:100}
  props.repositories=[shop,{...githubRepo('demo/old',2),active:false},githubRepo('demo/api',3)]
  const row={observed:100,synced:99,position:'SPDX · a',alert:null,version:'1.2.3',severity:'Critical',fixed:'2.0.0',failed:true,stale:true}
  const review={checked:1,unverified:1,unsupported:5,stale:true,feedFailed:false,findings:[
    {name:'demo-lib',ecosystem:'npm',ids:['GHSA-a','CVE-2000-0001'],evidence:[row,{...row,position:'package-lock.json',alert:8,version:null,fixed:'2.0.1'}]}
  ]}
  props.checks.impact.github={'1':review,'2':review,'3':{...review,findings:[],checked:0,unverified:0,unsupported:0}}
  const page=await dashboard(t,props,null,'ja-JP')
  await page.setViewportSize({width:375,height:720})
  const summary=page.locator('.github-overview')
  assert.match(await summary.innerText(),/保存済みの検出\s*1.*検出のあるリポジトリ\s*1 \/ 1.*確認が不完全\s*1.*未実施.*1/s)
  assert.ok(!(await summary.innerText()).includes('demo/old'))
  const dashboardButton=summary.getByRole('button',{name:'検出を確認'})
  const detail=page.getByRole('dialog')
  const origin=page.url()
  await dashboardButton.click()
  await detail.getByText('demo/frontend',{exact:true}).waitFor()
  assert.match(await detail.innerText(),/demo-lib/)
  assert.equal(page.url(),origin)
  await page.keyboard.press('Escape')
  await focused(dashboardButton)
  await visit(page,'github')
  const reviewButton=page.locator('#github-review-1')
  async function checkContrast(button) {
    const ratio=await button.evaluate(el=>{
      const luminance=rgb=>{
        const [r,g,b]=rgb.match(/\d+/g).map(n=>Number(n)/255)
          .map(v=>v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4)
        return 0.2126*r+0.7152*g+0.0722*b
      }
      const style=getComputedStyle(el)
      const text=luminance(style.color), bg=luminance(style.backgroundColor)
      return (Math.max(text,bg)+0.05)/(Math.min(text,bg)+0.05)
    })
    assert.ok(ratio>=4.5, 'Review findings contrast: '+ratio.toFixed(2))
  }
  await page.mouse.move(0,0)
  await checkContrast(reviewButton)
  await reviewButton.hover()
  await checkContrast(reviewButton)
  await reviewButton.click()
  await focused(detail.getByRole('button',{name:'閉じる'}))
  assert.equal(new URL(page.url()).hash,'#github')
  assert.match(await detail.innerText(),/対象外 5.*demo-lib.*1.2.3.*緊急.*修正版 2.0.0.*前回のデータ.*2.0.1/s)
  assert.equal(await detail.getByText(/#8/).getAttribute('href'),'https://github.com/demo/frontend/security/dependabot/8')
  assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
  assert.equal(await page.locator('#github-review-2').count(),0)
  await detail.getByRole('button',{name:'閉じる'}).click()
  await focused(reviewButton)
  const closed=page.locator('#github-review-3')
  await checkContrast(closed)
  await closed.click()
  assert.match(await detail.innerText(),/依存パッケージは未取得/)
  assert.doesNotMatch(await detail.innerText(),/一致なし/)
})

test('GitHub moves disabled repositories last and preserves row details and stable order',async t=>{
  const props=fixture()
  props.repositories=['one','two','three','four'].map((name,i)=>({
    ...githubRepo('demo/'+name,i+1),active:i%2===0
  }))
  const page=await dashboard(t,props,(path,{action,value})=>{
    assert.equal(path,'/github')
    const repo=props.repositories.find(r=>action==='disable'?r.id===value:r.name===value)
    repo.active=action==='enable'
    props.githubFailed=false
  })
  await visit(page,'github')
  const panel=page.locator('[data-panel=github]')
  const names=panel.locator('article .repo-actions > strong')
  const original=['demo/one','demo/three','demo/two','demo/four']
  assert.deepEqual(await names.allInnerTexts(),original)
  const one=panel.locator('article').filter({hasText:'demo/one'})
  await one.locator('details.issues summary').click()
  await one.getByText('Manage',{exact:true}).click()
  await one.getByRole('button',{name:'Disable',exact:true}).click()
  const enable=one.getByRole('button',{name:'Select again'})
  await enable.waitFor()
  assert.deepEqual(await names.allInnerTexts(),['demo/three','demo/one','demo/two','demo/four'])
  assert.equal(await one.locator('details.issues[open]').count(),1)
  assert.equal(await panel.locator('.candidates input').count(),1)
  await enable.click()
  await one.getByRole('button',{name:'Disable',exact:true}).waitFor()
  assert.deepEqual(await names.allInnerTexts(),original)
  await page.reload()
  await page.locator('#github').waitFor()
  assert.deepEqual(await names.allInnerTexts(),original)
})

test('GitHub list removal confirms locally, supports cancellation and needs no token',async t=>{
  const props=fixture()
  props.repositories=[githubRepo('demo/on',1),{...githubRepo('demo/off',2),active:false}]
  const requests=[]
  const page=await dashboard(t,props,(path,body)=>{
    assert.equal(path,'/github')
    assert.equal(body.action,'remove')
    requests.push(body.value)
    props.repositories=props.repositories.filter(r=>r.id!==body.value)
    props.githubFailed=false
    props.githubMessage='Removed from this list. Local history retained.'
  },'ja-JP')
  await page.setViewportSize({width:320,height:720})
  await visit(page,'github')
  const rows=page.locator('[data-panel=github] article')
  for(const id of ['2','1']){
    const row=rows.last()
    await row.getByText('管理',{exact:true}).click()
    await row.getByText('リストから削除').click()
    assert.match(await row.innerText(),/再登録すると確認できます/)
    await row.getByText('キャンセル').click()
    assert.ok(!requests.includes(id))
    await row.getByText('リストから削除').click()
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    const post=page.waitForRequest(r=>r.url()===origin+'/github')
    await row.getByText('削除を確定').click()
    assert.equal((await post).headers().authorization,undefined)
    await rows.nth(Number(id)-1).waitFor({state:'detached'})
  }
  assert.deepEqual(requests,['2','1'])
  assert.equal(await page.locator('.picker .candidates').count(),0)
})

test('repository picker uses one token for discovery and just the confirmed repositories',async t=>{
  const props=fixture()
  props.repositories=[githubRepo('demo/registered',1),{...githubRepo('demo/old',9),active:false}]
  const saved=[]
  const page=await dashboard(t,props,(path,body)=>{
    assert.equal(path,'/github')
    assert.equal(body.action,'select_many')
    saved.push(...JSON.parse(body.value))
    for(const name of saved)props.repositories.push(githubRepo(name,props.repositories.length+1))
    props.githubFailed=false
    props.githubMessage='Selected repositories saved.'
  },'ja-JP')
  await page.setViewportSize({width:375,height:730})
  await page.context().addCookies([{name:'XSRF-TOKEN',value:'test%3D',url:origin}])
  const calls=[]
  const actions=[]
  const replies=[
    {error:'GitHub request failed or rate limited.'},
    {rows:[{name:'demo/old'},{name:'demo/shop',private:true},{name:'demo/registered'},{name:'other/lib'}],more:true},
    {rows:[{name:'demo/docs',archived:true,hasIssues:false},{name:'demo/shop',private:true}],more:false}
  ]
  await page.route('**/github/*',route=>{
    const req=route.request()
    assert.equal(req.headers().authorization,'Bearer '+fakeToken)
    assert.equal(req.headers()['x-xsrf-token'],'test=')
    if(req.url().endsWith('/sync')){
      actions.push(req.postDataJSON())
      return route.fulfill({json:{stop:false,error:null}})
    }
    calls.push(req.postDataJSON())
    return route.fulfill({json:replies.shift()})
  })
  await visit(page,'github')
  await page.locator('.picker button[aria-expanded]').click()
  const link=page.getByRole('link',{name:'GitHub でトークンを作成'})
  assert.equal(await link.getAttribute('href'),'https://github.com/settings/personal-access-tokens/new')
  assert.equal(await link.getAttribute('target'),'_blank')
  assert.equal(await link.getAttribute('rel'),'noopener noreferrer')
  const picker=page.locator('.picker')
  assert.deepEqual(calls,[])
  const password=picker.locator('input[type=password]')
  await password.fill(fakeToken)
  await picker.getByText('一覧を取得',{exact:true}).click()
  await picker.getByRole('alert').waitFor()
  assert.equal(await password.inputValue(),'')
  await password.fill(fakeToken)
  await picker.getByText('一覧を取得',{exact:true}).click()
  await picker.getByText(/demo\/docs.*アーカイブ済み.*Issue 無効/).waitFor()
  assert.deepEqual(calls,[{page:'1'},{page:'1'},{page:'2'}])
  assert.equal(await password.inputValue(),'')
  assert.ok(!await picker.getByLabel(/demo\/registered/).isChecked())
  assert.equal(await picker.locator('.candidates input').count(),5)
  assert.match(await picker.locator('.candidates label').last().innerText(),/demo\/old.*無効/)
  await picker.getByLabel('other/lib').check()
  await picker.locator('input[type=search]').fill('Shop')
  await picker.getByLabel(/demo\/shop.*非公開/).check()
  assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
  assert.deepEqual(saved,[])
  assert.deepEqual(actions,[])
  const post=page.waitForRequest(r=>r.url()===origin+'/github')
  await picker.getByRole('button',{name:/登録して同期/}).click()
  assert.equal((await post).headers().authorization,undefined)
  await picker.getByText(/同期完了.*2 \/ 2/).waitFor()
  assert.deepEqual(saved,['other/lib','demo/shop'])
  assert.deepEqual(actions,[{action:'issues',value:'3'},{action:'issues',value:'4'}])
  const state=await page.evaluate(()=>JSON.stringify([localStorage,sessionStorage,history.state,location.href]))
  assert.ok(!state.includes(fakeToken) && !state.includes('demo/docs'))
})

test('registered repositories sync together, keep failures separate and stop on invalid credentials',async t=>{
  const props=fixture()
  props.repositories=[githubRepo('demo/one',1),githubRepo('demo/two',2),{...githubRepo('demo/off',3),active:false}]
  const page=await dashboard(t,props)
  const calls=[]
  await page.route('**/github/sync',route=>{
    const req=route.request()
    assert.equal(req.headers().authorization,'Bearer '+fakeToken)
    const {action,value}=req.postDataJSON()
    calls.push(value+action)
    if(calls.length>6)return route.fulfill({json:{error:'Missing, invalid or expired fine-grained token.',stop:true}})
    const error=action==='alerts'?'Feature disabled.':null
    props.repositories[Number(value)-1][action]={...emptyGitHub,attempted:123,error,rows:error?null:[],success:error?null:123}
    return route.fulfill({json:{error,stop:false}})
  })
  await visit(page,'github')
  const picker=page.locator('.picker')
  const input=picker.locator('input[type=password]')
  await picker.locator('button[aria-expanded]').click()
  await picker.getByLabel(/Dependencies/).check()
  assert.ok(!await picker.getByLabel('Dependabot alerts').isChecked())
  await picker.getByLabel('Dependabot alerts').check()
  await input.fill(fakeToken)
  await picker.getByText(/Sync selected/).click()
  await picker.getByText(/Succeeded 4 \/ 6.*Sync failed 2/).waitFor()
  const reports=picker.locator('.report .source')
  assert.equal(await reports.count(),3)
  assert.match(await reports.first().innerText(),/Open issues.*Succeeded 2/s)
  const failed=reports.last()
  assert.equal(await failed.locator('summary').count(),1)
  assert.match(await failed.innerText(),/Sync failed 2.*disabled on GitHub/s)
  await failed.locator('summary').click()
  assert.deepEqual(await failed.locator('li').allInnerTexts(),['demo/one','demo/two'])
  await picker.getByText(/Retry failed items/).waitFor()
  assert.deepEqual(calls,['1issues','1sbom','1alerts','2issues','2sbom','2alerts'])
  await page.locator('details.issues').first().getByText(/Open issues · 0/).waitFor()
  const alerts=page.locator('[data-panel=github] article').first().locator('details').last()
  await alerts.locator('summary').click()
  assert.match(await alerts.innerText(),/Settings → Advanced Security/)
  assert.equal(new URL(page.url()).hash,'#github')
  assert.equal(await input.inputValue(),'')
  await picker.getByText(/Retry failed items/).click()
  await picker.getByText(/Enter a new token/).waitFor()
  assert.equal(await input.inputValue(),'')
  await input.fill(fakeToken)
  await picker.getByText(/Retry failed items/).click()
  await picker.getByText(/Sync stopped.*1 \/ 2/).waitFor()
  assert.equal(calls.length,7)
  assert.equal(calls[6],'1alerts')
  assert.equal(await input.inputValue(),'')
})

test('GitHub retries exactly the failed repository and source pairs with fresh authorization', async t=>{
  const props=fixture()
  props.repositories=[githubRepo('demo/one',1),githubRepo('demo/two',2)]
  const page=await dashboard(t,props)
  const calls=[]
  await page.route('**/github/sync',route=>{
    const {action,value}=route.request().postDataJSON()
    assert.equal(route.request().headers().authorization,'Bearer '+fakeToken+(calls.length<4?'':'2'))
    calls.push(value+action)
    const error=calls.length===1||calls.length===4?'Feature disabled.':null
    return route.fulfill({json:{error,stop:false}})
  })
  await visit(page,'github')
  const picker=page.locator('.picker')
  await picker.locator('button[aria-expanded]').click()
  await picker.getByLabel('Dependencies').check()
  const input=picker.locator('input[type=password]')
  await input.fill(fakeToken)
  await picker.getByText(/Sync selected/).click()
  await picker.getByText(/Retry failed items/).click()
  await picker.getByText(/Enter a new token/).waitFor()
  assert.equal(await input.inputValue(),'')
  await input.fill(fakeToken+'2')
  await picker.getByText(/Retry failed items/).click()
  await picker.getByText(/Sync finished.*2 \/ 2/).waitFor()
  assert.deepEqual(calls,['1issues','1sbom','2issues','2sbom','1issues','2sbom'])
})

test('GitHub sync stops at a stale session and never displays the raw response',async t=>{
  const props=fixture()
  props.repositories=[githubRepo('demo/one',1),githubRepo('demo/two',2)]
  const page=await dashboard(t,props)
  let calls=0
  await page.route('**/github/sync',route=>{
    calls++
    return route.fulfill({status:419,body:'RAW_CSRF_ERROR'})
  })
  await visit(page,'github')
  const picker=page.locator('.picker')
  const input=picker.locator('input[type=password]')
  await picker.locator('button[aria-expanded]').click()
  await input.fill(fakeToken)
  await picker.getByText(/Sync selected/).click()
  await page.locator('.toast').getByText(/Could not complete this action/).waitFor()
  assert.equal(await input.inputValue(),'')
  assert.equal(calls,1)
  assert.ok(!(await page.locator('body').innerText()).includes('RAW_CSRF_ERROR'))
})

test('GitHub selection expires, cancels and clears on navigation without registering or syncing',async t=>{
  const page=await dashboard(t,fixture())
  await page.clock.install()
  await page.route('**/github/repositories',route=>route.fulfill({json:{rows:[{name:'demo/private'}],more:false}}))
  await visit(page,'github')
  const picker=page.locator('.picker')
  const input=picker.locator('input[type=password]')
  for(const mode of ['cancel','timeout','leave']){
    await input.fill(fakeToken)
    await picker.getByText('Fetch list').click()
    await picker.getByLabel('demo/private').check()
    if(mode==='timeout'){
      await page.clock.fastForward(300001)
      await picker.getByText(/Selection expired/).waitFor()
    }else if(mode==='leave'){
      await visit(page,'sources')
      await visit(page,'github')
    }else await picker.getByRole('button',{name:'Cancel',exact:true}).click()
    await input.waitFor()
    assert.equal(await input.inputValue(),'')
    assert.equal(await picker.getByText('demo/private').count(),0)
  }
})

test('UX agent draft is scoped, editable and encoded as one parameter, with manual fallback',async t=>{
  const props=overviewFixture()
  props.checks.packageDecisions=[{...props.checks.packages[1],advisory:'GHSA-demo-1234-5678',reason:'private-note',status:'planned'}]
  const page=await dashboard(t,props,null,'ja-JP')
  const requests=[]
  page.on('request',r=>requests.push(r.method()))
  await page.evaluate(()=>Object.defineProperty(navigator,'clipboard',{value:{writeText:async text=>{window.copied=text}},configurable:true}))
  const area=page.locator('.action .agent')
  assert.equal(await area.locator('a').count(),0)
  await area.getByText(/エージェントに相談/).click()
  const text=await area.locator('textarea').inputValue()
  assert.match(text,/@demo\/parser.*1.1.0.*GHSA-demo-1234-5678.*CVE-2000-0002.*2.0.0/s)
  assert.doesNotMatch(text,/private-note|\/demo\/admin|node_modules|1\.2\.0/)
  const edited=text+'\n確認 &path=/test #? + 15%'
  await area.locator('textarea').fill(edited)
  const url=new URL(await area.locator('a').getAttribute('href'))
  assert.equal(url.protocol,'codex:')
  assert.equal(url.host,'new')
  assert.deepEqual([...url.searchParams],[['prompt',edited]])
  await area.getByText('プロンプトをコピー',{exact:true}).click()
  assert.equal(await page.evaluate(()=>window.copied),edited)
  await page.evaluate(()=>Object.defineProperty(navigator,'clipboard',{value:undefined}))
  await area.getByText('プロンプトをコピー',{exact:true}).click()
  await area.getByText(/⌘C/).waitFor()
  await area.locator('textarea').fill('長'.repeat(6000))
  assert.equal(await area.locator('a').count(),0)
  await page.getByText('詳細を確認').click()
  const detail=page.locator('[data-panel=dependency-detail] .agent')
  await detail.getByText(/エージェントに相談/).click()
  assert.ok((await detail.locator('textarea').inputValue()).includes('1.1.0'))
  assert.deepEqual(requests,[])
})

test('UX dashboard holds only the selected advisory and restores it on demand',async t=>{
  const props=overviewFixture()
  props.checks.priorities.push({...props.checks.priorities[0],package:0,path:'/demo/shop'})
  const page=await dashboard(t,props,(url,body)=>{
    assert.equal(url,'/package-decisions')
    assert.equal(body.scope,'/demo/admin')
    assert.equal(body.advisory,'GHSA-demo-1234-5678')
    props.checks.priorities[0].hold=body.status==='accepted'?{reason:body.reason,review:body.review}:null
  })
  const actions=page.locator('.action')
  await actions.first().getByText('Put on hold').click()
  const form=actions.first().locator('form')
  await form.locator('textarea').fill('  ')
  assert.ok(await form.locator('button').isDisabled())
  await form.locator('textarea').fill('Waiting for compatibility')
  await form.locator('button').click()
  await page.locator('.held summary').click()
  assert.equal(await actions.count(),1)
  assert.equal((await page.locator('#review span').innerText()).trim(),'1')
  assert.match(await page.locator('.held').innerText(),/Waiting for compatibility/)
  await page.getByText('Resume review').click()
  await actions.nth(1).waitFor()
  assert.equal(await page.locator('.held').count(),0)
  assert.equal((await page.locator('#review span').innerText()).trim(),'2')
})

test('UX find a dependency, switch views in context, compare severity colors and reach settings',async t=>{
  const p=overviewFixture()
  p.checks.cooldown={days:7,bypass:true}
  p.checks.deferred=[{source:'macos',kind:'Routine update',name:'macOS 15.2',timing:'hold',until:100}]
  p.checks.runtimes=[{source:'php',status:'Active',name:'PHP',path:'/demo/php'}]
  p.groups=[{title:'Tools',inventory:{gaps:[],copies:[]}}]
  p.comparison=fixture().comparison
  p.projects=[{id:'1',root:'/demo/shop',active:true,latest:{at:1,tools:[],locks:[{name:'package-lock.json',state:'Parsed',
    packages:Array.from({length:90},(_,i)=>({name:i===89?'@demo/parser':'lib'+i,position:i===89?'node_modules/@demo/parser':'node_modules/lib'+i,version:'1.2.0'}))}]}}]
  const page=await dashboard(t,p,null,'ja-JP')
  await page.setViewportSize({width:1280,height:800})
  for(const id of ['sources','settings']){
    assert.ok(await page.locator('nav a[href="#'+id+'"]').evaluate(a=>a.getBoundingClientRect().bottom<=innerHeight))
  }
  await page.locator('#waiting summary').click()
  await page.locator('#waiting a[href="#cooldown"]').click()
  await page.locator('.cooldown input[type=number]').waitFor()
  await page.locator('a[href="#waiting"]').click()
  await page.locator('#waiting').waitFor()
  await visit(page,'projects')
  const projects=page.locator('[data-panel=projects]')
  await projects.locator('summary').filter({hasText:'package-lock.json'}).click()
  assert.equal(await projects.locator('li').count(),20)
  await projects.locator('input[type=search]').fill('parser')
  assert.equal(await projects.locator('li').count(),1)
  const review=projects.locator('li .review-findings')
  await review.click()
  const drawer=page.getByRole('dialog')
  assert.match(await drawer.innerText(),/GHSA-demo-1234-5678/)
  assert.doesNotMatch(await drawer.innerText(),/unverified|1\.1\.0/)
  assert.equal(new URL(page.url()).hash,'#projects')
  await page.keyboard.press('Escape')
  await focused(review)
  assert.equal(await projects.locator('input[type=search]').inputValue(),'parser')
  await visit(page,'dependencies')
  assert.equal(await page.locator('.scope select').inputValue(),'')
  await page.locator('.scope select').selectOption('/demo/shop')
  const color=()=>page.locator('.levels [data-level=Critical]').evaluate(e=>getComputedStyle(e).backgroundColor)
  const ja=await color()
  assert.notEqual(ja,await page.locator('.levels [data-level=Unknown]').evaluate(e=>getComputedStyle(e).backgroundColor))
  await page.getByText('English',{exact:true}).click()
  assert.equal(ja,await color())
  await page.setViewportSize({width:390,height:844})
  await visit(page,'dependencies')
  assert.ok(await page.locator('.scope select').evaluate(e=>e.getBoundingClientRect().top>=document.querySelector('header').getBoundingClientRect().bottom))
  const first=page.locator('[data-panel=dependencies] summary').first()
  assert.ok(await first.evaluate(e=>e.getBoundingClientRect().bottom<innerHeight))
  await first.click()
  assert.equal(await page.getByText('Inspect finding').count(),1)
})
