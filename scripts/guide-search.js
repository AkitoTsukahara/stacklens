const search = document.querySelector('#search')
const dialog = document.querySelector('dialog')
const input = dialog.querySelector('input')
const results = dialog.querySelector('#results')
const normalize = value => value.normalize('NFKC').toLowerCase()

function filter() {
  const query = normalize(input.value.trim())
  const words = query.split(/\s+/)
  const hits = chapters.filter(item => words.every(word => normalize(item.title+' '+item.text).includes(word)))
  results.replaceChildren()
  dialog.querySelector('[role=status]').textContent = hits.length ? hits.length+' 件' : '一致する項目がありません。別の言葉で検索してください。'
  for (const item of hits) {
    const link = document.createElement('a')
    link.href = item.href
    link.textContent = item.title
    const snippet = document.createElement('small')
    const start = Math.max(0,normalize(item.text).indexOf(words[0])-20)
    snippet.textContent = (start?'…':'')+item.text.slice(start,start+84)
    link.append(snippet)
    link.addEventListener('click',()=>dialog.close())
    results.append(link)
  }
}
function openSearch() {
  dialog.showModal()
  input.select()
  filter()
  dialog.scrollTop=0
}
search.hidden = false
search.addEventListener('click',openSearch)
input.addEventListener('input',filter)
input.addEventListener('keydown',event=>{
  if (event.key==='Enter' && !event.isComposing) {
    event.preventDefault()
    results.querySelector('a')?.click()
  }
})
document.addEventListener('keydown',event=>{
  if((event.metaKey || event.ctrlKey) && event.key.toLowerCase()==='k'){
    event.preventDefault()
    openSearch()
  }
})
const narrow = matchMedia('(max-width: 850px)')
const menu = document.querySelector('nav details')
function adapt() { menu.open = !narrow.matches }
adapt()
narrow.addEventListener('change',adapt)

if(navigator.clipboard) for(const pre of document.querySelectorAll('pre')){
  const button = document.createElement('button')
  button.textContent = 'コピー'
  button.addEventListener('click',async()=>{
    try {
      await navigator.clipboard.writeText(pre.querySelector('code').textContent)
      button.textContent='コピーしました'
    } catch {
      button.textContent='手動で選択してください'
    }
  })
  pre.prepend(button)
}
