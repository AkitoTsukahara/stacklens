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
    checks: { sources, packages: [], impact: {products: []}, priorities: [], composer: [],
      runtimes: [], decisions: [], rechecks: [], checkedAt: 100, versions: {} },
    comparison: { state: 'compared', scans: [{id:'2',at:2},{id:'1',at:1}],
      before:'1', after:'2', changes:[], warnings:[] },
  }
}

async function dashboard(t, props, refresh) {
  const page = await browser.newPage({ viewport: {width: 1100, height: 640} })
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
      refresh(url.pathname)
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
  props.checks.packages = [item, {...item,name:'matched',hits:['GHSA-test'],reason:'ranges'},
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
  await page.getByText(/Showing 200 of 201/).waitFor()
  assert.equal(await page.locator('li').count(),200)
  await search.fill('checked')
  await page.getByText(/No match in saved ranges/).waitFor()
  await search.fill('preview')
  await page.getByText(/Version unverified/).waitFor()
  await search.fill('matched')
  await page.getByLabel(/Unverified or incomplete/).check()
  await page.getByText(/ranges could not/).waitFor()
  await page.getByText('GHSA-test').waitFor()
})
