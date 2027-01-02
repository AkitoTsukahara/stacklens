<script lang="ts">
  import { onDestroy, tick } from 'svelte'
  import { router } from '@inertiajs/svelte'
  import { tr, describe } from './i18n.svelte'
  import { notify } from './Notice.svelte'
  import type { Repo } from './GitHub.svelte'

  type Candidate = {name:string, private?:boolean, archived?:boolean, hasIssues?:boolean}
  type Choice = 'sync' | 'more' | 'cancel'
  import GitHubReport, {type Source, type Outcome} from './GitHubReport.svelte'
  let { repositories, busy=$bindable() }: {repositories:Repo[], busy:boolean} = $props()
  let input:HTMLInputElement
  let issues=$state(true)
  let dependencies=$state(false)
  let alerts=$state(false)
  let expanded=$state(false)
  let report=$state<HTMLDivElement>()
  let pending=$state<Source|null>(null)
  let retry=$state<Outcome[]>([])
  let repositoryCount=$state(0)
  async function prepareRetry(){
    retry=[...failures]
    expanded=true
    input.value=''
    await tick()
    input.focus()
  }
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
  let results=$state<Outcome[]>([])
  const active=$derived(repositories.filter(r=>r.active))
  const inactive=$derived(new Set(repositories.filter(r=>!r.active).map(r=>r.name)))
  const registered=$derived(new Set(active.map(r=>r.name)))
  const failures=$derived(results.filter(r=>r.error && registered.has(r.name)))
  const selected=$derived(list ? chosen : [...registered].filter(n=>!excluded.includes(n)))
  const filtered=$derived<Candidate[]>((list ?? active).filter(r=>r.name.includes(query.trim().toLowerCase())))
  const names=$derived(new Set([...selected,...filtered.map(r=>r.name)]))
  const sources=$derived<Source[]>([
    ...(issues ? ['issues' as const] : []),
    ...(dependencies ? ['sbom' as const] : []),
    ...(alerts ? ['alerts' as const] : [])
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
    if(busy || (!discover && !retry.length && !ready))return
    const retrying=retry.filter(r=>registered.has(r.name))
    if(retry.length && retrying.length!==retry.length){retry=[];return}
    retry=[]
    // This operation alone owns the credential. Never pass it through Inertia.
    let token=input.value
    input.value=''
    controller=new AbortController()
    const {signal}=controller
    signal.addEventListener('abort',()=>{token=''},{once:true})
    busy=true
    failure=''
    total=0
    results=[]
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
          list=[...rows.values()].sort((a,b)=>Number(inactive.has(a.name))-Number(inactive.has(b.name)))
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
      if((!retrying.length && !ready) || signal.aborted)return
      const targets=retrying.length?[...new Set(retrying.map(r=>r.name))]:[...selected]
      const jobs=retrying.length?retrying:targets.flatMap(name=>sources.map(source=>({name,source})))
      const additions=targets.filter(n=>!registered.has(n))
      const saved=additions.length ? await register(additions) : active
      if(signal.aborted)return
      const ids=new Map(saved?.filter(r=>r.active).map(r=>[r.name,r.id]))
      if(targets.some(n=>!ids.has(n))){failure=describe('Could not read or save GitHub history.');return}
      list=null
      repositoryCount=targets.length
      total=jobs.length
      refresh=true
      await tick()
      report?.focus()
      for(const {name,source} of jobs){
          if(signal.aborted)return
          pending=source
          const data=await send('/github/sync',{action:source,value:ids.get(name)!})
          if(typeof data.stop!=='boolean' || (data.error!==null && typeof data.error!=='string'))throw new Error()
          results.push({name,source,error:data.error})
          if(data.stop)return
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
      pending=null
      busy=false
      if(refresh){
        expanded=false
        router.get('/',{},{preserveScroll:true,preserveState:true,preserveUrl:true,replace:true,
          onFinish:()=>{if(report?.isConnected){report.focus();report.scrollIntoView({block:'nearest'})}}})
      }
    }
  }
</script>

<svelte:window onpagehide={cancel}/>
<div class="picker">
  {#if total}
    <div class="results" tabindex="-1" bind:this={report}>
      <small>{tr('Repositories in this run')} · {repositoryCount}</small>
      <GitHubReport {busy} {total} {results}/>
      {#if pending==='sbom'}<p role="status">{tr('Getting dependencies from GitHub…')}</p>{/if}
      {#if !busy && failures.length && !retry.length}
        <button class="secondary" onclick={prepareRetry}>{tr('Retry failed items')} · {failures.length}</button>
      {/if}
    </div>
  {/if}
  {#if failure}<p role="alert">{failure}</p>{/if}
  {#if active.length && !busy && !retry.length}
    <button class="secondary" aria-expanded={expanded} onclick={()=>{input.value='';expanded=!expanded}}>{expanded?'−':'+'} {tr('Sync or add repositories')}</button>
  {/if}
  <div class="options" hidden={active.length>0 && !busy && !expanded}>
  {#if retry.length}
    <p>{tr('Enter a new token to retry these items.')}</p>
    <ul>{#each retry as job}
      <li>{job.name} · {job.source==='sbom'?tr('Dependencies'):job.source==='alerts'?tr('Dependabot alerts'):tr('Open issues')}</li>
    {/each}</ul>
  {:else}
  <fieldset disabled={busy&&!waiting}>
    <legend>{tr('Sync options')}</legend>
    <label><input type="checkbox" bind:checked={issues}/> {tr('Open issues')}</label>
    <label><input type="checkbox" bind:checked={dependencies}/> {tr('Dependencies')}</label>
    <label><input type="checkbox" bind:checked={alerts}/> {tr('Dependabot alerts')}</label>
  </fieldset>
  {#if dependencies}
    <p>{tr('GitHub generates this list from its dependency graph. No file upload is needed. Private repositories require Contents read access.')}</p>
  {/if}
  {#if issues}<small>{tr('Read-only Issues is required.')}</small>{/if}
  {#if alerts}<small>{tr('Enable Dependabot alerts on GitHub and grant read access to Dependabot alerts.')}</small>{/if}
  {#if !sources.length}<small>{tr('Select at least one item to sync.')}</small>{/if}
  {/if}
  {#if !busy || waiting}
    <p>{tr('Enter a token once per sync. It is discarded on completion, cancellation or leaving this panel. Issue titles and results stay on this Mac.')}</p>
    <a href="https://github.com/settings/personal-access-tokens/new" target="_blank" rel="noopener noreferrer">{tr('Create a token on GitHub')} ↗</a>
    <small>{tr('Choose only the repositories you need. Listing requires read-only Metadata.')}
      <a href="https://akitotsukahara.github.io/stacklens/docs/github.html#permissions" target="_blank" rel="noopener noreferrer">{tr('Setup guide')} ↗</a>
    </small>
    {#if waiting}<p>{tr('Select repositories to register and sync within five minutes. Only selected repositories will be read.')}</p>{/if}
    {#if !retry.length && (list || active.length)}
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
              {#if inactive.has(row.name)} · {tr('Disabled')}{/if}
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
    start(!retry.length && (e.submitter?.getAttribute('value')==='list'||!active.length))
  }}>
    <label>{tr('One-time token')}
      <input bind:this={input} type="password" required autocomplete="off" pattern="github_pat_[A-Za-z0-9_]+" maxlength="255" disabled={busy}/>
    </label>
    <div class="heading">
      {#if retry.length}
        <button>{tr('Retry failed items')} · {retry.length}</button>
        <button class="secondary" type="button" onclick={()=>{input.value='';retry=[];expanded=false}}>{tr('Cancel')}</button>
      {:else}
      {#if active.length}<button disabled={!ready}>{tr('Sync selected')} · {selected.length}</button>{/if}
      <button class={{secondary:active.length>0}} value="list">{tr('Fetch list')}</button>
      {/if}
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
  </div>
</div>
<style>
  .options:not([hidden]){display:grid;grid-template-columns:minmax(0,1fr);gap:.5rem}
  .options a{color:#005c56;justify-self:start}
  .options small,.results small{color:#405564}
  .results {scroll-margin-top:6rem}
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
</style>
