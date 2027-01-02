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
  import { locationLabel, tr, describe, language } from './i18n.svelte'
  let {groups, packages, context, inspect, incomplete, lockGaps}: {
    groups:Group[], packages:PackageCheck[] | null, context:Context, lockGaps:boolean,
    inspect:(row:number,id:string,button:HTMLButtonElement)=>void, incomplete:()=>void
  } = $props()
  let filter = $state<Risk['severity'] | null>(null)
  let limit = $state(5)
  const active = $derived((packages ?? []).filter(p=>!p.inactive))
  const unchecked = $derived(active.filter(p=>!p.complete).length)
  const missing = $derived([...new Set(active.filter(p=>p.reason==='notSynced'||p.reason==='unavailable').map(p=>p.source))])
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
    <span>{groups.length} {groups.length===1?tr('advisory'):tr('advisories')} {tr('across')} {active.length} {tr('package entries')}</span>
  </div>
  <p>{tr('Active local projects and global environments · One count per package and GHSA')}</p>
  <p class="glossary">{tr('CVSS measures severity. EPSS estimates the chance of exploitation in 30 days. CISA KEV lists vulnerabilities exploited in the wild. Missing data does not mean safe.')}</p>
  {#if !packages}
    <p class="warning">{tr('Package inventory unavailable. Check local database access.')}</p>
  {:else if !active.length}
    <p>{tr('No active package entries.')} <a href="#projects">{tr('Review local projects')}</a> {tr('or scan this Mac.')}</p>
  {:else}
    <div class="levels" role="group" aria-label="{tr('Filter by severity')}">
      {#each levels as level}
        {#if level !== 'None' || groups.some(g=>g.severity==='None')}
          <button aria-label={describe(level)+' '+groups.filter(g=>g.severity===level).length} data-level={describe(level)} aria-pressed={filter===level}
            onclick={()=>{filter=filter===level ? null : level;limit=5}}>
            {describe(level)}<strong>{groups.filter(g=>g.severity===level).length}</strong>
          </button>
        {/if}
      {/each}
    </div>
    {#if unchecked}
      <button class="link" onclick={incomplete}>{unchecked} {tr('unverified or incomplete')} {language.code==='en' ? (unchecked===1?'entry':'entries') : ''}</button>
      {#each missing as source}
        <a href={'#source-'+source}>{tr('Check')} {source} {tr('sync')}</a>
      {/each}
    {/if}
    {#each saved as s}
      <a class="warning" href={'#source-'+s.id}>{s.id} · {s.error ? tr('Sync failed') : tr('Stale feed')}</a>
    {/each}
    {#if filter}<button class="link" onclick={()=>{filter=null;limit=5}}>{tr('Clear severity filter')}</button>{/if}
    {#if !filtered.length}
      <p>{filter ? tr('No matching advisories in this severity.') : tr('No matches in available checks.')}
        {unchecked || lockGaps ? tr(' Coverage is incomplete.') : ''}</p>
    {:else}
      <div class="grid labels" aria-hidden="true">
        <span>{tr('Severity')}</span><span>{tr('Package / advisory')}</span><span>{tr('Observed → upstream fix')}</span><span>{tr('Impact')}</span>
      </div>
      {#each filtered.slice(0,limit) as group (JSON.stringify([group.source,group.name,group.id]))}
        <details>
          <summary>
            <span class="grid">
              <span class="badge" data-level={describe(group.severity)}>{describe(group.severity)}</span>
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
  {#if lockGaps}<p class="warning"><a href="#packages">{tr('Review incomplete project inventory')}</a></p>{/if}
</section>

<style>
  .glossary { color: #526574; font-size: .875rem; }
  section {padding:1.35rem;background:white;border:1px solid #d6dfe7;border-radius:.8rem;margin-bottom:1rem;overflow-wrap:anywhere;font-size:.9rem}
  h2 {font-size:1.12rem;margin:0}
  .heading,.location {display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:.6rem}
  p,small,.heading>span,.labels {color:#526574}
  small {display:block;font-size:.82rem;margin-top:.18rem}
  p {margin:.4rem 0}
  a,button.link {color:#006859;margin-right:.8rem;text-decoration:underline;text-underline-offset:.18em}
  button {font:inherit;cursor:pointer;color:#fff;background:#006859;border:0;padding:.55rem .8rem;border-radius:.45rem}
  button.link {background:none;padding:.5rem 0;font-weight:600}
  .levels {display:grid;grid-template-columns:repeat(auto-fit,minmax(6.8rem,1fr));gap:.55rem;margin:1rem 0 .45rem}
  [data-level]{background:#edf2f6;color:#3b5066;font-weight:650}
  [data-level=Critical]{background:#ffeaed;color:#a01033}
  [data-level=High]{background:#ffecde;color:#973c11}
  [data-level=Medium]{background:#fff4d4;color:#775800}
  [data-level=Low]{background:#e1f5ee;color:#145f50}
  .levels button {text-align:left;padding:.75rem}
  .levels strong {display:block;font-size:1.6rem;margin-top:.3rem;line-height:1}
  button[aria-pressed=true],.levels button:hover {box-shadow:inset 0 0 0 2px currentColor}
  .grid {display:grid;grid-template-columns:1fr 2.4fr 2fr 1.45fr;align-items:center;gap:.6rem}
  .labels {font-size:.8rem;margin:1rem 0 .4rem}
  .badge {padding:.2rem .4rem;border-radius:.3rem;width:fit-content}
  details {border-top:1px solid #dce5eb}
  summary {cursor:pointer;list-style:none;padding:.9rem 0}
  summary::-webkit-details-marker {display:none}
  summary:hover,.location {background:#f4f9fa}
  .impact {color:#006859;font-weight:600}
  .location {padding:.7rem;margin-bottom:.45rem}
  .warning {color:#913909}
  .mobile {display:none}
  @media(max-width:44rem) {
    section {padding:1rem}
    .grid {grid-template-columns:1fr 1.7fr}
    .mobile {display:block}
    .labels {display:none}
    .levels {grid-template-columns:repeat(3,minmax(0,1fr));gap:.3rem}
    .levels button {font-size:.79rem;padding:.55rem .35rem}
  }
</style>
