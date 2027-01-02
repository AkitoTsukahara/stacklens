<script lang="ts">
  import { onDestroy } from 'svelte'
  import { router } from '@inertiajs/svelte'
  import { tr, describe } from './i18n.svelte'
  import { notify } from './Notice.svelte'
  import type { Repo } from './GitHub.svelte'

  type Candidate = {name:string, private?:boolean, archived?:boolean, hasIssues?:boolean}
  type Choice = 'sync' | 'more' | 'cancel'
  type Source = 'issues' | 'sbom' | 'alerts'
  let { repositories, busy=$bindable() }: {repositories:Repo[], busy:boolean} = $props()
  let input:HTMLInputElement
  let issues=$state(true)
  let dependencies=$state(false)
  let alerts=$state(true)
  let query=$state('')
  let list=$state<Candidate[] | null>(null)
  let chosen=$state<string[]>([])
  let excluded=$state<string[]>([])
  let more=$state(false)
  let waiting=$state(false)
  let controller:AbortController|undefined
  let decide:((choice:Choice)=>void)|undefined
  let failure=$state('')
  let total=$state(0)
  let completed=$state(0)
  let errors=$state<{name:string,source:Source,error:string}[]>([])
  const active=$derived(repositories.filter(r=>r.active))
  const registered=$derived(new Set(active.map(r=>r.name)))
  const selected=$derived(list ? chosen : [...registered].filter(n=>!excluded.includes(n)))
  const filtered=$derived<Candidate[]>((list ?? active).filter(r=>r.name.includes(query.trim().toLowerCase())))
  const names=$derived(new Set([...selected,...filtered.map(r=>r.name)]))
  const sources=$derived<Source[]>([
    ...(issues ? ['issues' as const] : []),
    ...(dependencies ? ['sbom' as const] : []),
    ...(dependencies && alerts ? ['alerts' as const] : [])
  ])
  const ready=$derived(selected.length>0 && selected.length<=100 && sources.length>0)
  function choose(next:string[]){
    if(list) chosen=next
    else excluded=[...registered].filter(name=>!next.includes(name))
  }

  function cancel(){
    if(input)input.value=''
    controller?.abort()
    decide?.('cancel')
  }
  onDestroy(cancel)

  function register(names:string[]){
    return new Promise<Repo[]|null>(resolve=>{
      let result:Repo[]|null=null
      router.post('/github',{action:'select_many',value:JSON.stringify(names)},{
        preserveScroll:true,preserveState:true,preserveUrl:true,
        onSuccess:({props})=>{
          if(props.githubFailed===false)result=props.repositories as Repo[]
        },
        onFinish:()=>resolve(result)
      })
    })
  }

  async function start(discover:boolean){
    if(busy || (!discover && !ready))return
    // This operation alone owns the credential. Never pass it through Inertia.
    let token=input.value
    input.value=''
    controller=new AbortController()
    const {signal}=controller
    signal.addEventListener('abort',()=>{token=''},{once:true})
    busy=true
    failure=''
    total=completed=0
    errors=[]
    query=''
    let refresh=false
    let timer:number|undefined
    async function send(path:string,body:Record<string,string>){
      const cookie=document.cookie.split('; ').find(c=>c.startsWith('XSRF-TOKEN='))
      const response=await fetch(path,{
        method:'POST',mode:'same-origin',redirect:'error',cache:'no-store',signal,
        headers:{Authorization:'Bearer '+token,'Content-Type':'application/json',
          'X-XSRF-TOKEN':decodeURIComponent(cookie?.slice('XSRF-TOKEN='.length)??'')},
        body:JSON.stringify(body)
      })
      if(response.status===403 || response.status===419){
        refresh=false
        notify(tr('Could not complete this action.'),true,true)
        cancel()
      }
      if(!response.ok)throw new Error()
      const data=await response.json()
      signal.throwIfAborted()
      return data
    }
    try{
      if(discover){
        const rows=new Map<string,Candidate>()
        let page=1
        more=true
        let choice:Choice='more'
        while(choice==='more'){
          for(let i=0;i<10 && more;i++){
            const data=await send('/github/repositories',{page:String(page++)})
            if(data.error){failure=describe(data.error);return}
            if(!Array.isArray(data.rows)||typeof data.more!=='boolean')throw new Error()
            for(const row of data.rows)rows.set(row.name,row)
            more=data.more
          }
          if(!rows.size){failure=tr('No repositories returned. Check the repository access granted to your token.');return}
          list=[...rows.values()]
          waiting=true
          timer ??= window.setTimeout(()=>{
            failure=tr('Selection expired. Enter your token again.')
            cancel()
          },300_000)
          choice=await new Promise<Choice>(resolve=>{decide=resolve})
          waiting=false
          decide=undefined
          if(choice==='cancel'||signal.aborted)return
        }
        clearTimeout(timer)
      }
      if(!ready || signal.aborted)return
      const targets=[...selected]
      const actions=[...sources]
      const additions=targets.filter(n=>!registered.has(n))
      const saved=additions.length ? await register(additions) : active
      if(signal.aborted)return
      const ids=new Map(saved?.filter(r=>r.active).map(r=>[r.name,r.id]))
      if(targets.some(n=>!ids.has(n))){failure=describe('Could not read or save GitHub history.');return}
      list=null
      total=targets.length*actions.length
      refresh=true
      for(const name of targets){
        for(const source of actions){
          const data=await send('/github/sync',{action:source,value:ids.get(name)!})
          if(typeof data.stop!=='boolean' || (data.error!==null && typeof data.error!=='string'))throw new Error()
          if(data.error)errors.push({name,source,error:data.error})
          completed++
          if(data.stop)return
        }
      }
    }catch{
      if(!signal.aborted)failure=tr('Sync interrupted. Check the local connection and try again.')
    }finally{
      token=''
      clearTimeout(timer)
      controller=undefined
      list=null
      chosen=[]
      query=''
      busy=false
      if(refresh)router.get('/',{},{preserveScroll:true,preserveState:true,preserveUrl:true,replace:true})
    }
  }
</script>

<svelte:window onpagehide={cancel}/>
<div class="picker">
  <fieldset disabled={busy&&!waiting}>
    <legend>{tr('Sync options')}</legend>
    <label><input type="checkbox" bind:checked={issues}/> {tr('Open issues')}</label>
    <label><input type="checkbox" bind:checked={dependencies}/> {tr('Dependencies (SBOM)')}</label>
    {#if dependencies}
      <label><input type="checkbox" bind:checked={alerts}/> {tr('Include Dependabot alerts')}</label>
    {/if}
  </fieldset>
  {#if dependencies}
    <p>{tr('For private SBOMs grant Contents read access. Alerts require Dependabot alerts read access and the feature enabled on GitHub.')}</p>
  {/if}
  {#if !busy || waiting}
    {#if waiting}<p>{tr('Select repositories to register and sync within five minutes. Only selected repositories will be read.')}</p>{/if}
    {#if list || active.length}
      {#if list || active.length>5}
        <label>{tr('Search repositories')} <input type="search" bind:value={query}/></label>
      {/if}
      <div class="heading">
        <span>{tr('Selected')} {selected.length} / 100</span>
        {#if names.size>selected.length}
          <button class="secondary" disabled={names.size>100} onclick={()=>choose([...names])}>{tr('Select filtered')}</button>
        {/if}
        <button class="secondary" disabled={!selected.length} onclick={()=>choose([])}>{tr('Clear selection')}</button>
      </div>
      <div class="candidates">
        {#each filtered as row (row.name)}
          <label>
            <input type="checkbox" checked={selected.includes(row.name)} disabled={!selected.includes(row.name)&&selected.length>=100}
              onchange={e=>choose(e.currentTarget.checked?[...selected,row.name]:selected.filter(n=>n!==row.name))}/>
            <span>{row.name}
              {#if list && registered.has(row.name)} · {tr('Already registered')}{/if}
              {#if row.private} · {tr('Private')}{/if}
              {#if row.archived} · {tr('Archived')}{/if}
              {#if row.hasIssues===false} · {tr('Issues disabled')}{/if}
            </span>
          </label>
        {:else}<p>{tr('No matching repositories.')}</p>{/each}
      </div>
      {#if query && selected.length}<small>{selected.join(', ')}</small>{/if}
    {/if}
  {/if}
  <form hidden={busy} autocomplete="off" onsubmit={e=>{
    e.preventDefault()
    start(e.submitter?.getAttribute('value')==='list'||!active.length)
  }}>
    <label>{tr('One-time token')}
      <input bind:this={input} type="password" required autocomplete="off" pattern="github_pat_[A-Za-z0-9_]+" maxlength="255" disabled={busy}/>
    </label>
    <div class="heading">
      {#if active.length}<button disabled={!ready}>{tr('Sync selected')} · {selected.length}</button>{/if}
      <button class={{secondary:active.length>0}} value="list">{tr('Fetch list')}</button>
    </div>
  </form>
  {#if busy}
    <div class="heading">
      {#if waiting}
        <button disabled={!ready} onclick={()=>decide?.('sync')}>{tr('Register and sync')} · {selected.length}</button>
        {#if more}<button class="secondary" onclick={()=>decide?.('more')}>{tr('Load more repositories')}</button>{/if}
      {:else if !total}<span role="status">{list?tr('Syncing…'):tr('Loading repositories…')}</span>{/if}
      <button class="secondary" onclick={cancel}>{tr('Cancel')}</button>
    </div>
  {/if}
  {#if total}
    <p role="status">{busy?tr('Sync progress'):completed<total?tr('Sync stopped'):tr('Sync finished')} · {completed} / {total}
      {#if errors.length} · {tr('Sync failed')} {errors.length}{/if}
    </p>
  {/if}
  {#if errors.length}
    <ul role="alert">
      {#each errors as item}
        <li>{item.name} · {item.source==='issues'?tr('Open issues'):item.source==='sbom'?tr('Dependencies (SBOM)'):tr('Dependabot alerts')} · {describe(item.error)}</li>
      {/each}
    </ul>
  {/if}
  {#if failure}<p role="alert">{failure}</p>{/if}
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
  input[type=checkbox] { flex:none; width:1rem; height:1rem; accent-color:#006859; margin:0 }
  fieldset { display:flex; flex-wrap:wrap; gap:1rem; padding:0; border:0; margin:0 }
  fieldset label { display:flex; align-items:center; gap:.5rem }
  legend { font-weight:bold; margin-bottom:.5rem }
  form:not([hidden]) { display:grid; gap:1rem }
  ul { margin:0; max-height:12rem; overflow:auto }
</style>
