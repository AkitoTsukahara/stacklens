import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'

const site = new URL('../site/', import.meta.url)
const html = readFileSync(new URL('index.html', site), 'utf8')
test('Pages ships only static public files and all internal references resolve', () => {
  assert.deepEqual(readdirSync(site).sort(), ['demo.js', 'index.html', 'mark.svg', 'style.css'])
  const anchors = Array.from(html.matchAll(/ id="([^"]+)"/g), match => match[1])
  assert.equal(new Set(anchors).size, anchors.length)
  for (const [, attribute, url] of html.matchAll(/ (src|href)="([^"]+)"/g)) {
    if (url.startsWith('#')) assert.ok(anchors.includes(url.slice(1)), url)
    else if (attribute === 'href' && url.startsWith('https://github.com/AkitoTsukahara/')) continue
    else assert.ok(readdirSync(site).includes(url), url)
  }
})
test('installation snippet matches the Japanese guide', () => {
  const readme = readFileSync(new URL('../README.ja.md', import.meta.url), 'utf8')
  const snippet = html.match(/<pre><code>([^<]+)<\/code>/)[1]
  assert.ok(readme.includes(snippet))
  assert.ok(html.includes('id="faq"') && html.includes('<summary>'))
})
