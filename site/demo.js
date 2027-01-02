const check = document.querySelector('#check')
const initial = document.querySelector('#result').textContent
const action = check.firstChild.textContent
check.hidden = false
check.addEventListener('click', () => {
  const updated = document.querySelector('#package').classList.toggle('updated')
  document.querySelector('#ver').textContent = updated ? '2.0.0' : '1.2.0'
  document.querySelector('#status').textContent = updated ? '修正済み' : '脆弱性'
  document.querySelector('#count').textContent = updated ? '要確認 1 件' : '要確認 2 件'
  document.querySelector('#result').textContent = updated
    ? '要確認はあと 1 件。次は Node.js の更新を検討します。'
    : initial
  check.firstChild.textContent = updated ? '更新前に戻す ' : action
})
