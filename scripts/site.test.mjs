import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'

const site = new URL('../site/', import.meta.url)
import { build } from './build-site.mjs'
const output=build()
const home=output.get('index.html')
const html=[...output].filter(([key])=>key.startsWith('docs/')).map(([,doc])=>doc).join('\n')
const privacy=output.get('privacy.html')
const security=output.get('security.html')
test('Pages ships only static public files and all internal references resolve', () => {
  const files = ['connect-ja.png','cooldown-ja.png','dashboard-ja.png','decision-ja.png','demo.js','docs.css','folder-ja.png','index.html','issues-ja.png','mark.svg',
    'policy.css','privacy.html','security.html','setup-ja.png','start-ja.png','style.css']
  assert.deepEqual(readdirSync(site).sort(), files)
  const pages=new Map([...output].filter(([key])=>key.endsWith('.html')))
  assert.equal(pages.size,15)
  assert.match(output.get("docs/cooldown.html"), /7 日間/)
  assert.ok(output.get("docs/cooldown.html").includes("待たずに"))
  for(const [name,page] of pages) {
    assert.ok(!page.includes('{{'),name)
    const anchors=[...page.matchAll(/ id="([^"]+)"/g)].map(m=>m[1])
    assert.equal(new Set(anchors).size,anchors.length,name)
    for(const [,element,link] of page.matchAll(/<(\w+)\b[^>]*?\s(?:src|href)="([^"]+)"/g)) {
      if(element==='a' && (link.startsWith('https://github.com/AkitoTsukahara/') ||
          link==='https://github.com/settings/personal-access-tokens/new' ||
          link==='https://docs.github.com/en/rest/repos/repos#list-repositories-for-the-authenticated-user' ||
          link.startsWith('https://docs.github.com/en/pages/'))) continue
      const url=new URL(link,'https://example.org/stacklens/'+name)
      assert.equal(url.origin,'https://example.org')
      assert.ok(url.pathname.startsWith('/stacklens/'))
      const file=url.pathname.slice('/stacklens/'.length)+(url.pathname.endsWith('/')?'index.html':'')
      assert.ok(output.has(file),name+' -> '+link)
      if(url.hash)assert.ok(pages.get(file)?.includes('id="'+url.hash.slice(1)+'"'),name+' -> '+link)
    }
    if (name.startsWith('docs/')) {
      assert.equal((page.match(/aria-current="page"/g)??[]).length,1)
      for (const [,id] of page.matchAll(/<h2 id="([^"]+)"/g)) assert.ok(page.includes('href="#'+id+'"'))
    }
  }
})
test('setup guide covers the first success, optional paths and recovery with current screenshots',()=>{
  const setup=output.get('docs/setup.html')
  assert.ok(home.includes('href="docs/setup.html"'))
  for(const label of ['読み取り完了','基本設定完了','未確認','このフォルダを登録してスキャン','登録して同期','Issue 取得成功'])assert.ok(setup.includes(label),label)
  for(const name of ['start','setup','folder','connect','issues']){
    const png=output.get(name+'-ja.png')
    assert.ok(html.includes('src="../'+name+'-ja.png" width="'+png.readUInt32BE(16)+'" height="'+png.readUInt32BE(20)+'"'),name)
  }
  for(const page of [privacy,security]){
    assert.ok(page.includes('dgpproduction.blob.core.windows.net'))
    assert.doesNotMatch(page,/開発版のみ/)
  }
})
test('token creation opens an external tab with no request context',()=>{
  assert.ok(output.get('docs/github.html').includes('href="https://github.com/settings/personal-access-tokens/new" target="_blank" rel="noopener noreferrer"'))
})

test('GitHub guide maps each operation to its read-only permission',()=>{
  const page=output.get('docs/github.html')
  assert.ok(page.includes('Add permissions') && page.includes('Read-only'))
  for(const term of ['All repositories','User permissions','Dependency graph','機能が無効'])assert.ok(page.includes(term))
  for(const [action,permission] of [['一覧を取得','Metadata'],['未完了の Issue','Issues'],['依存パッケージ（非公開）','Contents'],['Dependabot アラート','Dependabot alerts']]){
    assert.ok(page.includes('scope="row">'+action+'</th><td>'+permission+'</td>'))
  }
})

test('both policies are linked before installation and only load bundled resources', () => {
  const report = 'https://github.com/AkitoTsukahara/stacklens/security/advisories/new'
  const beforeInstall = output.get("docs/install.html").split('<pre><code>')[0]
  assert.ok(beforeInstall.includes('href="../security.html"'))
  assert.ok(readFileSync(new URL('../SECURITY.md',import.meta.url),'utf8').includes(report))
  assert.ok(security.includes('href="'+report+'"'))
  assert.ok(privacy.includes('href="security.html#report"'))
  assert.ok(security.includes('href="privacy.html#storage"'))
  assert.ok(beforeInstall.includes('href="../privacy.html"'))
  for (const file of ['README.md','README.ja.md']) {
    const guide = readFileSync(new URL('../'+file,import.meta.url),'utf8')
    assert.ok(guide.includes('https://akitotsukahara.github.io/stacklens/privacy.html'))
    assert.ok(guide.includes(report))
  }
  for (const policy of [privacy,security]) {
    assert.doesNotMatch(policy, /<(script|iframe|form|object|embed)\b|127\.0\.0\.1:\d+\//i)
    assert.ok(policy.includes("default-src 'none'"))
    assert.ok(policy.includes('<meta name="referrer" content="no-referrer">'))
  }
  for(const page of [privacy,security]){
    for(const expected of ['初期設定はオフ','registry.npmjs.org','repo.packagist.org','すべて選択'])assert.ok(page.includes(expected))
  }
  assert.ok(privacy.includes('<h1 id="policy">プライバシーポリシー</h1>'))
  assert.ok(privacy.includes('二次利用') && privacy.includes('外部に送信しません'))
  for (const css of ['style.css','policy.css','docs.css']) {
    assert.doesNotMatch(readFileSync(new URL(css,site),'utf8'),/@import|url\s*\(/i)
  }
})

test('the published list covers each fixed public feed host', () => {
  const feeds = new URL('../crates/infra/src/feeds/',import.meta.url)
  const hosts = new Set()
  for (const file of readdirSync(feeds).filter(f => f.endsWith('.rs'))) {
    const source = readFileSync(new URL(file,feeds),'utf8')
    for (const [,host] of source.matchAll(/const URL:\s*&(?:'static\s+)?str\s*=\s*(?:concat!\(\s*)?"https:\/\/([^/"]+)/g)) {
      hosts.add(host)
    }
  }
  assert.ok(hosts.size >= 9)
  for (const host of hosts) assert.ok(privacy.includes(host),host)
})
test('installation snippet matches the Japanese guide', () => {
  const readme = readFileSync(new URL('../README.ja.md', import.meta.url), 'utf8')
  const snippet = output.get("docs/install.html").match(/<pre><code>([^<]+)<\/code>/)[1]
  assert.ok(readme.includes(snippet))
  assert.ok(output.has('docs/faq.html') && html.includes('<summary>'))
})

test('the Japanese demo and download instructions match the release channels', () => {
  const png = readFileSync(new URL('dashboard-ja.png',site))
  assert.equal(png.toString('ascii',1,4),'PNG')
  const size = 'width="'+png.readUInt32BE(16)+'" height="'+png.readUInt32BE(20)+'"'
  assert.ok(html.includes('src="../dashboard-ja.png" '+size))
  assert.match(html,/alt="依存パッケージの脆弱性[^"]+2 環境|alt="依存パッケージの脆弱性[^"]+shop[^"]+admin/)
  for (const text of ['架空','macos-arm64.tar.gz','macos-x86_64.tar.gz','SHA256SUMS','brew upgrade stacklens',
    'https://github.com/AkitoTsukahara/stacklens/releases/latest','href="https://github.com/AkitoTsukahara/stacklens/releases"']) {
    assert.ok(html.includes(text),text)
  }
  assert.ok(html.indexOf('公証') < html.indexOf('brew tap'))
})

test('the introduction connects routine checks to updates and dependency risks', () => {
  assert.ok(home.includes('更新チェックを、<br><em>手軽な習慣に。</em>'))
  for (const text of ['依存パッケージ','更新漏れ','既知の脆弱性','自動で更新することはありません']) {
    assert.ok(home.includes(text),text)
  }
})

test('the landing page stays short and both pages identify the current version', () => {
  const manifest=readFileSync(new URL('../web/Cargo.toml',import.meta.url),'utf8')
  const version=manifest.match(/^version = "([0-9.]+)"$/m)[1]
  assert.doesNotMatch(home,/<pre>|<details>|<figure>/)
  for(const link of ['docs/','docs/install.html','docs/faq.html','privacy.html','security.html']) {
    assert.ok(home.includes('href="'+link+'"'),link)
  }
  assert.equal(home.match(/href="privacy\.html"/g)?.length,1)
  assert.match(home.split('</header>')[0],/<header\b[^>]*>[\s\S]*href="privacy\.html"/)
  for(const page of [home,html]) {
    assert.ok(page.includes('最新版 v'+version))
    assert.deepEqual([...new Set(page.match(/v\d+\.\d+\.\d+/g))],['v'+version])
  }
  assert.ok(html.includes('stacklens-'+version+'-macos-$(uname -m).tar.gz'))
  for (const text of ['stacklens --version','この Mac をスキャン','プロジェクトをスキャン','同期','検出内容を見る','判断を保存','未完了の Issue','一覧を取得','登録して同期','失敗した項目だけ再試行','手動']) assert.ok(html.includes(text),text)
})
