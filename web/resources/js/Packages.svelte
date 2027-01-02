<script module lang="ts">
  const reasons = {
    notSynced: 'Not synced. Sync the public feed to check this package.',
    unavailable: 'No usable feed. Review the sync error and retry.',
    version: 'Version unverified. Rescan and check for an alias, local reference or unsupported version.',
    identity: 'Package identity unverified. Check the package name and ecosystem.',
    ranges: 'Some advisory ranges could not be evaluated. Review the upstream advisories.',
  }
  export type PackageCheck = {
    scope: string, position: string, name: string, version: string | null,
    source: string, observed: number, inactive: boolean, revision: string | null,
    scan:string, risks: Risk[], generation: string | null,
    complete: boolean, hits: string[], unverified: string[], reason: keyof typeof reasons | null
  }
</script>
<script lang="ts">
  import { locationLabel, revisionLabel, tr, describe, language } from './i18n.svelte'
  import { needsFeed } from './checks'
  import PackageGaps from './PackageGaps.svelte'
  import type { Checks } from './checks'
  import { tick, type Snippet } from 'svelte'
  import type { Project } from './Projects.svelte'
  import PackageRisk, {type Risk} from './PackageRisk.svelte'
  let { packages, projects, context, inspect, inline, single=false }: {
    inspect?:(p:PackageCheck,id:string,button:HTMLButtonElement)=>void
    inline?:Snippet<[PackageCheck,Risk,Checks,boolean]>
    single?:boolean, context: Checks, projects: Project[] | null, packages: PackageCheck[] | null
  } = $props()
  let filter = $state('')
  let mode = $state<'all'|'matches'|'incomplete'>('matches')
  let history = $state(false)
  const hasHistory = $derived(projects?.some(p => !p.active && p.latest) || packages?.some(p => p.inactive))
  const gaps = $derived((projects ?? []).filter(p => history || p.active)
    .flatMap(p => (p.latest?.locks ?? []).filter(lock => lock.incomplete).map(lock => ({p,lock}))))
  const scoped = $derived((packages ?? []).filter(p => history || !p.inactive))
  const query = $derived(filter.trim().toLowerCase())
  const found = $derived(scoped.filter(p =>
    [p.name,p.version,p.scope,p.position,...p.hits,...(p.risks ?? []).flatMap(r => r.evidence.map(e => e.cve)),...(p.unverified ?? [])].join(' ').toLowerCase().includes(query)))
  const matches = $derived(found.filter(p => p.hits.length))
  const incomplete = $derived(found.filter(p => !p.complete))
  const visible = $derived(single || mode === 'all' ? found : mode === 'incomplete' ? incomplete : matches)
  const feeds = $derived(new Map(context.sources.map(s => [s.id,s])))
  const size = 200
  let offset = $state(0)
  const start = $derived(Math.min(offset, Math.max(0, Math.floor((visible.length-1)/size)*size)))
  let results = $state<HTMLDivElement>()
  export function showAll(name='') {
    history=false
    filter=name
    mode='all'
    offset=0
  }
  export async function showIncomplete() {
    history=false
    filter=''
    mode='incomplete'
    offset=0
    await tick()
    const heading=document.getElementById('packages')
    heading?.focus({preventScroll:true})
    heading?.scrollIntoView()
  }
  async function move(step: number) {
    offset = start + step*size
    await tick()
    results?.focus({preventScroll:true})
    results?.scrollIntoView()
  }
</script>
{#snippet advisory(id: string)}
  {#if /^GHSA-[a-z0-9]{4}-[a-z0-9]{4}-[a-z0-9]{4}$/i.test(id)}
    <a href={'https://osv.dev/vulnerability/'+id} target="_blank" rel="noreferrer">{id}</a>
  {:else}{id || tr('Unknown advisory')} {tr('· Link unavailable')}{/if}
{/snippet}
<section class={{embedded:!!inline}}>
  {#if !inline}<h2 id="packages" tabindex="-1">{tr('Package checks')}</h2>{/if}
  {#if !inline}<p>{tr('GitHub advisories in saved OSV feeds · npm SemVer and stable Composer versions')}</p>{/if}
  {#if !inline}<p>{tr('Global environments and')} {history ? tr('all projects including inactive history') : tr('active projects')}</p>{/if}
  {#if hasHistory}
    <label><input type="checkbox" bind:checked={history} onchange={() => offset=0} /> {tr('Include inactive projects')}</label>
  {/if}
  {#if !projects}<p role="alert">{tr('Project coverage unavailable.')}</p>{/if}
  {#each projects ?? [] as p}
    {#if p.searchIncomplete && (history || p.active)}
      <p class="reason">{#if inline}{p.root}{:else}<a href={'#project-'+p.id}>{p.root}</a>{/if} · {tr('Some subfolders were not checked. Check permissions or add a smaller folder separately.')}</p>
    {/if}
  {/each}
  {#if gaps.length}
    <div class="reason">
      <p>{tr('Incomplete inventory · These files could not be checked, regardless of your search.')}</p>
      {#each gaps as {p,lock}}
        <p>{#if inline}{lock.name}{:else}<a href={'#project-'+p.id}>{p.root} · {lock.name}</a>{/if} · {describe(lock.state)}{p.active ? '' : tr(' · Inactive')}</p>
      {/each}
    </div>
  {/if}
  {#if !packages}<p role="alert">{tr('Cannot read package inventory.')}</p>
  {:else if !scoped.length}<p>{tr('No recorded packages in this scope.')}</p>
  {:else}
    {#if !single}
      <label>{tr('Filter packages')} <input type="search" bind:value={filter} oninput={() => offset=0} /></label>
      <fieldset>
        <legend>{tr('Results for this filter')}</legend>
        <label><input type="radio" bind:group={mode} value="matches" onchange={() => offset=0} /> {tr('Advisory matches (')}{matches.length})</label>
        <label><input type="radio" bind:group={mode} value="incomplete" onchange={() => offset=0} /> {tr('Unverified or incomplete (')}{incomplete.length})</label>
        <label><input type="radio" bind:group={mode} value="all" onchange={() => offset=0} /> {tr('Show all packages (')}{found.length})</label>
      </fieldset>
    {/if}
    <div bind:this={results} role="status" tabindex="-1">
      {#if !found.length}
        <p>{tr('No packages match this search. Try another name, version or location.')}</p>
      {:else}
        <PackageGaps rows={incomplete}/>
        {#if !visible.length && !found.every(needsFeed)}
          <p>{mode === 'matches' ? tr('No advisory matches in the available checks.') : tr('No incomplete checks.')}</p>
        {/if}
        {#if !inline && visible.length < found.length}
          <p class="hidden-count">{found.length - visible.length} {tr('hidden by the selected view.')}
            <button type="button" onclick={() => {mode = 'all'; offset=0}}>{tr('Show all results')}</button>
          </p>
        {/if}
        {#if visible.length && (!inline || visible.length > size)}<p>{tr('Showing')} {start+1}–{Math.min(start+size,visible.length)} {tr('of')} {visible.length}</p>{/if}
      {/if}
    </div>
    {#if visible.length > size}
      <button disabled={!start} onclick={() => move(-1)}>{tr('Previous page')}</button>
      <button disabled={start+size >= visible.length} onclick={() => move(1)}>{tr('Next page')}</button>
    {/if}
    <ul>
      {#each visible.slice(start,start+size) as p}
        <li><strong>{p.name} {p.version ?? tr('· Unknown version')}</strong>
          {#each p.risks ?? [] as risk}
            <div class="finding">
              {@render advisory(risk.id)}
              <PackageRisk {risk} {context} />
              {#if !p.inactive}
                {#if inline}
                  {@render inline(p,risk,context,true)}
                {:else if inspect}
                  <button onclick={e=>inspect?.(p,risk.id,e.currentTarget)}>{tr('Review decision')}</button>
                {/if}
              {/if}
            </div>
          {:else}
            {#each p.hits as id}{@render advisory(id)} {/each}
          {/each}
          {#if p.unverified?.length}
            <p>{tr('Unverified ranges ·')} {#each p.unverified as id}{@render advisory(id)} {/each}</p>
          {/if}
          {#if p.reason}<p class="reason">{describe(reasons[p.reason])}</p>
          {:else if !p.hits.length} {tr('· No match in saved ranges')}{/if}
          <p>{locationLabel(p.scope)} {p.inactive ? tr('· Inactive') : ''} · {p.position}</p>
          <small>{new Date(p.observed*1000).toLocaleString(language.code)} · {revisionLabel(p.revision)} · <a href={'#source-'+p.source}>{p.source} {tr('source and last sync')}</a>{feeds.get(p.source)?.stale ? tr(' · Stale feed') : ''}{feeds.get(p.source)?.error ? tr(' · Last sync failed') : ''}</small>
        </li>
      {/each}
    </ul>
  {/if}
  {#if inline}<small>{tr('GitHub advisories in saved OSV feeds · npm SemVer and stable Composer versions')}</small>{/if}
</section>
<style>
  section {overflow-wrap:anywhere}
  :global(dialog.findings) section.embedded { padding:0; border:0; margin:0 }
  .embedded ul { list-style:none; padding:0 }
  .embedded li { background:#f4f8fa; padding:1rem; border-radius:.5rem }
  .embedded a { color:#005c56 }
  .embedded .finding { border:0; padding:0 }
  .embedded .finding + .finding { border-top:1px solid #d6dfe7; margin-top:1rem; padding-top:1rem }
  .embedded fieldset { min-width:0 }
  .embedded fieldset label { max-width:100%; overflow-wrap:anywhere }
  label:has(input[type=search]) { display:block; margin-top:1rem }
  .hidden-count { display:flex; align-items:center; gap:.5rem; flex-wrap:wrap }
  fieldset label { display:flex; gap:.5rem; align-items:center; flex:none; overflow-wrap:normal }
  fieldset {border:none;padding:0;margin:1rem 0 .5rem;display:flex;flex-wrap:wrap;gap:.5rem 1rem}
  legend {color:#526574;font-size:.85rem;margin-bottom:.5rem}
  input[type=radio] { flex:none }
  [role=status] { margin-bottom:1rem }
  button + button { margin-inline-start:.5rem }
  .finding {border-left:3px solid #cfdee5;padding-left:1rem;margin-top:.5rem}
  .reason {color:#913909}
  li {margin-block:1rem}
</style>
