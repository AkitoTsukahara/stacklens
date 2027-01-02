<script module lang="ts">
  type History<T> = {attempted:number | null, success:number | null, error:string | null, rows:T[] | null}
  type Package = {registry:string|null,key:string, ecosystem:string, name:string, version:string | null}
  type Alert = {number:number, manifest:string, ecosystem:string, name:string, ids:string[], state:string}
  type Issue = {number:number, title:string, createdAt:number, isNew:boolean}
  export type Repo = {issues:History<Issue>, id:string, name:string, active:boolean, sbom:History<Package>, alerts:History<Alert>}
</script>
<script lang="ts">
  import { tr, describe, language } from './i18n.svelte'
  import { notify } from './Notice.svelte'
  import { router } from '@inertiajs/svelte'
  import RegistryVersions from './RegistryVersions.svelte'
  import GitHubFindings, {hasChecks,  type Review } from './GitHubFindings.svelte'
  import RepositoryPicker from './RepositoryPicker.svelte'
  let { repositories, reviews, registryAllowed, githubMessage, visible }: {registryAllowed:boolean,reviews:Record<string,Review>,visible:boolean, repositories:Repo[] | null, githubMessage:string | null} = $props()
  const ordered = $derived([...(repositories ?? [])].sort((a,b)=>Number(b.active)-Number(a.active)))
  let name = $state('')
  let changing = $state(false)
  let syncing = $state(false)
  let lookingUp = $state(false)
  const busy = $derived(changing || syncing || lookingUp)
  let limits = $state<Record<string,number>>({})
  let target = $state('')
  let confirming = $state('')
  $effect(()=>{ if (!visible) confirming='' })
  function change(action:string,value:string) {
    if (busy) return
    confirming = ''
    changing = true
    target = value
    router.post('/github',{action,value},{
      preserveScroll:true, preserveState:true, preserveUrl:true,
      onSuccess:({props})=>{
        if (props.githubMessage) notify(describe(String(props.githubMessage)),props.githubFailed !== false)
        if (props.githubFailed===false && action==='enable') name=''
      },
      onFinish:()=>{changing=false}
    })
  }
</script>
{#snippet status(h: History<Package> | History<Alert>, hint: string)}
  {#if h.error}
    <p role="alert">{describe(h.error)} {tr('· Attempted')} {new Date((h.attempted ?? 0)*1000).toLocaleString(language.code)}</p>
    {#if ['Feature disabled.', 'Access denied. Check repository permissions and rate limits.', 'Unverified. Repository or feature unavailable, or access is restricted.'].includes(h.error)}
      <p>{hint}</p>
    {/if}
  {/if}
  {#if h.success !== null}
    <small>{tr('Last success ·')} {new Date(h.success*1000).toLocaleString(language.code)} {tr('· Revision unknown')}</small>
  {:else}
    <small>{tr('No successful snapshot')}</small>
  {/if}
{/snippet}
<section>
  <h2 id="github" tabindex="-1">{tr('GitHub · optional')}</h2>
  {#if visible && repositories}
    <fieldset disabled={lookingUp||changing}><RepositoryPicker {repositories} bind:busy={syncing}/></fieldset>
    {#if repositories.some(r=>r.active && r.sbom.rows!==null)}
      {#key repositories}
        <RegistryVersions {repositories} allowed={registryAllowed} disabled={syncing||changing} bind:busy={lookingUp}/>
      {/key}
    {/if}
  {/if}
  <details>
    <summary>{tr('Enter a repository manually')}</summary>
    <form onsubmit={e=>{e.preventDefault();change('enable',name)}}>
      <label>{tr('Repository')} <input required placeholder="owner/repository" bind:value={name} /></label>
      <button disabled={busy}>{tr('Select')}</button>
    </form>
  </details>
  {#if githubMessage && !repositories?.some(r=>r.id===target)}<p role="status">{describe(githubMessage)}</p>{/if}
  {#if !repositories}<p role="alert">{tr('Could not read GitHub history.')}</p>{/if}
  {#each ordered as repo (repo.id)}
    {const fresh = $derived(repo.issues.error ? 0 : repo.issues.rows?.filter(i=>i.isNew).length ?? 0)}
    {const limit = $derived(limits[repo.id] ?? 25)}
    <article>
      <div class="repo-actions">
        <strong>{repo.name}</strong>
        {#if !repo.active}<small>{tr('Disabled')}</small>{/if}
        <details class="management">
          <summary>{tr('Manage')}</summary>
          <div class="controls">
        {#if confirming===repo.id}
          <p>{tr('Remove this repository from the list and stop syncing? GitHub is unchanged. Local history will be available if you add it again.')}</p>
          <button disabled={busy} onclick={()=>confirming=''}>{tr('Cancel')}</button>
          <button class="remove" disabled={busy} onclick={()=>change('remove',repo.id)}>{tr('Confirm removal')}</button>
        {:else}
          {#if repo.active}
            <button disabled={busy} onclick={()=>change('disable',repo.id)}>{tr('Disable')}</button>
          {:else}
            <button disabled={busy} onclick={()=>change('enable',repo.name)}>{tr('Select again')}</button>
          {/if}
          <button class="remove" disabled={busy} onclick={()=>confirming=repo.id}>{tr('Remove from list')}</button>
        {/if}
          </div>
        </details>
      </div>
      {#if githubMessage && target===repo.id}<p role="status">{describe(githubMessage)}</p>{/if}
      {#if repo.active}
        {#if repo.issues.success!==null && !repo.issues.error}
          <small>{tr('Issue sync succeeded')} · {new Date(repo.issues.success*1000).toLocaleString(language.code)}</small>
        {/if}
        {#if !hasChecks(repo)}<small>{tr('Not checked for dependencies')}</small>{/if}
        <div class="review-action"><GitHubFindings {repo} review={reviews[repo.id]} /></div>
      {/if}
      <details class="issues" open={target===repo.id && !!repo.issues.error}>
        <summary>
          {tr('Open issues')} · {repo.issues.rows?.length ?? tr('Not fetched')}
          {#if fresh}<strong>{tr('New')} {fresh}</strong>{/if}
          {#if repo.issues.error}{tr('· Sync failed')}{/if}
        </summary>
        {#if repo.issues.error}
          <p role="alert">{describe(repo.issues.error)}
            {#if repo.issues.rows}{tr('Showing the last successful result.')}{/if}
          </p>
        {/if}
        {#if repo.issues.success !== null}
          {#if !repo.active || repo.issues.error}
          <small>{tr('Last success ·')} {new Date(repo.issues.success*1000).toLocaleString(language.code)}</small>
          {/if}
          <p>{tr('New since the previous successful fetch. Pull requests are excluded.')}</p>
        {/if}
        {#if repo.issues.rows}
          <ul>
            {#each repo.issues.rows.slice(0,limit) as issue}
              <li>
                <a href={'https://github.com/'+repo.name+'/issues/'+issue.number} target="_blank" rel="noreferrer">#{issue.number} <bdi>{issue.title}</bdi></a>
                {#if issue.isNew}<strong>{tr('New')}</strong>{/if}
                <small>{tr('Opened')} · {new Date(issue.createdAt*1000).toLocaleString(language.code)}</small>
              </li>
            {:else}
              <li>{tr('No open issues in this snapshot.')}</li>
            {/each}
          </ul>
          {#if repo.issues.rows.length > limit}
            <button onclick={()=>limits[repo.id]=limit+25}>{tr('Show more issues')}</button>
          {/if}
        {/if}
      </details>
      <details>
        <summary>{tr('Packages detected by GitHub')} {'· ' + (repo.sbom.rows?.length ?? tr('Not fetched'))} {repo.sbom.error ? tr('· Sync failed') : ''}</summary>
        {@render status(repo.sbom,tr('Check Dependency graph on GitHub and Contents read access for private repositories.'))}
        <ul>
          {#each repo.sbom.rows ?? [] as p}
            <li>{p.ecosystem} · {p.name} {p.version ?? tr('Unknown version')} <small>{p.key}</small></li>
          {/each}
        </ul>
      </details>
      <details>
        <summary>{tr('Dependabot alerts')} {'· ' + (repo.alerts.rows?.length ?? tr('Not fetched'))} {repo.alerts.error ? tr('· Sync failed') : ''}</summary>
        {@render status(repo.alerts,tr('Check Dependabot alerts in Settings → Advanced Security and grant the token read access to Dependabot alerts.'))}
        <ul>
          {#each repo.alerts.rows ?? [] as a}
            <li><a href={'https://github.com/'+repo.name+'/security/dependabot/'+a.number} target="_blank" rel="noreferrer">#{a.number} · {describe(a.state)}</a>
              {a.ecosystem} · {a.name} · {a.manifest} · {a.ids.join(', ')}</li>
          {/each}
        </ul>
      </details>
    </article>
  {/each}
</section>
<style>
  .review-action { margin-block:1rem }
  section {overflow-wrap:anywhere}
  fieldset {padding:0;border:0;margin:0;min-width:0}
  small {display:block;color:#526574;margin-top:.5rem}
  .issues strong {display:inline-block;padding:0 .5rem;border-radius:.35rem;background:#d7f4e8;color:#005747}
  .issues ul {list-style:none;padding:0}
  .issues li {padding:.5rem 0;border-top:1px solid #dce4ec}
  .issues a {color:#005c56}
  .repo-actions details.management {margin:0 0 0 auto}
  .controls {display:flex;align-items:center;gap:1rem;flex-wrap:wrap;margin-top:1rem}
  .issues summary {cursor:pointer}
  article {margin-block:1rem}
  .repo-actions { display:flex; align-items:center; flex-wrap:wrap; gap:1rem; margin-block:1rem }
  .repo-actions strong { min-width:0 }
  .repo-actions small { margin:0 }
  .repo-actions p { flex-basis:100%; margin:0 }
  .repo-actions button { background:#edf5f3; color:#005c56 }
  .repo-actions button:hover { background:#daeee8 }
  .repo-actions button.remove { margin-inline-start:auto; color:#972e2b; background:white; border:1px solid #e0b0ae }
  .repo-actions button.remove:hover { background:#fff1f0 }
  @media(max-width:36rem) {
    form button { flex:1 1 10rem }
  }
  form {margin-top:1rem;display:flex;flex-wrap:wrap;gap:1rem;align-items:end}
  form input {box-sizing:border-box;width:100%;display:block;padding:.5rem;margin-top:.5rem;font:inherit}
</style>
