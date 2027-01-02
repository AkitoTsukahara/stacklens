<script lang="ts">
  import type { Repo } from './GitHub.svelte'
  import { hasChecks, incomplete, type Review } from './GitHubFindings.svelte'
  import { tr } from './i18n.svelte'
  let {repositories,reviews,jump}:{repositories:Repo[],reviews:Record<string,Review>,jump:(id:string)=>void}=$props()
  const selected=$derived(repositories.filter(r=>r.active))
  const active=$derived(selected.filter(hasChecks))
  const count=(r:Repo)=>reviews[r.id]?.findings.length??0
  const affected=$derived(active.filter(r=>count(r)>0).sort((a,b)=>count(b)-count(a)))
  const gaps=$derived(active.filter(r=>incomplete(r,reviews[r.id])))
</script>
{#if selected.length}
  <section class="github-overview">
    <h2>{tr('GitHub dependency findings')}</h2>
    {#if active.length}
    <div class="totals">
      <span>{tr('Saved findings')} <b>{affected.reduce((n,r)=>n+count(r),0)}</b></span>
      <span>{tr('Repositories with findings')} <b>{affected.length} / {active.length}</b></span>
      {#if gaps.length}<span class="gap">{tr('Incomplete checks')} <b>{gaps.length}</b></span>{/if}
    </div>
    {#if gaps.length}<small>{tr('Open the last saved findings or sync dependencies to check coverage.')}</small>{/if}
    {#each affected.slice(0,5) as repo}
      <div class="row">
        <strong>{repo.name} · {count(repo)}</strong>
        {#if repo.sbom.error || repo.alerts.error}<span class="gap">{tr('Last sync failed')}</span>{/if}
        <button onclick={()=>jump('github-review-'+repo.id)}>{tr('Review findings')}</button>
      </div>
    {/each}
    {:else}
      <small>{tr('No dependency checks yet. Issue tracking works independently.')}</small>
    {/if}
    {#if selected.length>active.length && active.length}
      <small>{tr('Not checked for dependencies')} · {selected.length-active.length}</small>
    {/if}
    <a href="#github">{tr('Review all repositories')} →</a>
  </section>
{/if}
<style>
  section { background:white; padding:1rem; margin-bottom:1.5rem; border-radius:1rem; border:1px solid var(--line); overflow-wrap:anywhere }
  h2 { font-size:1.125rem; margin:0 }
  .totals,.row { display:flex; flex-wrap:wrap; align-items:center; gap:.5rem 1rem; margin-top:1rem }
  .row { border-top:1px solid var(--line); padding-top:1rem }
  .row button { margin-inline-start:auto }
  b { font-size:1.125rem; margin-inline-start:.5rem }
  .gap { color:#853c06 }
  small { display:block; color:#526574; margin-top:.5rem }
  a { display:inline-block; margin-top:1rem; color:#005c56 }
</style>
