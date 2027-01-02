<script module lang="ts">
  import type { Repo } from './GitHub.svelte'
  type Observation = {
    alert:number|null, version:string|null, fixed:string|null, severity:string|null, position:string,
    observed:number, synced:number|null, failed:boolean, stale:boolean
  }
  export type Review = {
    findings:{name:string,ecosystem:string,ids:string[],evidence:Observation[]}[],
    checked:number, unsupported:number, unverified:number, stale:boolean, feedFailed:boolean
  }
  export function hasChecks(repo:Repo){
    return [repo.sbom,repo.alerts].some(s=>s.success!=null || !!s.error || s.rows!=null)
  }
  export function incomplete(repo:Repo, review?:Review){
    return !review || !!repo.sbom.error || !!repo.alerts.error
      || review.unsupported>0 || review.unverified>0 || review.stale || review.feedFailed
  }
</script>
<script lang="ts">
  import { tr, describe, language } from './i18n.svelte'
  let {repo, review}:{repo:Repo, review?:Review}=$props()
  const date=(at:number)=>new Date(at*1000).toLocaleString(language.code)
  let all=$state(false)
</script>
<details class="findings">
  <summary id={'github-review-'+repo.id}>
    {tr('Review findings')}{#if review?.findings.length} · {review.findings.length}{/if}
  </summary>
  {#if !hasChecks(repo)}
    <p>{tr('Dependencies not retrieved. Select Dependencies to check packages.')}</p>
  {:else if !review}
    <p>{tr('GitHub history is incomplete.')}</p>
  {:else}
    {#if repo.sbom.error || repo.alerts.error}
      <p class="warning">{tr('Last sync failed')}
        {#if repo.sbom.error} · {tr('Dependencies')} · {describe(repo.sbom.error)}{/if}
        {#if repo.alerts.error} · {tr('Dependabot alerts')} · {describe(repo.alerts.error)}{/if}
      </p>
    {/if}
    {#if !repo.sbom.rows}<p>{tr('Dependencies not retrieved. Select Dependencies to check packages.')}</p>
    {:else}
      <p>{tr('Checked packages')} {review.checked} · {tr('Unverified')} {review.unverified} · {tr('Outside local coverage')} {review.unsupported}</p>
      <small>{tr('Saved advisories cover npm and Composer packages. Open Dependabot alerts can also cover other ecosystems.')}</small>
      {#if review.unverified || review.feedFailed || review.stale}
        <p>{#if review.stale}{tr('Stale feed')} · {/if}<a href="#sources">{tr('Check advisory data')}</a></p>
      {/if}
    {/if}
    {#if !repo.alerts.rows && !repo.alerts.error}<p>{tr('Dependabot alerts not retrieved.')}</p>{/if}
    {#if review.findings.length}
      <p>{tr('Fixes apply to the indicated advisory and version range. They may differ from the latest release.')}</p>
      {#each review.findings.slice(0,all?undefined:10) as item}
        <div class="finding">
          <strong>{item.ecosystem} · {item.name}</strong>
          <div class="ids">
            {#each item.ids as id}
              <a href={'https://osv.dev/vulnerability/'+encodeURIComponent(id)} target="_blank" rel="noopener noreferrer">{id} ↗</a>
            {/each}
          </div>
          {#each item.evidence as row}
            <div>
              {#if row.alert!==null}
                <a href={'https://github.com/'+repo.name+'/security/dependabot/'+row.alert} target="_blank" rel="noopener noreferrer">{tr('Dependabot alerts')} #{row.alert} ↗</a> · {describe('open')}
              {:else}
                {tr('Dependencies')} · <strong>{row.version ?? tr('Unknown version')}</strong>
                {#if row.severity} · {describe(row.severity)}{/if}
              {/if}
              {#if row.fixed} → {tr('First patched version')} <strong>{row.fixed}</strong>{:else} · {tr('Fix unknown')}{/if}
              <small>{row.position} {tr('· Observed')} {date(row.observed)}
                {#if row.synced!==null} {tr('· Feed synced')} {date(row.synced)}{/if}
                {#if row.failed} {tr('· Last refresh failed, showing previous data')}{/if}
                {#if row.stale} {tr('· Stale feed')}{/if}
              </small>
            </div>
          {/each}
        </div>
      {/each}
      {#if !all && review.findings.length>10}<button onclick={()=>all=true}>{tr('View all results')} · {review.findings.length}</button>{/if}
    {:else if review.checked>0 || repo.alerts.rows}
      <p>{tr('No matches in available checks.')}</p>
    {:else}<p>{tr('Unverified')}</p>{/if}
  {/if}
</details>
<style>
  .findings { margin-block:1rem }
  details.findings > summary { background:#005c56; color:white; cursor:pointer; padding:.5rem 1rem; border-radius:.5rem; width:fit-content; scroll-margin-top:6rem }
  details.findings > summary:hover { background:#004d41 }
  .finding { display:grid; gap:.5rem; grid-template-columns:minmax(0,1fr); margin-block:1rem; padding:1rem; background:#f4f8fa; border-radius:.5rem }
  .ids { display:flex; flex-wrap:wrap; gap:.5rem 1rem }
  a { color:#005c56 }
  small { display:block; color:#526574; margin-top:.5rem }
  .warning { color:#883c09 }
</style>
