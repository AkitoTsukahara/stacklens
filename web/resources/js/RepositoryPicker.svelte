<script lang="ts">
  import { onDestroy } from 'svelte'
  import { tr, describe } from './i18n.svelte'
  import { notify } from './Notice.svelte'
  import { router } from '@inertiajs/svelte'
  import type { Repo } from './GitHub.svelte'

  let { repositories }: {repositories:Repo[]} = $props()
  let open=$state(false)
  let fetching=$state(false)
  let saving=$state(false)
  let names=$state<string[]>([])
  let chosen=$state<string[]>([])
  let query=$state('')
  let page=$state(1)
  let more=$state(true)
  let failure=$state('')
  let controller:AbortController|undefined
  const active=$derived(new Set(repositories.filter(r=>r.active).map(r=>r.name)))
  const selected=$derived(chosen.filter(n=>!active.has(n)))
  const filtered=$derived(names.filter(n=>n.includes(query.trim().toLowerCase())))
  const available=$derived(filtered.filter(n=>!active.has(n)&&!selected.includes(n)))

  function close(){
    controller?.abort()
    open=false
    fetching=false
    names=[]
    chosen=[]
    query=''
    page=1
    more=true
    failure=''
  }
  onDestroy(()=>controller?.abort())

  async function load(form:HTMLFormElement){
    if(fetching||saving)return
    const token=form.querySelector('input')!.value
    form.reset()
    controller=new AbortController()
    const {signal}=controller
    failure=''
    fetching=true
    try{
      // The credential lives only for this explicit batch, never in page props.
      for(let i=0;i<10 && more;i++){
        const cookie=document.cookie.split('; ').find(c=>c.startsWith('XSRF-TOKEN='))
        const response=await fetch('/github/repositories',{
          method:'POST',mode:'same-origin',redirect:'error',cache:'no-store',signal,
          headers:{Authorization:'Bearer '+token,'Content-Type':'application/json',
            'X-XSRF-TOKEN':decodeURIComponent(cookie?.slice('XSRF-TOKEN='.length)??'')},
          body:JSON.stringify({page:String(page)})
        })
        if(response.status===403 || response.status===419){
          notify(tr('Could not complete this action.'),true,true)
          return
        }
        if(!response.ok)throw new Error()
        const data=await response.json()
        if(signal.aborted)return
        if(data.error){failure=data.error;return}
        if(!Array.isArray(data.names)||typeof data.more!=='boolean')throw new Error()
        names=Array.from(new Set([...names,...data.names]))
        more=data.more
        page++
      }
    }catch{
      if(!signal.aborted)failure='GitHub request failed or rate limited.'
    }finally{
      if(!signal.aborted)fetching=false
    }
  }
  function save(){
    if(saving||fetching||!selected.length)return
    saving=true
    router.post('/github',{action:'select_many',value:JSON.stringify(selected)},{
      preserveScroll:true,preserveState:true,preserveUrl:true,
      onSuccess:({props})=>{
        if(props.githubFailed===false)close()
        if(props.githubMessage)notify(describe(String(props.githubMessage)),props.githubFailed!==false)
      },
      onFinish:()=>{saving=false}
    })
  }
</script>
<div class="picker">
  {#if !open}
    <button onclick={()=>open=true}>{tr('Choose from GitHub')}</button>
  {:else}
    <div class="heading">
      <strong>{tr('Choose from GitHub')}</strong>
      <button class="secondary" disabled={saving} onclick={close}>{tr('Close list')}</button>
    </div>
    {#if more}
      <p>{tr('Fetch repository names visible to this token. Only the names you confirm are saved. Issues are fetched separately.')}</p>
      <form onsubmit={e=>{e.preventDefault();load(e.currentTarget)}}>
        <label>{tr('One-time token')}
          <input type="password" required autocomplete="off" pattern="github_pat_[A-Za-z0-9_]+" maxlength="255" disabled={fetching||saving}/>
        </label>
        <button disabled={fetching||saving}>{fetching?tr('Loading repositories…'):page>1?tr('Load more repositories'):tr('Fetch list')}</button>
      </form>
    {/if}
    {#if failure}<p role="alert">{describe(failure)}</p>{/if}
    {#if names.length}
      <label>{tr('Search repositories')} <input type="search" bind:value={query}/></label>
      <div class="heading">
        <span role="status">{filtered.length} / {names.length} · {tr('Selected')} {selected.length} / 100</span>
        <button class="secondary" disabled={saving||!available.length||selected.length+available.length>100} onclick={()=>chosen=[...selected,...available]}>{tr('Select filtered')}</button>
        <button class="secondary" disabled={saving||!selected.length} onclick={()=>chosen=[]}>{tr('Clear selection')}</button>
      </div>
      <div class="candidates">
        {#each filtered as name (name)}
          <label>
            {#if active.has(name)}
              <input type="checkbox" checked disabled/> {name} · {tr('Already registered')}
            {:else}
              <input type="checkbox" checked={selected.includes(name)} onchange={e=>chosen=e.currentTarget.checked?[...selected,name]:selected.filter(n=>n!==name)} disabled={saving||(!selected.includes(name)&&selected.length>=100)}/> {name}
            {/if}
          </label>
        {:else}<p>{tr('No matching repositories.')}</p>{/each}
      </div>
      {#if selected.length}<small>{selected.join(', ')}</small>{/if}
      <button disabled={!selected.length||saving||fetching} onclick={save}>{tr('Register selected')} · {selected.length}</button>
    {:else if !more}<p>{tr('No repositories returned. Check the repository access granted to your token.')}</p>{/if}
  {/if}
</div>
<style>
  .picker { display:grid; grid-template-columns:minmax(0,1fr); gap:1rem; margin-block:1rem; overflow-wrap:anywhere }
  .heading { display:flex; flex-wrap:wrap; align-items:center; gap:1rem }
  .heading :first-child { margin-inline-end:auto }
  .picker p { margin:0 }
  .picker button { justify-self:start }
  .picker button.secondary { color:#005c56; background:#edf5f3 }
  .picker button.secondary:hover { background:#daeee8 }
  .picker input:not([type=checkbox]) { width:100%; display:block; margin-top:.5rem; padding:.5rem; font:inherit }
  .candidates { max-height:18rem; overflow:auto; padding:.5rem; border:1px solid #dce4ec; border-radius:.5rem }
  .candidates label { display:flex; align-items:center; gap:.5rem; padding:.5rem; cursor:pointer }
  .candidates label:hover { background:#edf5f3 }
  .candidates input { flex:none; width:1rem; height:1rem; accent-color:#006859; margin:0 }
</style>
