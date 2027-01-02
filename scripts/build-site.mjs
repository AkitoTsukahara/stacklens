// Build the public site from the release manifest and an explicit list of guide chapters.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { version } from './release/metadata.mjs'

const sections = [
  ['はじめに', [['index','初めての StackLens'], ['install','インストールと起動'], ['setup','初期セットアップガイド']]],
  ['資産を調べる', [['scan','Mac のスキャン'], ['projects','ローカルプロジェクト'], ['sync','公開データの同期']]],
  ['脆弱性を管理する', [['dashboard','検出結果の読み方'], ['decision','対応判断と再確認'], ['cooldown','更新の待機期間']]],
  ['連携・運用', [['github','GitHub と新着 Issue'], ['manage','比較・出力・更新'], ['faq','よくある質問']]],
]
const topics = sections.flatMap(([section,entries])=>entries.map(([id,title])=>({id,title,section})))
const latest = 'https://github.com/AkitoTsukahara/stacklens/releases/latest'
const render = html => html.replaceAll('{{version}}',version)
const read = name => readFileSync(new URL('../'+name, import.meta.url),'utf8')

function page(topic, i) {
  const {id,title,section,body} = topic
  const nav = sections.map(([group,links])=>`<div><b>${group}</b>
    ${links.map(([key,name])=>`<a href="${key}.html"${key===id?' aria-current="page"':''}>${name}</a>`).join('\n')}
  </div>`).join('\n')
  const outline = [...body.matchAll(/<h2 id="([^"]+)">([^<]+)<\/h2>/g)]
    .map(([,key,name])=>`<a href="#${key}">${name}</a>`).join('\n')
  const step = (other,rel,label) => other
    ? `<a rel="${rel}" href="${other.id}.html"><small>${label}</small>${other.title}</a>` : '<span></span>'
  return `<!doctype html>
<html lang="ja">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <meta name="referrer" content="no-referrer">
  <title>${title} | StackLens ドキュメント</title>
  <link rel="icon" href="../mark.svg">
  <link rel="stylesheet" href="../docs.css">
  <script src="../docs.js" defer></script>
</head>
<body>
<header><div class="wrap">
  <a class="logo" href="../"><img width="32" height="32" src="../mark.svg" alt="">StackLens</a>
  <a class="version" href="${latest}">最新版 v${version}</a>
  <button id="search" hidden>ドキュメントを検索 <kbd>⌘ K</kbd></button>
  <a class="repo" href="https://github.com/AkitoTsukahara/stacklens">GitHub ↗</a>
</div></header>
<div class="wrap layout">
  <nav aria-label="ドキュメント"><details open><summary>ドキュメントの目次</summary>${nav}</details></nav>
  <main>
    <div class="path"><a href="./">ドキュメント</a>　/　${section}</div>
    <h1>${title}</h1>
    ${outline ? `<aside><b>このページの内容</b>${outline}</aside>` : ''}
    <article>${body}</article>
    <div class="steps">${step(topics[i-1],'prev','← 前へ')}${step(topics[i+1],'next','次へ →')}</div>
    <footer><a href="../privacy.html">プライバシー</a><a href="../security.html">セキュリティ</a><a href="../">トップ</a></footer>
  </main>
</div>
<dialog aria-label="ドキュメントを検索">
  <form method="dialog"><input type="search" autofocus aria-label="検索語" placeholder="機能名や操作を検索"><button>閉じる</button></form>
  <p role="status"></p><div id="results"></div>
</dialog>
</body></html>\n`
}

export function build() {
  const files = new Map()
  for (const file of readdirSync(new URL('../site/',import.meta.url))) {
    files.set(file, file.endsWith('.png') ? readFileSync(new URL('../site/'+file,import.meta.url)) : render(read('site/'+file)))
  }
  const search = []
  for (const [i,topic] of topics.entries()) {
    const body = render(read('docs/guide/'+topic.id+'.html'))
    const name = topic.id+'.html'
    files.set('docs/'+name,page({...topic,body},i))
    for(const part of body.split(/(?=<h2 id=)/)) {
      const heading = part.match(/^<h2 id="([^"]+)">([^<]+)<\/h2>/)
      search.push({ href:name+(heading?'#'+heading[1]:''), title:topic.title+(heading?' · '+heading[2]:''),
        text:part.replace(/<[^>]*>/g,' ').replace(/\s+/g,' ').trim() })
    }
  }
  files.set('docs.js', 'const chapters = '+JSON.stringify(search)+'\n'+read('scripts/guide-search.js'))
  return files
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const destination = process.argv[2]
  if (!destination) throw Error('Specify an empty output directory')
  mkdirSync(destination,{recursive:true})
  if (readdirSync(destination).length) throw Error('Output directory must be empty')
  mkdirSync(join(destination,'docs'))
  for(const [name,contents] of build()) writeFileSync(join(destination,name),contents)
}
