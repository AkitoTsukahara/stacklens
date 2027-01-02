<script module lang="ts">
  import type { Risk, Context } from './PackageRisk.svelte'
  import type { PackageCheck } from './Packages.svelte'
  export type Group = {
    name:string, id:string, source:string, severity:Risk['severity'], exploited:boolean,
    environments:number, rows:number[]
  }
  const levels = ['Critical','High','Medium','Low','Unknown','None'] as const
</script>
<script lang="ts">
  import { needsFeed } from './checks'
  import PackageGaps from './PackageGaps.svelte'
  import { locationLabel, tr, describe } from './i18n.svelte'
  let {groups:allGroups, packages, context, inspect, incomplete, lockGaps, scope}: {
    scope:string,
    groups:Group[], packages:PackageCheck[] | null, context:Context, lockGaps:boolean,
    inspect:(row:number,id:string,button:HTMLButtonElement)=>void, incomplete:()=>void
  } = $props()
  let filter = $state<Risk['severity'] | null>(null)
  let limit = $state(5)
  let showGlossary = $state(false)
  const active = $derived((packages ?? []).filter(p=>!p.inactive && (!scope || p.scope===scope)))
  const groups = $derived(!scope ? allGroups : allGroups.map(group=>{
    const rows=group.rows.filter(i=>packages?.[i]?.scope===scope)
    return {...group,rows,environments:1}
  }).filter(group=>group.rows.length))
  const unchecked = $derived(active.filter(p=>!p.complete))
  const missing = $derived([...new Set(active.filter(needsFeed).map(p=>p.source))])
  const awaitingData = $derived(active.length > 0 && active.every(needsFeed))
  const saved = $derived(context.sources.filter(s=>(s.stale || s.error) && !missing.includes(s.id)
    && (active.some(p=>p.source===s.id) || (groups.length && ['epss','kev'].includes(s.id)))))
  const filtered = $derived(filter ? groups.filter(g=>g.severity===filter) : groups)
  function versions(g:Group){
    const pairs=new Set<string>()
    for (const row of g.rows) {
      const p=packages?.[row]
      const fix=p?.risks.find(r=>r.id===g.id)?.fixed
      pairs.add((p?.version ?? tr('Unknown'))+' → '+(fix ?? tr('Unknown')))
    }
    return Array.from(pairs).join(', ')
  }
</script>

<section aria-labelledby="dependencies">
  <div class="heading">
    <h2 id="dependencies" tabindex="-1">{tr('Dependency vulnerabilities')}</h2>
    {#if awaitingData}
      <span class="warning">{tr('Awaiting public data')}</span>
    {:else}
      <span>{groups.length} {groups.length===1?tr('advisory'):tr('advisories')} {tr('across')} {active.length} {tr('package entries')}</span>
    {/if}
  </div>
  <p>{tr('Active local projects and global environments · One count per package and GHSA')}</p>
  {#snippet glossary()}<p class="glossary">{tr('CVSS measures severity. EPSS estimates the chance of exploitation in 30 days. CISA KEV lists vulnerabilities exploited in the wild. Missing data does not mean safe.')}</p>{/snippet}
  {#if !packages}
    <p class="warning">{tr('Package inventory unavailable. Check local database access.')}</p>
  {:else if !active.length}
    <p>{tr('No active package entries.')} <a href="#projects">{tr('Review local projects')}</a> {tr('or scan this Mac.')}</p>
  {:else if awaitingData}
    <PackageGaps rows={unchecked} inspect={incomplete}/>
  {:else}
    <div class="levels" role="group" aria-label="{tr('Filter by severity')}">
      {#each levels as level}
        {#if level !== 'None' || groups.some(g=>g.severity==='None')}
          <button aria-label={describe(level)+' '+groups.filter(g=>g.severity===level).length} data-level={level} aria-pressed={filter===level}
            onclick={()=>{filter=filter===level ? null : level;limit=5}}>
            {describe(level)}<strong>{groups.filter(g=>g.severity===level).length}</strong>
          </button>
        {/if}
      {/each}
    </div>
    {#each saved as s}
      <a class="warning" href={'#source-'+s.id}>{s.id} · {s.error ? tr('Sync failed') : tr('Stale feed')}</a>
    {/each}
    {#if filter}<button class="link" onclick={()=>{filter=null;limit=5}}>{tr('Clear severity filter')}</button>{/if}
    {#if !filtered.length}
      <p>{filter ? tr('No matching advisories in this severity.') : tr('No matches in available checks.')}
        {unchecked.length || lockGaps ? tr(' Coverage is incomplete.') : ''}</p>
    {:else}
      <div class="grid labels" aria-hidden="true">
        <span>{tr('Severity')}</span><span>{tr('Package / advisory')}</span><span>{tr('Observed → upstream fix')}</span><span>{tr('Impact')}</span>
      </div>
      {#each filtered.slice(0,limit) as group (JSON.stringify([group.source,group.name,group.id]))}
        <details>
          <summary>
            <span class="grid">
              <span class="badge" data-level={group.severity}>{describe(group.severity)}</span>
              <span><strong>{group.name}</strong><small>{group.source} · {group.id}</small>
                {#if group.exploited}<small class="warning">{tr('CISA KEV · known exploitation')}</small>{/if}
              </span>
              <span><small class="mobile">{tr('Observed → upstream fix')}</small>{versions(group)}</span>
              <span class="impact">{group.environments} {group.environments===1?tr('environment'):tr('environments')} ▾</span>
            </span>
          </summary>
          {#each group.rows as i}
            {#if packages[i]}
              <div class="location">
                <span>{locationLabel(packages[i].scope)} · {packages[i].version}<small>{packages[i].position}</small></span>
                <button onclick={e=>inspect(i,group.id,e.currentTarget)}>{tr('Inspect finding')}</button>
              </div>
            {/if}
          {/each}
        </details>
      {/each}
      {#if limit < filtered.length}
        <button class="link" onclick={()=>limit+=10}>{tr('Show more advisories (')}{filtered.length-limit} {tr('remaining)')}</button>
      {/if}
    {/if}
  {/if}
  {#if !awaitingData}<PackageGaps rows={unchecked} inspect={incomplete}/>{/if}
  <button class="link glossary" aria-expanded={showGlossary} onclick={()=>showGlossary=!showGlossary}>{tr('How to read severity')}</button>
  {#if showGlossary}{@render glossary()}{/if}
  {#if lockGaps}<p class="warning"><a href="#packages">{tr('Review incomplete project inventory')}</a></p>{/if}
</section>

<style>
  .glossary {margin-top:1rem; color: #526574; font-size: .875rem; }
  section {padding:1.5rem;background:white;border:1px solid #d6dfe7;border-radius:.8rem;margin-bottom:1rem;overflow-wrap:anywhere;font-size:.9rem}
  h2 {font-size:1.12rem;margin:0}
  .heading,.location {display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:.5rem}
  p,small,.heading>span,.labels {color:#526574}
  small {display:block;font-size:.82rem;margin-top:0}
  p {margin:.5rem 0}
  a,button.link {color:#006859;margin-right:1rem;text-decoration:underline;text-underline-offset:.18em}
  button {font:inherit;cursor:pointer;color:#fff;background:#006859;border:0;padding:.5rem 1rem;border-radius:.45rem}
  button.link {background:none;padding:.5rem 0;font-weight:600}
  .levels {display:grid;grid-template-columns:repeat(auto-fit,minmax(min(7rem,100%),1fr));gap:.5rem;margin:1rem 0 .5rem}
  [data-level]{background:#edf2f6;color:#3b5066;font-weight:650}
  [data-level=Critical]{background:#ffeaed;color:#a01033}
  [data-level=High]{background:#ffecde;color:#973c11}
  [data-level=Medium]{background:#fff4d4;color:#775800}
  [data-level=Low]{background:#e1f5ee;color:#145f50}
  .levels button {text-align:left;padding:1rem}
  .levels strong {display:block;font-size:1.6rem;margin-top:.5rem;line-height:1}
  button[aria-pressed=true],.levels button:hover {box-shadow:inset 0 0 0 2px currentColor}
  .grid {display:grid;grid-template-columns:7rem minmax(0,2fr) minmax(0,1.5fr) minmax(8rem,1fr);align-items:center;gap:1rem}
  .labels {font-size:.8rem;margin:1rem 0 .5rem}
  .badge {padding:0 .5rem;border-radius:.3rem;width:fit-content}
  details {border-top:1px solid #dce5eb}
  summary {cursor:pointer;list-style:none;padding:1rem 0}
  summary::-webkit-details-marker {display:none}
  summary:hover,.location {background:#f4f9fa}
  .impact {color:#006859;font-weight:600}
  .location {padding:.5rem;margin-bottom:.5rem}
  .warning {color:#913909}
  .mobile {display:none}
  section {container-type:inline-size}
  @media(max-width:54rem) {section {padding:1rem}}
  @container (max-width:42rem) {
    .grid {grid-template-columns:auto minmax(0,1fr) auto;gap:.5rem}
    .grid>span:nth-child(2){grid-column:2/-1}
    .grid>span:nth-child(3){grid-column:1/3}
    .levels:lang(ja) {grid-template-columns:repeat(auto-fit,minmax(min(3.5rem,100%),1fr))}
    .levels:lang(ja) button {padding:.5rem 0}
    .mobile {display:block}
    .labels {display:none}
    .levels {grid-template-columns:repeat(auto-fit,minmax(min(4.5rem,100%),1fr));margin:.5rem 0}
    .levels strong {display:inline; margin-left:.5rem; font-size:1rem}
    .levels button {min-height:2.5rem;text-align:center}
    .heading+p {margin:.5rem 0}
    summary {padding:.5rem 0}
    .levels button {font-size:.79rem;padding:.5rem}
  }
</style>
