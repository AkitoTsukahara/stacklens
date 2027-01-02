import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'

const site = new URL('../site/', import.meta.url)
const html = readFileSync(new URL('index.html', site), 'utf8')
const privacy = readFileSync(new URL('privacy.html', site), 'utf8')
const security = readFileSync(new URL('security.html', site), 'utf8')
test('Pages ships only static public files and all internal references resolve', () => {
  const files = ['dashboard-ja.png', 'demo.js', 'index.html', 'mark.svg', 'policy.css', 'privacy.html', 'security.html', 'style.css']
  assert.deepEqual(readdirSync(site).sort(), files)
  const pages = new Map([['index.html',html], ['privacy.html',privacy], ['security.html',security]])
  for (const [name, page] of pages) {
    const anchors = Array.from(page.matchAll(/ id="([^"]+)"/g), match => match[1])
    assert.equal(new Set(anchors).size, anchors.length)
    for (const [, element, url] of page.matchAll(/<(\w+)\b[^>]*?\s(?:src|href)="([^"]+)"/g)) {
      if (element === 'a' && (url.startsWith('https://github.com/AkitoTsukahara/') ||
        url.startsWith('https://docs.github.com/en/pages/'))) continue
      if (element === 'a' && url === './') continue
      const [file, fragment] = url.split('#')
      assert.ok(files.includes(file || name),url)
      if (fragment) assert.ok(pages.get(file || name)?.includes('id="'+fragment+'"'),url)
    }
  }
})

test('both policies are linked before installation and only load bundled resources', () => {
  const report = 'https://github.com/AkitoTsukahara/stacklens/security/advisories/new'
  const beforeInstall = html.split('<pre><code>')[0]
  assert.ok(beforeInstall.includes('href="security.html"'))
  assert.ok(readFileSync(new URL('../SECURITY.md',import.meta.url),'utf8').includes(report))
  assert.ok(security.includes('href="'+report+'"'))
  assert.ok(privacy.includes('href="security.html#report"'))
  assert.ok(security.includes('href="privacy.html#storage"'))
  assert.match(html.split('<pre><code>')[0], /href="privacy\.html"/)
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
  assert.ok(privacy.includes('二次利用') && privacy.includes('外部に送信しません'))
  for (const css of ['style.css','policy.css']) {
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
  const snippet = html.match(/<pre><code>([^<]+)<\/code>/)[1]
  assert.ok(readme.includes(snippet))
  assert.ok(html.includes('id="faq"') && html.includes('<summary>'))
})

test('the Japanese demo and download instructions match the release channels', () => {
  const png = readFileSync(new URL('dashboard-ja.png',site))
  assert.equal(png.toString('ascii',1,4),'PNG')
  const size = 'width="'+png.readUInt32BE(16)+'" height="'+png.readUInt32BE(20)+'"'
  assert.ok(html.includes('src="dashboard-ja.png" '+size))
  assert.match(html,/alt="依存パッケージの脆弱性[^"]+2 環境|alt="依存パッケージの脆弱性[^"]+shop[^"]+admin/)
  for (const text of ['架空','macos-arm64.tar.gz','macos-x86_64.tar.gz','SHA256SUMS','brew upgrade stacklens',
    'https://github.com/AkitoTsukahara/stacklens/releases/latest','href="https://github.com/AkitoTsukahara/stacklens/releases"']) {
    assert.ok(html.includes(text),text)
  }
  assert.ok(html.indexOf('公証') < html.indexOf('brew tap'))
})
