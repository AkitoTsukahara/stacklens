<script module lang="ts">
  export type Project = {
    id: string, root: string, active: boolean, subfolders:boolean, searchIncomplete:boolean,
    latest: { tools: {file:string, manager:string, tool:string, requested:string | null, installed:string[], candidates:string[], status:string}[], at: number, head: string | null, headReason: string | null,
      locks: { name: string, digest: string | null, state: string, incomplete: boolean, packages: {name: string, version: string | null, position: string, dev: boolean}[] }[] } | null
  }
</script>
<script lang="ts">
  import { tr, describe, language } from './i18n.svelte'
  import { notify } from './Notice.svelte'
  import { needsFeed } from './checks'
  import FindingsDrawer from './FindingsDrawer.svelte'
  import { tick, type Snippet } from 'svelte'
  import { router } from '@inertiajs/svelte'
  import type {PackageCheck} from './Packages.svelte'
  let { projects, projectError, packages, review }: { projects: Project[] | null, projectError: boolean, packages:PackageCheck[]|null, review:Snippet<[Project,{name:string,position:string}?]> } = $props()
  let search=$state<Record<string,string>>({})
  let limited=$state<Record<string,boolean>>({})
  let limits=$state<Record<string,number>>({})
  const flagged=$derived(new Set((packages??[]).filter(p=>!p.complete||p.hits.length).map(p=>JSON.stringify([p.scope,p.position]))))
  let includeChildren = $state(true)
  let root = $state('')
  let busy = $state(false)
  let editing = $state(false)
  let choosing = $state(false)
  let unavailable = $state(false)
  let input = $state<HTMLInputElement>()

  async function edit() {
    includeChildren = true
    editing = true
    await tick()
    input?.focus()
  }
  async function choose() {
    if (busy || choosing) return
    choosing = true
    unavailable = false
    try {
      const token = document.cookie.split('; ').find(c => c.startsWith('XSRF-TOKEN='))
      const response = await fetch('/projects/pick', {
        method:'POST', mode:'same-origin', redirect:'error',
        headers:{'X-XSRF-TOKEN':decodeURIComponent(token?.slice('XSRF-TOKEN='.length) ?? '')}
      })
      if (response.status===403 || response.status===419) {
        notify(tr('Could not complete this action.'),true,true)
        return
      }
      if (!response.ok) throw new Error()
      const result = await response.json()
      if (result.path === null) return
      if (typeof result.path !== 'string') throw new Error()
      root = result.path
    } catch {
      unavailable = true
    } finally {
      choosing = false
    }
    await edit()
  }
  function change(action: string, value = '') {
    if (busy || choosing) return
    busy = true
    const known=new Set(projects?.filter(p=>p.active).map(p=>p.id))
    router.post('/projects', { action, value }, { preserveScroll: true, preserveUrl:true,
      onSuccess: async page => {
        if (action.startsWith('add-') && !page.props.projectError) {
          const target=(page.props.projects as Project[] | null)?.find(p=>p.active && (p.root===value || !known.has(p.id)))
          await tick()
          if(target)document.getElementById('project-'+target.id)?.focus()
          editing = false
          root = ''
          unavailable = false
        }
      }, onFinish: () => {busy = false} })
  }
</script>
<section>
  <h2 id="projects" tabindex="-1">{tr('Local projects')}</h2>
  <p>{tr('Scan only selected folders. Removing one stops collection and keeps its history.')}</p>
  <div class="tools">
    <button disabled={busy || choosing} onclick={choose}>{choosing ? tr('Selecting folder…') : tr('Add')}</button>
    <button class="manual" disabled={busy || choosing} onclick={()=>edit()}>{tr('Enter path manually')}</button>
    <button disabled={busy || choosing || !projects?.some(p => p.active)} onclick={() => change('scan')}>{tr('Scan projects')}</button>
  </div>
  {#if editing}
    {#if unavailable}<p role="alert">{tr('Could not open the folder picker. Enter the absolute path below.')}</p>{/if}
    <p>{tr('Scan up to eight levels below this folder, or clear the checkbox for this folder only. No data is sent.')}</p>
    <label class="recursive"><input type="checkbox" bind:checked={includeChildren} disabled={busy || choosing}/> {tr('Scan lockfiles in subfolders')}</label>
    <form onsubmit={e => { e.preventDefault(); change(includeChildren?'add-scan':'add-root', root) }}>
      <label>{tr('Project folder')} <input required bind:this={input} bind:value={root} disabled={busy || choosing} placeholder="/absolute/path" /></label>
      <button disabled={busy || choosing}>{tr('Register and scan this folder')}</button>
      <button class="manual" type="button" disabled={busy || choosing} onclick={()=>{editing=false;root='';unavailable=false}}>{tr('Cancel')}</button>
    </form>
  {/if}
  {#if projectError || !projects}<p role="alert">{tr('Check the folder and local database access.')}</p>{/if}
  {#each projects ?? [] as p}
    <article id={'project-'+p.id} tabindex="-1">
      <strong>{p.root}</strong>
      {#if p.active && p.latest}
        {const parsed=$derived(p.latest.locks.filter(lock=>lock.state==='Parsed'))}
        {const gaps=$derived(p.latest.locks.filter(lock=>lock.incomplete || !['Missing','Parsed'].includes(lock.state)))}
        <p class="result">
          {#if parsed.length}
            {tr('Lockfiles read')} {parsed.length} · {tr('Package entries')} {parsed.reduce((n,l)=>n+l.packages.length,0)}
          {:else if !gaps.length && !p.searchIncomplete}
            {tr('No supported lockfiles found in this scope.')}
          {/if}
          {#if gaps.length}<strong>{tr('Incomplete lockfiles')} {gaps.length}</strong>{/if}
        </p>
        {#if parsed.length && packages?.some(pkg=>pkg.scope===p.root && needsFeed(pkg))}
          <a href="#sources">{tr('Sync advisory data to check these packages')} →</a>
        {/if}
      {/if}
      {#if p.active}
        <label class="recursive">
          <input type="checkbox" checked={p.subfolders} disabled={busy || choosing}
            onchange={e=>{
              const include=e.currentTarget.checked
              e.currentTarget.checked=!!p.subfolders
              change(include?'subfolders':'root',p.id)
            }} />
          {tr('Scan lockfiles in subfolders')}
        </label>
        <small>{tr('Changing this scans the project now and saves the scope for future scans. Up to 8 levels. Skips hidden folders, dependencies, build outputs and links.')}</small>
        {#if p.searchIncomplete}
          <p role="alert">{tr('Some subfolders were not checked. Check permissions or add a smaller folder separately.')}</p>
        {/if}
        <div class="project-actions">
          {#if p.latest && packages}
            <FindingsDrawer subject={p.root}>{@render review(p)}</FindingsDrawer>
          {/if}
          <button class="manual" disabled={busy || choosing} onclick={()=>change(p.subfolders?'subfolders':'root',p.id)}>{tr('Scan this folder')}</button>
          <button class="remove" disabled={busy || choosing} onclick={() => change('remove', p.id)}>{tr('Remove')}</button>
        </div>
      {:else}<small>{tr('Inactive · last recorded data')}</small>{/if}
      {#if p.latest}
        <p>{new Date(p.latest.at * 1000).toLocaleString(language.code)} {tr('· Working tree, may include uncommitted changes')}</p>
        <details><summary>{tr('Revision details')}</summary>
          <small>{tr('Revision unverified ·')} {#if p.latest.head}{tr('HEAD for context only ·')} {p.latest.head}{:else}{tr('HEAD unavailable ·')} {describe(p.latest.headReason)}{/if}</small>
        </details>
        {#each p.latest.tools as t}
          <details>
            <summary>{t.file} · {t.tool} {t.requested ?? tr('Unverified')} · {describe(t.status)}</summary>
            <p>{t.manager} {tr('· Installed versions observed in default location ·')} {t.installed.join(', ') || tr('None observed')}</p>
            <small>{tr('Matching candidates ·')} {t.candidates.join(', ') || tr('None observed')} {tr('· Active version unknown')}</small>
          </details>
        {/each}
        {#each [...p.latest.locks].sort((a,b)=>Number(a.state==='Missing')-Number(b.state==='Missing')) as lock}
          <details><summary>{lock.name} · {describe(lock.state)}</summary>
            {#if lock.digest}<code>SHA-256 {lock.digest}</code>{/if}
            {#if lock.state === 'Parsed'}
              {const id=$derived(p.id+'-'+lock.name)}
              {const matches=$derived(lock.packages.filter(pkg=>pkg.name.toLowerCase().includes((search[id]??'').toLowerCase()) && (!limited[id]||flagged.has(JSON.stringify([p.root,lock.name+' · '+pkg.position])))))}
              <label>{tr('Search lockfile packages')}
                <input type="search" bind:value={search[id]} oninput={()=>limits[id]=20}/>
              </label>
              <label><input type="checkbox" bind:checked={limited[id]} onchange={()=>limits[id]=20}/> {tr('Only matches or incomplete checks')}</label>
              <p>{matches.length} / {lock.packages.length} {tr('entries')}</p>
              <ul>
                {#each matches.slice(0,limits[id]??20) as pkg}
                  <li>{pkg.name} · {pkg.version ?? tr('Unverified version or reference')} {pkg.dev ? tr('· Development') : ''}
                    <small>{pkg.position}</small>
                    {#if p.active && packages}
                      <FindingsDrawer subject={pkg.name+' · '+p.root+' · '+lock.name}>
                        {@render review(p,{name:pkg.name,position:lock.name+' · '+pkg.position})}
                      </FindingsDrawer>
                    {/if}
                  </li>
                {:else}<li>{tr('No matching packages.')}</li>{/each}
              </ul>
              {#if matches.length>(limits[id]??20)}
                <button onclick={()=>limits[id]=(limits[id]??20)+20}>{tr('Show next 20')}</button>
              {/if}
            {/if}
          </details>
        {/each}
      {:else}<p>{tr('Not scanned')}</p>{/if}
    </article>
  {/each}
</section>
<style>
  section { overflow-wrap:anywhere }
  .tools { display:flex; gap:1rem; flex-wrap:wrap; margin:1rem 0 }
  .tools button:last-child { margin-left:auto }
  button.manual { background:#edf5f3; color:#006451 }
  button.manual:hover { background:#daeee8 }
  article { margin-block:1rem;scroll-margin-top:6rem }
  .result {font-weight:600;color:#005c56}
  .result strong {display:block;color:#883c09}
  a {color:#006859}
  .recursive { display:flex; align-items:center; gap:.5rem; margin:1rem 0 .5rem }
  .recursive input { margin:0; width:1rem; height:1rem; flex-shrink:0; accent-color:#006859 }
  .project-actions { display:flex; flex-wrap:wrap; align-items:center; gap:1rem; margin-block:1rem }
  .project-actions button.remove { margin-inline-start:auto; background:white; border:1px solid #e0b0ae; color:#972e2b }
  .project-actions button.remove:hover { background:#fff1f0 }
  details label {display:block;margin:1rem 0}
  input[type=search] {display:block;width:100%;padding:.5rem;margin-top:.5rem;font:inherit}
  li {margin-bottom:.5rem}
  li :global(.review-findings) {margin:.5rem 0 0 .5rem}
  @media(max-width:36rem) {
    .tools button,form button { flex:1 1 10rem }
  }
  details { margin:.5rem 0 }
</style>
