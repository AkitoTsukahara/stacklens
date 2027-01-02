const check = document.querySelector('#check')
check.hidden = false
check.addEventListener('click', () => {
  const updated = document.querySelector('#manual').classList.toggle('updated')
  document.querySelector('#ver').textContent = updated ? '2.8.2' : '2.8.1'
  document.querySelector('#count').textContent = updated ? '要確認 1 件' : '要確認 2 件'
  document.querySelector('#result').textContent = updated
    ? '手動版は修正済み。Homebrew 版に 1 件残っています。'
    : '同じ問題が 2 つの導入先にあります。'
  check.firstChild.textContent = updated ? '更新前に戻す ' : '手動版を更新して再確認 '
})
const copy = document.querySelector('#copy')
if (navigator.clipboard) copy.hidden = false
copy.addEventListener('click', async () => {
  try {
    await navigator.clipboard.writeText(document.querySelector('pre code').textContent)
    copy.textContent = 'コピーしました'
  } catch {
    copy.textContent = '手動で選択してください'
  }
  setTimeout(() => { copy.textContent = 'コピー' }, 2500)
})
