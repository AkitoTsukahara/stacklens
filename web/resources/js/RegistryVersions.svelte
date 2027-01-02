<script lang="ts">
  import {onDestroy} from 'svelte'
  import {tr} from './i18n.svelte'
  import {notify} from './Notice.svelte'
  import type {Repo} from './GitHub.svelte'

  type Item={name:string,registry:string,ecosystem:string,repo:string,versions:Map<string,Set<string>>}
  type Result={latest:string,states:string[]}
  let {repositories,allowed,disabled,busy=$bindable()}:{repositories:Repo[],allowed:boolean,disabled:boolean,busy:boolean}=$props()
  const items=$derived.by(()=>{
    const groups=new Map<string,Item>()
    for(const repo of repositories){
      if(!repo.active || repo.sbom.error)continue
      for(const row of repo.sbom.rows??[]){
        if(!row.registry)continue
        const key=row.registry+'/'+row.name
        const item:Item=groups.get(key)??{name:row.name,registry:row.registry,ecosystem:row.ecosystem,repo:repo.id,versions:new Map()}
        const version=row.version??''
        const locations=item.versions.get(version)??new Set<string>()
        locations.add(repo.name)
        item.versions.set(version,locations)
        groups.set(key,item)
      }
    }
    return groups
  })
  let query=$state('')
  let selected=$state<string[]>([])
  let results=$state<Record<string,Result|null>>({})
  let progress=$state(0)
  let total=$state(0)
  let behindOnly=$state(false)
  let interrupted=$state(false)
  let controller:AbortController|undefined
  const chosen=$derived(selected.filter(key=>items.has(key)))
  const behind=$derived(Object.values(results).filter(r=>r?.states.includes('behind')).length)
  const failed=$derived(Object.values(results).filter(r=>r===null||r.states.includes('unknown')).length)
  const visible=$derived([...items.keys()].filter(key=>
    (!behindOnly||results[key]?.states.includes('behind'))&&key.includes(query.trim().toLowerCase())))
  function stop(){controller?.abort()}
  onDestroy(stop)
  async function lookup(){
    if(!allowed||busy||disabled||!chosen.length)return
    const batch=[...chosen]
    controller=new AbortController()
    const {signal}=controller
    busy=true
    interrupted=false
    behindOnly=false
    query=''
    progress=0
    total=batch.length
    results={}
    let networkErrors=0
    try{
      for(const key of batch){
        if(signal.aborted)break
        const item=items.get(key)
        if(!item)break
        const cookie=document.cookie.split('; ').find(c=>c.startsWith('XSRF-TOKEN='))
        const res=await fetch('/github/versions',{
          method:'POST',mode:'same-origin',redirect:'error',cache:'no-store',signal,
          headers:{'Content-Type':'application/json','X-XSRF-TOKEN':decodeURIComponent(cookie?.slice('XSRF-TOKEN='.length)??'')},
          body:JSON.stringify({repo:item.repo,ecosystem:item.ecosystem,name:item.name,observed:JSON.stringify([...item.versions.keys()])})
        })
        if(res.status===403 || res.status===419){notify(tr('Could not complete this action.'),true,true);break}
        if(!res.ok)break
        const data=await res.json()
        if(signal.aborted||data.error==='disabled')break
        if(!data.error && (typeof data.latest!=='string'||!Array.isArray(data.states)||data.states.length!==item.versions.size))break
        results[key]=data.error?null:data
        progress++
        networkErrors=data.error==='network'?networkErrors+1:0
        if(networkErrors>=3)break
      }
    }catch{
      if(!signal.aborted)notify(tr('Sync interrupted. Check the local connection and try again.'))
    }finally{
      interrupted=progress<total
      busy=false
      controller=undefined
    }
  }
</script>
<svelte:window onpagehide={stop}/>
<details class="versions">
  <summary id="registry-lookup">{tr('Compare package versions')}</summary>
  <p>{tr('Only selected names are sent to the public registries shown below. Exclude private packages. Requests cannot be recalled.')}</p>
  {#if !allowed}
    <a href="#registry-permission">{tr('Allow registry lookups in Settings')}</a>
  {:else if !items.size}
    <p>{tr('Sync an active repository with npm or Composer SBOM entries first.')}</p>
  {:else}
    <p>{tr('Compare with the npm latest tag or the highest stable three-part Packagist release. Results last until you leave this view.')}</p>
    <div class="controls">
      <button disabled={busy||disabled} onclick={()=>{selected=[...items.keys()];query='';behindOnly=false}}>{tr('Select all packages')} · {items.size}</button>
      <button disabled={busy||disabled||!chosen.length} onclick={()=>selected=[]}>{tr('Clear selection')}</button>
      <label>{tr('Filter packages')} <input type="search" bind:value={query}/></label>
    </div>
    {#if total}
      <div role="status">{interrupted?tr('Sync stopped'):tr('Version checks')} · {progress} / {total} · {tr('Behind')} {behind} · {tr('Unverified')} {failed}</div>
      <label><input type="checkbox" bind:checked={behindOnly}/> {tr('Show only older versions')}</label>
    {/if}
    <div class="packages">
      {#each visible as key (key)}
        {const item = $derived(items.get(key)!)}
        {const result = $derived(results[key])}
        <div class="package">
          <label>
            <input type="checkbox" checked={selected.includes(key)} onchange={e=>selected=e.currentTarget.checked?[...selected,key]:selected.filter(k=>k!==key)} disabled={busy||disabled}/>
            <strong>{item.name}</strong>
          </label>
          <small>{item.registry}</small>
          {#each [...item.versions] as [version,repos],i}
            {const state = $derived(result?.states[i])}
            <p>{version||tr('Unknown version')}
              {#if result}
                → {result.latest}
                <b class={{behind:state==='behind'}}>{state==='behind'?tr('Behind'):state==='same'?tr('Same version'):state==='ahead'?tr('Ahead'):tr('Unverified')}</b>
              {:else if result===null} · {tr('Unverified')}{/if}
              <small>{[...repos].join(', ')}</small>
            </p>
          {/each}
        </div>
      {:else}<p>{tr('No matches.')}</p>{/each}
    </div>
    {#if busy}
      <button onclick={stop}>{tr('Cancel')}</button>
    {:else}
      <p>{tr('Selected')} {chosen.length} / {items.size}</p>
      {#if chosen.length}
        <details class="outgoing">
          <summary>{tr('Review names and destinations')}</summary>
          {#each chosen as key}<div>{key}</div>{/each}
        </details>
      {/if}
      <button disabled={disabled||!chosen.length} onclick={lookup}>{tr('Send selected names and check')} · {chosen.length}</button>
    {/if}
  {/if}
</details>
<style>
  .versions {margin-block:1.5rem; padding:1rem; border:1px solid #cbd7df; border-radius:.5rem}
  summary {cursor:pointer; font-weight:650; scroll-margin-top:6rem}
  .versions[open]>summary {margin-bottom:1rem}
  .controls,label {display:flex;flex-wrap:wrap;align-items:center;gap:.5rem}
  .controls {gap:1rem}
  .controls button {background:#edf5f3;color:#005c56}
  input[type=search] {padding:.5rem; font:inherit; border-radius:.5rem; border:1px solid #98a9b5}
  .packages,.outgoing {max-height:24rem;overflow:auto;margin-block:1rem}
  .package {padding:1rem .5rem;border-bottom:1px solid #dce4ec}
  strong {min-width:0}
  p,[role=status] {margin-block:.5rem}
  small {color:#526574;display:block}
  a {color:#005c56}
  b {margin-inline-start:.5rem}
  .behind {color:#963e0a}
</style>
