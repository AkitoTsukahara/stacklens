import { strict as assert } from 'node:assert'
import { readdirSync, readFileSync } from 'node:fs'
import test from 'node:test'
import { parse } from 'svelte/compiler'
import { japanese, messages } from '../resources/js/ja.ts'

const verbatim = new Set([
  'StackLens', 'UTC', 'Composer', 'macOS', '· macOS', 'CVSS v3', 'SHA-256',
  '~/Library/Application Support/StackLens', 'owner/repository', '/absolute/path',
])

test('visible text and accessible labels use the local dictionary', () => {
  const used = new Set(['Revision unknown']) // revisionLabel in i18n.svelte.ts
  const dir = 'resources/js/'
  for (const file of readdirSync(dir).filter(name => name.endsWith('.svelte'))) {
    const source = readFileSync(dir + file, 'utf8')
    function walk(node) {
      if (!node || typeof node !== 'object') return
      if (node.type === 'Attribute' && !['aria-label','title','placeholder','alt'].includes(node.name)) return
      if (node.type === 'Text') {
        const text = node.data.trim()
        if (/[a-zA-Z]/.test(text)) assert.ok(verbatim.has(text), file + ': ' + text)
        return
      }
      if (node.type === 'CallExpression' && node.callee.name === 'tr') {
        const label = node.arguments[0].value
        assert.ok(Object.hasOwn(japanese,label), file + ': ' + label)
        used.add(label)
        return
      }
      for (const [key,value] of Object.entries(node)) {
        if (!['metadata','loc','attributesMap'].includes(key)) walk(value)
      }
    }
    walk(parse(source,{modern:true}))
  }
  assert.deepEqual(used, new Set(Object.keys(japanese)))
  for (const map of [japanese,messages]) {
    for (const [english,translation] of Object.entries(map)) {
      assert.match(translation,/[ぁ-んァ-ヶ一-龯／]/u,english)
    }
  }
})
