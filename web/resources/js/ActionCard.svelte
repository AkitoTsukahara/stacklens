<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { Checks, Priority } from './checks'
  import { tr, describe, locationLabel } from './i18n.svelte'
  import AgentPrompt from './AgentPrompt.svelte'
  import { agentPrompt } from './agentPrompt'
  import Icon from './Icon.svelte'

  let { rows, checks, copy, osVersion, details, due, recorded, guidance, single }: {
    rows:Priority[], checks:Checks,
    copy?:{version:string|null}, osVersion?:string|null,
    details:Snippet, due:boolean, recorded:number, guidance:Snippet, single:Snippet
  } = $props()
  const first = $derived(rows[0])
  const pkg = $derived(first.package != null ? checks.packages?.[first.package] : null)
  const global = $derived(pkg?.scope.startsWith('Global · '))
  const names = $derived([...new Set(rows.map(item=> checks.packages?.[item.package!]?.name))])
  const composer = $derived(first.source === 'composer')
  const os = $derived(first.source === 'macos')
  const guide = $derived(composer && copy && checks.composer.find(c=>c.path===first.path)?.guidance)
  const urgent = $derived(rows.some(item=>item.timing==='security'))
  const fixed = $derived(pkg?.risks.find(r=>r.id===first.advisory)?.fixed)
</script>

<div class={["action",{urgent}]}>
  <div class="symbol"><Icon name={pkg ? 'box' : composer ? 'shield' : os ? 'device' : 'clock'} size={22}/></div>
  <div class="content">
    <div class="labels">
      {#if urgent}<span>{tr('Security alert · Review now')}</span>{/if}
      {#if due}<span>{tr('Review due')}</span>{/if}
      {#if recorded && rows.length>1}<small>{tr('Decisions recorded')} · {recorded}/{rows.length}</small>{/if}
    </div>
    <h3>
      {#if composer}
        {tr('Check the Composer update')}
      {:else if pkg}
        {pkg.source === 'npm' ? 'npm' : 'Composer'} · {global ? tr('Check whether this global environment is in use') : tr('Review project dependencies')}
      {:else}
        {first.name} · {os ? tr('Check update availability') : tr('Plan a supported version upgrade')}
      {/if}
    </h3>
    {#if composer}
      <p><strong>Composer {copy?.version ?? tr('Version unknown')}</strong>
        {#if guide} · {guide.source==='brew' ? 'Homebrew' : tr('Manual PHAR')}{/if}
        {#if guide && checks.versions[guide.source]?.length}
          · {tr('Published stable versions ·')} <strong>{checks.versions[guide.source]?.join(', ')}</strong>
        {/if}
      </p>
      {#if checks.composer.length>1}<code>{first.path}</code>{/if}
      <p>{rows.length} {rows.length===1 ? tr('advisory') : tr('advisories')} · {describe(first.kind)}
        {#if first.severity && rows.length===1} · {describe(first.severity)}{/if}
      </p>
    {:else if pkg}
      <code>{locationLabel(pkg.scope)}</code>
      <p>{rows.length} {rows.length===1 ? tr('finding') : tr('findings')} · {describe(first.kind)}</p>
      <p><strong>{names.slice(0,4).join(', ')}{names.length>4 ? ' …' : ''}</strong>
        {#if rows.length===1} {pkg.version} · {tr('Upstream fix')} {fixed ?? tr('unknown')}{/if}
      </p>
      <p>{global ? tr('If you use these tools, check the fixes before updating this environment.') : tr('Check the lockfile and test the fixed versions in this project.')}</p>
    {:else}
      <p>{describe(first.reason)}</p>
      {#if first.path}<code>{first.path}</code>{/if}
    {/if}
    {#if first.reason==='Exploitation confirmed by CISA KEV' || first.reason==='CISA KEV · confirmed use'}<p class="alert">{describe(first.reason)}</p>{/if}
    {#if rows.length===1}{@render single()}{/if}
    {#if guide || rows.length>1}
    <div class="controls">
      {#if guide}{@render guidance()}{/if}
      {#if rows.length>1}
        <details>
          <summary>{pkg ? tr('View affected packages') : tr('View advisories')}</summary>
          {@render details()}
        </details>
      {/if}
    </div>
    {/if}
    {#key rows}
      <AgentPrompt prompt={() => agentPrompt({rows, current:os ? osVersion : copy?.version},checks)} />
    {/key}
  </div>
</div>
<style>
  .action { display:flex; gap:1rem; align-items:flex-start; background:white; border:1px solid var(--line); border-radius:.9rem; padding:1.5rem 1.5rem; margin:1rem 0; box-shadow:0 2px 4px #143f3d04 }
  .content { min-width:0; flex:1; overflow-wrap:anywhere }
  .symbol { background:#e4f1f4; color:#265c71; padding:.5rem; border-radius:.7rem; display:flex }
  .urgent .symbol,.labels span { color:#a43126; background:#fff0ec }
  .labels { display:flex; align-items:center; flex-wrap:wrap; gap:.5rem }
  .labels:not(:empty) { margin-bottom:.5rem }
  .labels span { font-size:.76rem; font-weight:650; border-radius:.35rem; padding:0 .5rem }
  h3 { margin:0; font-size:1.09rem; line-height:1.5 }
  p,code { margin:.5rem 0 0; color:#4b5e68; display:block; font-size:.91rem }
  strong { color:#253f49 }
  code { font-size:.8rem }
  .alert { color:#a43126; font-weight:650 }
  summary { color:var(--accent); cursor:pointer; font-weight:600; font-size:.89rem; width:fit-content }
  .controls { display:flex; flex-wrap:wrap; align-items:baseline; gap:1rem 1.5rem }
  .controls:not(:empty) { margin-top:1rem }
  details[open] { flex-basis:100% }
  @media(max-width:36rem) {
    .action { padding:1rem; gap:.5rem }
    .symbol { display:none }
    h3 { font-size:1rem }
  }
</style>
