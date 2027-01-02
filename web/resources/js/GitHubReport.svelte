<script module lang="ts">
  export type Source = 'issues' | 'sbom' | 'alerts'
  export type Outcome = {name:string, source:Source, error:string|null}
</script>
<script lang="ts">
  import { tr, describe } from './i18n.svelte'
  let { busy, total, results }: {busy:boolean, total:number, results:Outcome[]} = $props()
  const failures=$derived(results.filter(r=>r.error).length)
  const reports=$derived.by(()=>{
    const groups=new Map<Source,{success:number,errors:Map<string,string[]>}>()
    for(const {name,source,error} of results){
      const report=groups.get(source) ?? {success:0,errors:new Map<string,string[]>()}
      if(error){
        const names=report.errors.get(error) ?? []
        names.push(name)
        report.errors.set(error,names)
      }else report.success++
      groups.set(source,report)
    }
    return groups
  })

  function reason(source:Source,error:string){
    if(source==='alerts' && error==='Feature disabled.')return tr('Dependabot alerts are disabled on GitHub. Check Settings → Advanced Security.')
    if(source==='sbom'){
      if(error==='Unverified. Repository or feature unavailable, or access is restricted.')return tr('GitHub did not return an SBOM. Check Dependency graph, repository access and Contents read permission.')
      if(error==='Invalid repository, request or response.')return tr('StackLens could not read the SBOM response. The last successful result is retained.')
    }
    return describe(error)
  }
</script>
<div class="report">
  <p role="status">
    {#if busy || results.length<total}
      {busy?tr('Sync progress'):tr('Sync stopped')} · {results.length} / {total}
    {:else if !failures}
      {tr('Sync finished')} · {results.length} / {total}
    {:else}
      {tr('Succeeded')} {results.length-failures} / {total} · {tr('Sync failed')} {failures}
    {/if}
  </p>
  {#each reports as [source,report] (source)}
    <div class="source">
      <strong>{source==='issues'?tr('Open issues'):source==='sbom'?tr('Dependencies (SBOM)'):tr('Dependabot alerts')}</strong>
      <span>{tr('Succeeded')} {report.success}</span>
      {#each report.errors as [error,names] (error)}
        <details>
          <summary>{tr('Sync failed')} {names.length} · {reason(source,error)}</summary>
          <ul>{#each names as name}<li>{name}</li>{/each}</ul>
        </details>
      {/each}
    </div>
  {/each}
  {#if !busy && failures && reports.has('issues') && !reports.get('issues')?.errors.size && reports.size>1}
    <small>{tr('To retry dependencies only, clear Open issues before syncing. You can also exclude alerts.')}</small>
  {/if}
</div>
<style>
  .report { display:grid; gap:1rem; padding:1rem; background:#f4f8fa; border-radius:.5rem }
  p { margin:0; font-weight:bold }
  span { color:#005c56; display:inline-block; margin-inline-start:1rem }
  details { margin-top:.5rem }
  summary { color:#863506; cursor:pointer }
  ul { margin:.5rem 0 0; padding-inline-start:1rem; max-height:12rem; overflow:auto }
</style>
