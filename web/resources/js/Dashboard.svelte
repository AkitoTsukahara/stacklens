<script lang="ts">
  import { locationLabel, tr, describe, language, switchLanguage } from './i18n.svelte'
  $effect(() => {
    document.documentElement.lang = language.code
    document.title = 'StackLens · ' + tr('Dashboard')
  })
  import Icon from './Icon.svelte'
  import { needsFeed, reviewGroups, type Checks, type Priority } from './checks'
  import Backups from './Backups.svelte'
  import Cooldown from './Cooldown.svelte'
  import Notice from './Notice.svelte'
  import Hold from './Hold.svelte'
  import Setup from './Setup.svelte'
  import CheckSummary from './CheckSummary.svelte'
  import { onMount, tick, setContext } from 'svelte'
  import DependencyOverview from './DependencyOverview.svelte'
  import PackageRisk, {type Risk} from './PackageRisk.svelte'
  import PackageGaps from './PackageGaps.svelte'
  import Packages, {type PackageCheck} from './Packages.svelte'
  import RegistryPermission from './RegistryPermission.svelte'
  import GitHubOverview from './GitHubOverview.svelte'
  import GitHub, {type Repo} from './GitHub.svelte'
  import ImpactView from './Impact.svelte'
  import Projects, { type Project } from './Projects.svelte'
  import Rechecks from './Rechecks.svelte'
  import Decision, { labels, type Entry, type PackageEntry, type Draft } from './Decision.svelte'
  import { syncSource } from './publicSync'
  import { router } from '@inertiajs/svelte'

  type Copy = {
    name: string
    origin: string
    version: string | null
    path: string
    aliases: string[]
    preferred: boolean
    evidence: string
  }
  type Comparison =
    | { state: 'unreadable' }
    | { state: 'first' | 'invalid', scans: { id: string, at: number }[] }
    | {
        state: 'compared'
        scans: { id: string, at: number }[]
        before: string
        after: string
        changes: {
          name: string
          kind: 'Added' | 'Removed' | 'Updated'
          origin: string
          previous: { version: string, path: string } | null
          version: string | null
          path: string
        }[]
        warnings: { message: string, paths: string[] }[]
      }
  type Inventory = { copies: Copy[], gaps: { path: string, reason: string }[] }
  import Navigation from './Navigation.svelte'
  import AgentPrompt from './AgentPrompt.svelte'
  import { agentPrompt } from './agentPrompt'
  import ActionCard from './ActionCard.svelte'
  type Props = {
    backups: {packaged:boolean, ids:string[]} | null
    repositories: Repo[] | null
    githubMessage: string | null
    projects: Project[] | null
    projectError: boolean
    checks: Checks | null
    syncFailed: boolean
    groups: { title: string, inventory: Inventory }[]
    comparison: Comparison | null
    status: 'empty' | 'observed' | 'unsupported' | 'failed' | 'invalid' | 'unreadable'
    saveFailed: boolean
    attemptedAt: number | null
    observedAt: number | null
    version: string | null
    build: string | null
    composer: Inventory | null
  }
  let { backups, repositories, githubMessage, projects, projectError, status, checks, syncFailed, saveFailed, attemptedAt, observedAt, version, build, composer, comparison, groups }: Props = $props()
  let filter = $state('')
  const query = $derived(filter.trim().toLowerCase())
  const visibleGroups = $derived(groups.map(group => ({
    ...group,
    matches: group.inventory.copies.filter(c =>
      [c.name, c.version, c.origin, c.path].join(' ').toLowerCase().includes(query)),
  })))
  let scanning = $state(false)
  const formatTime = (seconds: number) => new Date(seconds * 1000).toLocaleString(language.code)

  let syncing = $state<string | null>(null)
  let batch = $state<{total:number, completed:number, failed:string[], stop:boolean} | null>(null)
  let setupFailed = $state(false)
  let interrupted = $state(false)
  const feeds = $derived(new Map(checks?.sources.map(s => [s.id, s])))
  const copyChecks = $derived(new Map(checks?.composer.map(c => [c.path, c])))

  const checkedCopies = $derived(composer?.copies.map(copy => ({copy, check: copyChecks.get(copy.path)})) ?? [])

  // Scan IDs are opaque here. The server supplies newest first, even after a clock change.
  const scans = $derived(comparison && comparison.state !== 'unreadable' ? comparison.scans : [])
  let before = $derived(comparison?.state === 'compared' ? comparison.before : scans[1]?.id)
  let after = $derived(comparison?.state === 'compared' ? comparison.after : scans[0]?.id)
  const boundary = $derived(scans.findIndex(s => s.id === before))
  function selectFrom(value: string) {
    before = value
    if (scans.findIndex(s => s.id === after) >= boundary) after = scans[0].id
  }

  const latestProject = $derived(projects?.reduce<number | null>((latest,p) =>
    p.active && p.latest && (latest === null || latest < p.latest.at) ? p.latest.at : latest, null) ?? null)

  const pending = new Map<string, {status:Draft['status']|'', reason:string,review:string}>()
  setContext('decisionDrafts',pending)
  let scope=$state('')
  const environments=$derived([...new Set(checks?.packages?.filter(p=>!p.inactive).map(p=>p.scope))])
  $effect(()=>{if (scope && !environments.includes(scope)) scope=''})
  const scopedPackages=$derived(checks?.packages?.filter(p=>!scope || p.scope===scope)??null)
  const scopedImpact=$derived.by(()=>{
    if (!scope || !checks) return checks?.impact
    const products=checks.impact.products.map(p=>({...p,
      groups:p.groups.map(g=>({...g,evidence:g.evidence.filter(e=>e.scope===scope)})).filter(g=>g.evidence.length),
      other:p.other.filter(e=>e.scope===scope)
    })).filter(p=>p.groups.length||p.other.length)
    return {...checks.impact,products}
  })
  let packageList = $state<Packages>()
  const lockGaps = $derived(!projects || projects.some(p=>p.active && (p.searchIncomplete || p.latest?.locks.some(l=>l.incomplete))))
  const unchecked = $derived(checks?.packages?.filter(p => !p.inactive && !p.complete) ?? [])
  const incompletePackages = $derived(!checks?.packages || unchecked.length > 0)
  const held = $derived(checks?.priorities.filter(i=>i.hold) ?? [])
  const actions = $derived(checks ? reviewGroups(checks) : [])
  const showReview = $derived(checks && (attemptedAt !== null || latestProject !== null || checks.priorities.length > 0 || !!checks.deferred?.length))
  function position(p:PackageCheck | PackageEntry){
    return JSON.stringify([p.source,p.name,p.scope,p.position])
  }
  function observation(p:PackageCheck){
    return JSON.stringify([position(p),p.version,p.scan,p.generation])
  }
  function latestPackage(p:PackageCheck,id:string) {
    return checks?.packageDecisions?.find(e=>e.advisory===id && position(e)===position(p))
  }
  let selected = $state.raw<{key:string, advisory:string, button:HTMLButtonElement, origin:string} | null>(null)
  const chosen = $derived(selected ? checks?.packages?.find(p=>!p.inactive && observation(p)===selected?.key) : null)
  const finding = $derived(chosen?.risks.find(r=>r.id===selected?.advisory))
  async function inspect(row:number,advisory:string,button:HTMLButtonElement) {
    const p=checks?.packages?.[row]
    if (!p) return
    await inspectPackage(p,advisory,button)
  }
  async function inspectPackage(p:PackageCheck,advisory:string,button:HTMLButtonElement) {
    selected={key:observation(p),advisory,button,origin:location.href}
    await tick()
    jump('dependency-detail')
  }
  async function backToList(){
    if (location.hash==='#dependency-detail' && selected) {
      window.history.back()
      return
    }
    await restoreList()
  }
  async function restoreList(){
    const button=selected?.button
    await tick()
    if (!button?.isConnected) return reveal('dependencies')
    activate(button)
    await tick()
    const details=button.closest('details')
    if(details) details.open=true
    button.focus({preventScroll:true})
    button.scrollIntoView({block:'center'})
  }
  const missingSources = $derived.by(() => {
    const relevant = new Set<string>(checks?.runtimes.map(r => r.source))
    if (observedAt !== null) relevant.add('macos')
    if (checkedCopies.length) relevant.add('composer')
    for (const {check} of checkedCopies) {
      if (check?.guidance) relevant.add(check.guidance.source)
    }
    // Missing feeds have a direct link alongside their affected package counts.
    for (const p of checks?.packages ?? []) if (!p.inactive && !needsFeed(p)) relevant.add(p.source)
    if (checks?.overview?.length || checkedCopies.some(c => c.check?.findings.length)) {
      relevant.add('kev')
      relevant.add('epss')
    }
    return checks?.sources.filter(s => relevant.has(s.id) &&
      (s.syncedAt === null || s.stale || s.error)) ?? []
  })
  const gaps = $derived([
    ...(lockGaps || incompletePackages ? [['packages','Package coverage']] : []),
    ...((status !== 'observed' && status !== 'empty' || checks?.os?.incomplete) ? [['os','macOS release']] : []),
    ...(composer?.gaps.length || checkedCopies.some(c => !c.check || (!c.check.findings.length && c.check.status !== 'Checked · no matches'))
      ? [['composer','Composer checks']] : []),
    ...(checks?.runtimes.some(r => r.status === 'Unknown') ? [['runtimes','Runtime support']] : []),
    ...(groups.some(g => g.inventory.gaps.length) ? [['inventory','Inventory gaps']] : []),
  ])

  function detailFor(item: Checks['priorities'][number]) {
    if (item.source === 'macos') return checks?.os && observedAt !== null ? 'os' : null
    if (item.source === 'composer') {
      const index = checkedCopies.findIndex(({copy}) => copy.path === item.path)
      const finding = checkedCopies[index]?.check?.findings.findIndex(f => f.id === item.advisory) ?? -1
      return finding < 0 ? null : `finding-${index}-${finding}`
    }
    const runtime = checks?.runtimes.findIndex(r => r.source === item.source && r.path === item.path) ?? -1
    return runtime < 0 ? null : 'runtime-' + runtime
  }

  const newIssues = $derived((repositories ?? []).reduce((count,repo) =>
    count + (repo.active && !repo.issues.error ? repo.issues.rows?.filter(issue=>issue.isNew).length ?? 0 : 0), 0))

  let panel = $state('top')
  let limit = $state(5)
  const sections = $derived.by(() => {
    const ids = new Set(['top','os','composer','projects','github','settings'])
    if (checks) {
      ids.add('dependencies')
      ids.add('impact')
      ids.add('packages')
      ids.add('sources')
      if (checks.runtimes.length) ids.add('runtimes')
      if (checks.rechecks?.length) ids.add('rechecks')
      if (checks.packageDecisions?.length) ids.add('package-history')
      if (checks.decisions?.length) ids.add('decisions')
    }
    if (groups.length) ids.add('inventory')
    if (comparison) {
      ids.add('changes')
      if (comparison.state !== 'unreadable') ids.add('export')
    }
    return ids
  })

  $effect(() => {
    if (panel === 'dependency-detail' && chosen && finding) return
    if (!sections.has(panel)) panel = 'top'
  })

  function activate(target: HTMLElement) {
    const view = target.closest<HTMLElement>('[data-panel]')?.dataset.panel
    if (view) panel = view
    else if (target.id === 'top') panel = 'top'
  }

  async function reveal(id: string) {
    const target = document.getElementById(id)
    if (!target) return
    // A rejected edit can reveal a recovered draft outside the active dialog.
    const dialog = document.querySelector<HTMLDialogElement>('dialog[open]')
    if (dialog && !dialog.contains(target)) dialog.close()
    activate(target)
    await tick()
    const details = target.closest('details')
    if (details) details.open = true
    if (!target.hasAttribute('tabindex') && !target.matches('a,button,summary')) target.tabIndex = -1
    target.focus({preventScroll: true})
    const scopeFilter = ['dependencies','packages','impact'].includes(id) && document.querySelector('.scope')
    if (scopeFilter) scopeFilter.scrollIntoView()
    else target.scrollIntoView()
  }

  let reviewTarget = $state.raw<{ id: string, button: HTMLButtonElement, snapshot: Checks | null } | null>(null)
  async function review(id: string, button: HTMLButtonElement) {
    reviewTarget = { id, button, snapshot: checks }
    await tick()
    reveal(id)
  }
  async function returnToReview() {
    const button = reviewTarget?.button
    reviewTarget = null
    await tick()
    if (!button?.isConnected) return reveal('review')
    activate(button)
    await tick()
    const details = button.closest('details')
    if (details) details.open = true
    button.focus({preventScroll:true})
    button.scrollIntoView({block:'center'})
  }

  let drafts = $state<{draft: Draft, message: string}[]>([])
  async function recover(draft: Draft, message: string) {
    drafts = [{draft, message}, ...drafts]
    await tick()
    reveal('unsaved')
  }


  function fromHash() {
    if(panel==='dependency-detail' && selected && location.href===selected.origin) {
      void restoreList()
      return
    }
    const id = location.hash.slice(1) || 'top'
    reveal(document.getElementById(id) ? id : 'top')
  }

  function jump(id: string) {
    if (location.hash === '#' + id) reveal(id)
    else location.hash = id
  }

  function protectDraft(e:BeforeUnloadEvent) {
    if (pending.size || drafts.length || document.querySelector('form.has-note')) e.preventDefault()
  }
  onMount(() => {
    window.addEventListener('beforeunload',protectDraft)
    window.addEventListener('hashchange', fromHash)
    // Inertia restores the saved scroll position on its first frame.
    let frame = 0
    if (location.hash) frame = requestAnimationFrame(() => { frame = requestAnimationFrame(fromHash) })
    return () => {
      window.removeEventListener('beforeunload',protectDraft)
      cancelAnimationFrame(frame)
      window.removeEventListener('hashchange', fromHash)
    }
  })

  async function showIncomplete() {
    panel = 'packages'
    jump('packages')
    await tick()
    packageList?.showIncomplete()
  }

  function decision(item: Priority) {
    if (!item.advisory) return
    const pkg = item.package != null && checks?.packages?.[item.package]
    return pkg ? latestPackage(pkg,item.advisory) :
      checks?.decisions?.find(d => d.path === item.path && d.advisory === item.advisory)
  }

  async function sync(id?: string, retry?:string[]) {
    if (syncing || scanning || !checks) return
    const ids = id ? [id] : retry ?? checks.sources.map(s => s.id)
    if (!ids.length) return
    batch = id ? null : {total:ids.length, completed:0, failed:[], stop:false}
    interrupted = false
    try {
      for (const source of ids) {
        syncing = source
        const result = await syncSource(source)
        if(source==='macos')setupFailed=result!=='success'
        if (result === 'interrupted') {
          interrupted = true
          break
        }
        if (batch) {
          if (result === 'failed') batch.failed.push(source)
          batch.completed++
          if (batch.stop) break
        }
      }
    } finally {
      syncing = null
      await tick()
      if (panel === 'sources') {
        const button = id ? document.querySelector<HTMLButtonElement>('#source-' + id + ' button')
          : document.getElementById('sync-all')
        button?.focus({preventScroll:true})
        button?.scrollIntoView({block:'nearest'})
      }
    }
  }

  function scan() {
    if (scanning || syncing) return
    scanning = true
    router.post('/scans', {}, { onSuccess: () => { panel = 'top' }, onFinish: () => { scanning = false } })
  }
</script>

{#snippet packageActions(pkg:PackageCheck,risk:Risk,context:Checks,embedded=false)}
  {#key JSON.stringify([observation(pkg),risk.id])}
    <AgentPrompt prompt={() => agentPrompt({pkg,risk},context)} />
  {/key}
  {#if pkg.reason}<p class="warning">{tr('Additional ranges could not be evaluated.')}</p>{/if}
  {#if context.packageDecisions === null}
    <p role="alert">{tr('Package decision history unavailable. Saving disabled.')}</p>
  {:else if pkg.generation && pkg.scan && pkg.version}
    {#key JSON.stringify([observation(pkg),risk.id])}
      <Decision scan={pkg.scan} generation={pkg.generation} advisory={risk.id}
        dependency={{source:pkg.source,name:pkg.name,scope:pkg.scope,position:pkg.position,version:pkg.version}}
        path={[pkg.source,pkg.name,pkg.version,pkg.scope,pkg.position].join(' · ')}
        onRejected={recover} latest={latestPackage(pkg,risk.id)}/>
    {/key}
    {#if !embedded && context.packageDecisions?.length}<p><a href="#package-history">{tr('Package decisions')}</a></p>{/if}
  {/if}
{/snippet}

{#snippet reviewScope(project:Project, entry?:Pick<PackageCheck,'name'|'position'>)}
  {#if checks}
    <Packages context={checks} projects={[project]} inline={packageActions} single={!!entry}
      packages={checks.packages?.filter(p=>p.scope===project.root && !p.inactive && (!entry || (p.position===entry.position && p.name===entry.name))) ?? null}/>
  {/if}
{/snippet}

{#snippet sourceLink(id: string, title: string)}
  <a href={'#source-' + id}>{describe(title)}</a>
  {#if feeds.get(id)?.stale}<span class="warning"> {tr('· Stale data')}</span>{/if}
  {#if feeds.get(id)?.error}<span class="warning"> · {describe(feeds.get(id)?.error)}</span>{/if}
{/snippet}

{#snippet decisionSummary(entry: Omit<Entry,'path'> | undefined)}
  {#if entry}
    <small>{tr('Last decision ·')} {describe(labels[entry.status])} {tr('· Scan #')}{entry.scan}
      {#if entry.review}<span class={{warning: entry.due}}> · {entry.due ? tr('Review due') : tr('Review')} {entry.review} UTC</span>{/if}
    </small>
  {:else}
    <small>{tr('No decision recorded')}</small>
  {/if}
{/snippet}

{#snippet back(id: string, copy?: Copy)}
  {#if reviewTarget?.id === id && reviewTarget.snapshot === checks}
    {#if copy}<p>Composer {copy.version ?? tr('Version unknown')}</p><code>{copy.path}</code>{/if}
    <button class="review" type="button" onclick={returnToReview}>{tr('Back to review')}</button>
  {/if}
{/snippet}

{#snippet reviewButton(item:Priority, detail:string|null)}
    {#if item.package != null && item.advisory}
      <button class="review" type="button" onclick={e=>inspect(item.package!,item.advisory!,e.currentTarget)}>{tr('Review details')}</button>
    {:else if detail}
      <button class="review" type="button" onclick={e => review(detail, e.currentTarget)}>{tr('Review details')}</button>
    {:else}
      <small>{tr('Details unavailable for this scan.')}</small>
    {/if}
{/snippet}

{#snippet priority(item: Checks['priorities'][number], detail: string | null)}
  <li>
    {#if item.timing === 'hold' && item.until}
      <p>{tr('Waiting until')} {formatTime(item.until)}</p>
    {:else if item.timing === 'unknown'}
      <p>{tr('Release date unknown · Verify with the publisher')}</p>
    {/if}
    <strong>{describe(item.kind)}</strong> · {item.name} {item.advisory ?? ''}
    {#if item.path}<code>{locationLabel(item.path)}</code>{/if}
    {#if item.package!=null}
      {const risk = $derived(checks?.packages?.[item.package]?.risks.find(r=>r.id===item.advisory))}
      <small>{tr('Upstream fix')} · {risk?.fixed ?? tr('unknown')}</small>
    {/if}
    {#if item.package != null && item.advisory && checks?.packages?.[item.package]}
      {#if checks.packageDecisions === null}
        <small class="warning">{tr('Package decision history unavailable')}</small>
      {:else}
        {@render decisionSummary(latestPackage(checks.packages[item.package],item.advisory))}
      {/if}
    {:else if item.source === 'composer' && item.advisory}
      {#if checks?.decisions === null}
        <small class="warning">{tr('Decision history unavailable')}</small>
      {:else}
        {@render decisionSummary(checks?.decisions?.find(d => d.path === item.path && d.advisory === item.advisory))}
      {/if}
    {/if}
    <small>{describe(item.reason)}{item.severity ? ' · ' + describe(item.severity) : ''} · {@render sourceLink(item.source, tr('Source'))}
      {#if item.advisory} · {@render sourceLink('kev', 'KEV')}{/if}
    </small>
    {@render reviewButton(item, detail)}
    {#if checks && item.timing!=='hold' && item.timing!=='unknown'}
      {#key JSON.stringify([item.source,item.path,item.name,item.advisory,item.device,item.package])}
        <Hold {item} {checks}/>
      {/key}
    {/if}
  </li>
{/snippet}

{#snippet setup(data: Checks)}
  <Setup checks={data} observed={status==='observed' && observedAt!==null} busy={scanning || !!syncing}
    failed={setupFailed} sync={()=>sync('macos')} />
{/snippet}
{#snippet privacy()}
  <details class="privacy">
    <summary>{tr('What does StackLens scan and share?')}</summary>
    <p>{tr('Device scans check macOS, Homebrew, Composer and global npm locations, including configured paths. Projects are scanned separately in folders you select. StackLens never runs the tools or scripts it finds.')}</p>
    <p>{tr('Scan results stay on this Mac. The developer does not collect or reuse them. Paths, versions and decisions (including package notes and review dates) are stored in a plain-text database under')} <code>~/Library/Application Support/StackLens</code></p>
    <p>{tr('Sync contacts the selected public feed without uploading your inventory. Listing GitHub repositories sends your token to GitHub. Reading a selected repository also sends its name. Review private package names before sharing an SBOM.')}</p>
    <p>{tr('Optional registry lookups send selected package names to npm or Packagist. Your token, repository and installed versions stay out of these requests.')}</p>
    <p>{tr('Agent prompts are prepared locally. Only copy or open a draft after reviewing the package names and versions it contains.')}</p>
    <p>{tr('Use a trusted personal Mac. Other local processes can access the dashboard. Do not forward the port. To report an issue privately, see the security policy.')}</p>
  </details>
  <div class="policies">
    <a href="/privacy.html" hreflang="ja" target="_blank" rel="noopener noreferrer">{tr('Privacy policy')}</a>
    <a href="/security.html" hreflang="ja" target="_blank" rel="noopener noreferrer">{tr('Security policy')}</a>
    <small>{tr('Offline ·')} <span lang="ja">日本語</span></small>
  </div>
{/snippet}

<Notice/>
<Navigation panel={panel==='dependency-detail' ? 'dependencies' : panel} {sections} count={actions.length} issues={newIssues} {jump}/>
<main>
  <div class="title" hidden={panel!=='top'}>
    <div>
      <h1 id="top" tabindex="-1">{tr('Dashboard')}</h1>
      {#if !checks || !showReview}
      {#if attemptedAt !== null}
        <small>{status==='observed'?tr('Last device scan ·'):tr('Last scan attempt failed ·')} {formatTime(attemptedAt)}</small>
      {:else if status === 'empty'}
        <small>{tr('No device scans yet. Results stay on this Mac.')}</small>
      {/if}
      {#if latestProject !== null}
        <p><small><a href="#projects">{tr('Last project scan')}</a> · {formatTime(latestProject)}</small></p>
      {:else if projects?.some(p=>p.active)}
        <p><small><a href="#projects">{tr('No project scans yet')}</a></small></p>
      {/if}
      {/if}
    </div>
    <button class="scan" type="button" onclick={scan} disabled={scanning || !!syncing}>
      <Icon name="scan" />{scanning ? tr('Scanning…') : attemptedAt === null ? tr('Scan this Mac') : tr('Rescan this Mac')}
    </button>
  </div>
  {#if drafts.length}
    <section>
      <h2 id="unsaved" tabindex="-1">{tr('Unsaved decisions')}</h2>
      <small>{tr('Copy any notes you need before leaving this page. Review the current finding before entering a new decision.')}</small>
      {#each drafts as {draft, message}, i}
        <article>
          <p role="alert">{describe(message)}</p>
          <strong>{describe(labels[draft.status])}</strong> · {draft.advisory} {tr('· Scan #')}{draft.scan} {tr('· Generation')} {draft.generation}
          <code>{draft.path}</code>
          <p class="notes">{draft.reason}</p>
          {#if draft.review}<p>{tr('Review')} {draft.review} UTC</p>{/if}
          <button type="button" onclick={() => drafts.splice(i,1)}>{tr('Dismiss draft')}</button>
        </article>
      {/each}
    </section>
  {/if}
  {#if saveFailed}
    <p role="alert">{tr('The scan could not be saved. Check access to the local database and try again.')}</p>
  {/if}
  <div data-panel="top" hidden={panel!=='top'}>
    {#if checks && status!=='empty'}{@render setup(checks)}{/if}
    {#if checks && showReview}
      <CheckSummary clearScope={()=>{scope=''}} {checks} {attemptedAt} observed={status==='observed'} projectCount={projects?.filter(p=>p.active).length??0} {latestProject} groups={actions.length} {unchecked} showIncomplete={()=>{scope='';showIncomplete()}} />
    {/if}
    {#if repositories && checks?.impact.github}
      <GitHubOverview {repositories} reviews={checks.impact.github}/>
    {/if}
    {#if status === 'empty'}
      <section class="start">
        <h2>{tr('Start by scanning this Mac')}</h2>
        <p>{tr('Identify installed tools, then sync public data to check for updates. Projects are scanned separately.')}</p>
        {#if checks}
          {@render setup(checks)}
        {/if}
        {#if panel==='top'}{@render privacy()}{/if}
      </section>
    {:else if status !== 'observed'}
      <p role="alert">
        {status==='unreadable' ? tr('StackLens could not read the scan history.') :
          status==='unsupported' ? tr('OS inventory is available on macOS only.') :
          status==='invalid' ? tr('The macOS version or build number could not be recognized.') :
          tr('StackLens could not read the macOS release.')}
        {#if observedAt!==null}{tr('Last successful scan ·')} {formatTime(observedAt)}{/if}
        <a href="#os">{tr('Operating system')}</a>
      </p>
    {/if}
    {#if checks && showReview}
      <section class="queue">
        <h2 id="review" tabindex="-1">{tr('What to do next')}
          {#if actions.length}<span>{actions.length}</span>{/if}
        </h2>
        {#if checks.updateHoldsUnavailable}<p role="alert">{tr('Could not load update holds. Showing all device updates.')}</p>{/if}
        {#if actions.length}
          <small>{tr('Start at the top. After updating, rescan the affected Mac or project.')}</small>
          {#each actions.slice(0,limit) as {key,rows} (key)}
            {const item = $derived(rows[0])}
            {const index = $derived(checkedCopies.findIndex(c=>c.copy.path===item.path))}
            {const entries = $derived(rows.map(decision).filter(e=>!!e))}
            <ActionCard {rows} {checks} osVersion={version} copy={checkedCopies[index]?.copy}
              recorded={entries.length} due={entries.some(e=>e.due)}>
              {#snippet guidance()}
                <button class="guide-action" onclick={e=>review('guide-'+index,e.currentTarget)}>{tr('View update steps')} <Icon name="arrow" size={16}/></button>
              {/snippet}
              {#snippet single()}
                {#if item.advisory && (entries.length || (item.package!=null ? checks?.packageDecisions : checks?.decisions)===null)}
                  {#if entries.length}{@render decisionSummary(entries[0])}
                  {:else}<small class="warning">{item.package!=null ? tr('Package decision history unavailable') : tr('Decision history unavailable')}</small>{/if}
                {/if}
                {@render reviewButton(item,detailFor(item))}
                {#key JSON.stringify([item.advisory,item.package,item.name,item.path,item.device])}
                  <Hold {item} checks={checks!}/>
                {/key}
              {/snippet}
              {#snippet details()}
                <ol>
                  {#each rows as row}
                    {@render priority(row,detailFor(row))}
                  {/each}
                </ol>
              {/snippet}
            </ActionCard>
          {/each}
          {#if actions.length>limit}
            <button class="review" onclick={()=>limit+=8}>{tr('Show')} {Math.min(actions.length-limit,8)} {tr('more')}</button>
          {/if}
        {:else if held.length}
          <p>{tr('No other actions are pending. Review held items below.')}</p>
        {:else if missingSources.length || gaps.length}
          <p>{checks.deferred?.length ? tr('Assessment incomplete. Check the deferred items below.') : tr('No candidates yet · Assessment incomplete.')}</p>
        {:else if checks.deferred?.length}
          <p>{tr('No additional prompts. Check the deferred items below.')}</p>
        {:else}
          <p class="notice"><Icon name="check"/> {tr('No priority candidates for the observed versions in the saved data.')}</p>
        {/if}
        {#if held.length}
          <details class="deferred held">
            <summary>{tr('On hold')} · {held.length}</summary>
            <ol>{#each held as item}{@render priority(item,detailFor(item))}{/each}</ol>
          </details>
        {/if}
        {#if missingSources.length || gaps.length}
          <div class="coverage">
            {#if missingSources.length}
              <strong><Icon name="database"/> {tr('Sync public data to complete the checks')}</strong>
              <p>{tr('Review the sources below and choose Sync to update them.')}</p>
              {#snippet sourceList()}
                {#each missingSources as s}
                  <p>{@render sourceLink(s.id,s.title)} · {s.syncedAt !== null ? tr('Using saved data') : s.error ? tr('No usable copy') : tr('Never synced')}</p>
                {/each}
              {/snippet}
              {#if missingSources.length > 2}
                <details><summary>{tr('Sources to review')} · {missingSources.length}</summary>{@render sourceList()}</details>
              {:else}
                {@render sourceList()}
              {/if}
            {/if}
            {#if gaps.length}
              <strong><Icon name="info"/> {tr('Some checks are incomplete')}</strong>
              <div class="links">
                {#each gaps as [id,title]}
                  {#if id==='packages' && unchecked.length}
                    <PackageGaps rows={unchecked} inspect={()=>{scope='';showIncomplete()}}/>
                  {:else}<a href={'#'+id}>{tr('Check')} {describe(title)}</a>{/if}
                {/each}
              </div>
            {/if}
          </div>
        {/if}
        {#if checks.deferred?.length}
          <details id="waiting" class="deferred">
            <summary>{tr('Waiting or missing a release date')} · {checks.deferred.length}</summary>
            <small>{tr('Refresh to recheck release dates.')}</small>
            {#if checks.cooldown}<p><a href="#cooldown">{tr('Change waiting period')}</a></p>{/if}
            <ol>
              {#each checks.deferred as item}
                {@render priority(item,detailFor(item))}
              {/each}
            </ol>
          </details>
        {/if}
        {#if actions.length}
          <details class="order">
            <summary>{tr('How are these items ordered?')}</summary>
            <small>{tr('Known exploitation first, then end of life, other security fixes and routine updates. Use and external exposure are unknown. PATH order does not prove use.')}</small>
          </details>
        {/if}
      </section>
    {/if}
    {#if newIssues}
      <button type="button" class="review" onclick={()=>jump('github')}>{tr('New GitHub issues at last fetch')} · {newIssues}</button>
    {/if}
  </div>
  <div data-panel="settings" hidden={panel!=='settings'}>
    <section>
      <h2 id="settings" tabindex="-1">{tr('Settings and privacy')}</h2>
      {#if checks}<a href="#setup">{tr('Initial setup')} →</a>{/if}
      {#if checks?.cooldown}<Cooldown policy={checks.cooldown} />
        {#if checks.deferred?.length}<p><a href="#waiting">{tr('Back to waiting items')}</a></p>{/if}
      {/if}
      {#if checks}<RegistryPermission allowed={checks.registryAllowed??false}/>{/if}
      <Backups data={backups} />
      {#if panel==='settings'}{@render privacy()}{/if}
    </section>
  </div>
  {#if checks && ['dependencies','packages','impact'].includes(panel) && environments.length}
    <div class="scope">
      <label>{tr('Environment')}
        <select bind:value={scope} onchange={()=>packageList?.showAll()}>
          <option value="">{tr('All environments')}</option>
          {#each environments as environment}<option value={environment}>{locationLabel(environment)}</option>{/each}
        </select>
      </label>
    </div>
  {/if}
  <div data-panel="dependencies" hidden={panel!=='dependencies'}>
    {#if checks}
      <DependencyOverview {scope} groups={checks.overview ?? []} packages={checks.packages} context={checks}
        {inspect} {lockGaps} incomplete={showIncomplete} />
    {/if}
  </div>
    {#if selected && chosen && finding && checks}
      <section data-panel="dependency-detail" data-origin={selected.origin} class="selected" hidden={panel!=='dependency-detail'}>
        <h2 id="dependency-detail" tabindex="-1">{chosen.name} {chosen.version}</h2>
        <code>{locationLabel(chosen.scope)} · {chosen.position}</code>
        <p>{finding.id} · {@render sourceLink(chosen.source,tr('Source and last sync'))}</p>
        <PackageRisk risk={finding} context={checks}/>
        {@render packageActions(chosen,finding,checks)}
        <button class="review" onclick={backToList}>{tr('Back to list')}</button>
      </section>
    {/if}
  <div data-panel="os" hidden={panel!=='os'}>
    <section>
      <h2 id="os" tabindex="-1">{tr('Operating system')}</h2>
      {@render back('os')}
      {#if status === 'empty'}
        <p>{tr('Scan to identify your macOS version and build.')}</p>
      {:else if status === 'unreadable'}
        <p role="alert">{tr('StackLens could not read the scan history.')}</p>
      {:else if status === 'unsupported'}
        <p>{tr('OS inventory is available on macOS only.')}</p>
      {:else if status === 'invalid'}
        <p>{tr('The macOS version or build number could not be recognized.')}</p>
      {:else if status === 'failed'}
        <p>{tr('StackLens could not read the macOS release.')}</p>
      {/if}
      {#if observedAt !== null}
        {#if status !== 'observed'}
          <p>{tr('Last successful scan ·')} {formatTime(observedAt)}</p>
        {/if}
        <p><strong>macOS {version}</strong> {tr('· Build')} {build}</p>
        {#if checks?.os}
          <p>{describe(checks.os.reason)}</p>
          {#if checks.os.sameSeries}
            <p><strong>{tr('Same-series update')}</strong> · macOS {checks.os.sameSeries.version} · {checks.os.sameSeries.builds.join(', ')}</p>
          {/if}
          {#if checks.os.migration}
            <p><strong>{tr('Major upgrade')}</strong> · macOS {checks.os.migration.version} · {checks.os.migration.builds.join(', ')}</p>
          {/if}
          {#if checks.os.sameSeries || checks.os.migration}
            <p class="warning">{tr('Candidates only. Check model compatibility and availability in Software Update.')}</p>
          {/if}
          <small>{tr('Checked')} {formatTime(checks.checkedAt)} · {@render sourceLink('macos', tr('SOFA and last sync'))}</small>
        {/if}
      {/if}
    </section>
  </div>
  <div class="projects">
  <div data-panel="impact" hidden={panel!=='impact'}>
      {#if scopedImpact}<ImpactView impact={scopedImpact} />{/if}
  </div>
  <div data-panel="projects" hidden={panel!=='projects'}>
      <Projects {projects} {projectError} packages={checks?.packages??null} review={reviewScope}/>
  </div>
  <div data-panel="github" hidden={panel!=='github'}>
      <GitHub {repositories} registryAllowed={checks?.registryAllowed??false} reviews={checks?.impact.github??{}} {githubMessage} visible={panel==='github'} />
  </div>
  <div data-panel="packages" hidden={panel!=='packages'}>
      {#if checks}<Packages inspect={inspectPackage} bind:this={packageList} context={checks} projects={projects?.filter(p=>!scope || p.root===scope)??null} packages={scopedPackages} />{/if}
  </div>
  </div>
  <div data-panel="sources" hidden={panel!=='sources'}>
    {#if syncFailed}
      <p role="alert">{tr('Could not save the sync attempt. Check database access.')}</p>
    {/if}
    {#if checks}
      <section>
        <div class="sync-heading">
          <h2 id="sources" tabindex="-1">{tr('Public data')}</h2>
          <button id="sync-all" disabled={scanning || !!syncing || !checks.sources.length} onclick={() => sync()}>
            <Icon name="database"/>{tr('Sync all')}
          </button>
        </div>
        <p class="sync-note">{tr('Sync one source or download all public feeds in order. Your inventory stays on this Mac. The npm download alone can exceed 200 MB.')}</p>
        {#if interrupted}
          <p role="alert">{tr('Sync interrupted. Check the local connection and try again.')}</p>
        {/if}
        {#if batch}
          <div class="sync-report">
            <div role="status">
              {#if syncing}
                <strong>{tr('Syncing…')} {batch.completed+1} / {batch.total} · {describe(feeds.get(syncing)?.title ?? syncing)}</strong>
              {:else}
                <strong>{batch.completed === batch.total ? tr('Sync finished') : tr('Sync stopped')} · {batch.completed} / {batch.total}</strong>
                <span>{tr('Succeeded')} {batch.completed-batch.failed.length} · {tr('Failed')} {batch.failed.length}
                  {#if batch.total>batch.completed} · {tr('Not attempted')} {batch.total-batch.completed}{/if}
                </span>
              {/if}
            </div>
            {#if syncing}
              <progress aria-label={tr('Sync progress')} max={batch.total} value={batch.completed}></progress>
              <button class="stop-sync" disabled={batch.stop} onclick={() => { if (batch) batch.stop = true }}>
                {batch.stop ? tr('Stopping after this source…') : tr('Stop after this source')}
              </button>
            {/if}
            {#if batch.failed.length}
              <div class="links warning">
                {#if !syncing}
                  <button type="button" onclick={()=>sync(undefined,batch?.failed)}>{tr('Retry failed sources')} ({batch.failed.length})</button>
                {/if}
                {tr('Check failed sources')}
                {#each batch.failed as failed}
                  <a href={'#source-'+failed}>{describe(feeds.get(failed)?.title ?? failed)}</a>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
        {#each checks.sources as source}
          <article id={'source-' + source.id}>
            <div class="summary source">
              <a href={source.url} target="_blank" rel="noreferrer">{describe(source.title)}</a>
              <button disabled={scanning || !!syncing} onclick={() => sync(source.id)}
                aria-label={tr('Sync ') + describe(source.title)}>{syncing === source.id ? tr('Syncing…') : tr('Sync')}</button>
            </div>
            {#if source.syncedAt !== null}
              <small>{tr('Last success ·')} {formatTime(source.syncedAt)} {tr('· Generation')} {source.generation}</small>
              {#if source.stale}<p class="warning">{tr('Stale data · at least 7 days old or clock changed')}</p>{/if}
            {:else}
              <small>{source.error ? tr('No usable copy') : tr('Never synced')}</small>
            {/if}
            {#if source.error}
              <p class="warning">{describe(source.error)}{source.attemptedAt !== null ? ' · ' + formatTime(source.attemptedAt) : ''}
                {source.syncedAt !== null ? tr(' · Using saved data') : ''}</p>
            {/if}
          </article>
        {/each}
      </section>
    {/if}
  </div>
  <div data-panel="composer" hidden={panel!=='composer'}>
    <section>
      <h2 id="composer" tabindex="-1">Composer</h2>
      <small>{tr('Checks Composer itself against saved upstream advisories. Dependencies are outside this check.')}</small>
      {#if !composer}
        <p>{status === 'empty' ? tr('Checks Homebrew and local Composer PHARs.') : tr('No Composer scan results available.')}</p>
      {:else}
        {#each checkedCopies as {copy, check}, index (copy.path)}
          <article>
            <div class="summary">
              <strong>{copy.version ? 'Composer ' + copy.version : tr('Version unknown')}</strong>
              {#if copy.preferred}<span class="badge">{tr('First on PATH')}</span>{/if}
            </div>
            <p>{locationLabel(describe(copy.origin))}</p>
            <code>{copy.path}</code>
            {#if check}
              <p class={{warning: check.status !== 'Checked · no matches'}}><strong>{describe(check.status)}</strong> · {describe(check.reason)}</p>
              <small>{tr('Scan #')}{check.scan} · {@render sourceLink('composer', tr('Composer advisories'))}{check.generation ? tr(' · Generation ') + check.generation : ''}</small>
              {#if check.findings.length}
                <details open={check.findings.length <= 3}>
                  <summary>{tr('Upstream matches ·')} {check.findings.length}</summary>
                  {#each check.findings as f, finding (f.id)}
                    <p><a id={'finding-' + index + '-' + finding} href={f.url} target="_blank" rel="noreferrer">{f.id}</a> {f.aliases.join(', ')}</p>
                    {@render back('finding-' + index + '-' + finding, copy)}
                    <small>{f.start ? '≥ ' + f.start : ''}{f.start && f.end ? tr(' and ') : ''}{f.end ? '< ' + f.end : ''} {tr('· Upstream fix')} {f.fixed ?? tr('unknown')}</small>
                    <p>{@render sourceLink('composer', 'CVSS · GitHub')} · {f.cvss?.toFixed(1) ?? tr('Unknown')} {tr('· Advisory updated')} {f.updated ?? tr('unknown')}</p>
                    {#each f.evidence as e}
                      <p><strong>{e.cve}</strong></p>
                      <p>{@render sourceLink('epss', 'EPSS · FIRST')} · {e.epss === null ? tr('Unknown') : (e.epss * 100).toFixed(3) + tr('% in 30 days')} · {checks?.epssDate ?? tr('No snapshot')}</p>
                      <p>{@render sourceLink('kev', 'CISA KEV')} · {e.listedOn ? tr('Exploitation confirmed · listed ') + e.listedOn : checks?.kevDate ? tr('Not listed · exploitation unknown') : tr('Unknown')} · {checks?.kevDate ?? tr('No snapshot')}</p>
                    {:else}
                      <p>{tr('No CVE identifier. EPSS and CISA KEV could not be checked.')}</p>
                    {/each}
                    {#if checks?.decisions && check.generation}
                      {#key check.scan + '-' + check.generation}
                        <Decision onRejected={recover} scan={check.scan} generation={check.generation} path={copy.path} advisory={f.id}
                          latest={checks.decisions.find(d => d.path === copy.path && d.advisory === f.id)} />
                      {/key}
                    {/if}
                  {/each}
                </details>
              {/if}
            {/if}
            {#if check?.guidance}
              <details>
                <summary id={'guide-'+index}>{tr('Update this copy ·')} {check.guidance.source === 'brew' ? 'Homebrew' : tr('Manual PHAR')}</summary>
                {@render back('guide-'+index,copy)}
                <p>{tr('Published stable versions ·')} {checks?.versions[check.guidance.source]?.join(', ') ?? tr('Unknown')}</p>
                <small>{@render sourceLink(check.guidance.source, tr('Distribution and last sync'))} {tr('· Check compatibility and compare with each upstream fix.')}</small>
                <p>{describe(check.guidance.steps)}</p>
                {#if check.guidance.command}<code>{check.guidance.command}</code>{/if}
                <a href={check.guidance.url} target="_blank" rel="noreferrer">{tr('Official instructions')}</a>
              </details>
            {/if}
            <details>
              <summary>{tr('Evidence and aliases')}</summary>
              <p>{describe(copy.evidence)}</p>
              {#each copy.aliases as alias}
                <code>{alias}</code>
              {:else}
                <small>{tr('No aliases recorded.')}</small>
              {/each}
            </details>
          </article>
        {:else}
          <p>{composer.gaps.length ? tr('No copies confirmed in the locations checked.') : tr('No copies found in the locations checked.')}</p>
        {/each}
        {#if composer.gaps.length}
          <div class="gaps">
            <strong>{tr('Could not verify')}</strong>
            {#each composer.gaps as gap}
              <p>{describe(gap.reason)}</p>
              <code>{gap.path}</code>
            {/each}
          </div>
        {/if}
        {#if composer.copies.length}
          <small>{tr('PATH reflects the scan environment. Actual usage is unknown.')}</small>
        {/if}
      {/if}
    </section>
  </div>
    {#if checks?.rechecks === null}
      <p role="alert">{tr('Could not verify the history of earlier findings.')}</p>
    {/if}
  <div data-panel="rechecks" hidden={panel!=='rechecks'}>
    {#if checks?.rechecks?.length}
      <section>
        <h2 id="rechecks" tabindex="-1">{tr('Recheck history')}</h2>
        <small>{@render sourceLink('composer', tr('Composer advisories and last sync'))}</small>
        <Rechecks rechecks={checks.rechecks} decisions={checks.decisions} />
      </section>
    {/if}
  </div>
    {#if checks?.packageDecisions === null}
      <p role="alert">{tr('Package decision history is unreadable.')}</p>
    {/if}
  <div data-panel="package-history" hidden={panel!=='package-history'}>
    {#if checks?.packageDecisions?.length}
      <section>
        <h2 id="package-history" tabindex="-1">{tr('Package decisions')}</h2>
        <small>{tr('Saved observations, including inactive projects. A decision does not verify a fix.')}</small>
        {#each checks.packageDecisions as entry}
          <article>
            <strong>{entry.name} {entry.version}</strong> · {entry.source} · {entry.advisory}
            <code>{locationLabel(entry.scope)} · {entry.position}</code>
            <p>{describe(labels[entry.status])}{entry.reason ? ' · '+entry.reason : ''}</p>
            {#if entry.review}<p class={{warning:entry.due}}>{entry.due?tr('Review due'):tr('Review')} {entry.review} UTC</p>{/if}
            <small>{formatTime(entry.at)} {tr('· Scan #')}{entry.scan} {tr('· Generation')} {entry.generation}</small>
          </article>
        {/each}
      </section>
    {/if}
  </div>
    {#if checks?.decisions === null}
      <p role="alert">{tr('Decision history is unreadable.')}</p>
    {/if}
  <div data-panel="decisions" hidden={panel!=='decisions'}>
    {#if checks?.decisions?.length}
      <section>
        <h2 id="decisions" tabindex="-1">{tr('Decision history')}</h2>
        <small>{tr('Local decisions only. Marking an item done does not verify a fix.')}</small>
        {#each checks.decisions as entry}
          <article>
            <strong>{describe(labels[entry.status])}</strong> · {entry.advisory}
            <code>{entry.path}</code>
            {#if entry.reason}<p>{entry.reason}</p>{/if}
            {#if entry.review}<p>{tr('Review')} {entry.review} UTC</p>{/if}
            <small>{formatTime(entry.at)} {tr('· Scan #')}{entry.scan} {tr('· Generation')} {entry.generation}</small>
          </article>
        {/each}
      </section>
    {/if}
  </div>
  <div data-panel="runtimes" hidden={panel!=='runtimes'}>
    {#if checks?.runtimes.length}
      <section>
        <h2 id="runtimes" tabindex="-1">{tr('Runtime support')}</h2>
        <small>{tr('Upstream schedules ·')} {new Date(checks.checkedAt * 1000).toISOString().slice(0, 10)} UTC</small>
        {#each checks.runtimes as runtime, index}
          <article id={'runtime-' + index} tabindex="-1">
            <div class="summary">
              <strong>{runtime.name} {runtime.version ?? tr('Version unknown')}</strong>
              <span class={{ warning: ['Unknown', 'End of life'].includes(runtime.status) }}>{describe(runtime.status)}</span>
            </div>
            <code>{runtime.path}</code>
            {@render back('runtime-' + index)}
            {#if runtime.source === 'php'}
              <p>{tr('Active through')} {runtime.transition ?? tr('unknown')} {tr('· Security fixes through')} {runtime.end ?? tr('unknown')}</p>
            {:else}
              <p>{tr('Maintenance from')} {runtime.transition ?? tr('unknown')} {tr('· End of life')} {runtime.end ?? tr('unknown')}</p>
            {/if}
            <small>{runtime.series ? tr('Series ') + runtime.series : tr('Series unknown')} ·
              {@render sourceLink(runtime.source, tr('Source and last sync'))}</small>
          </article>
        {/each}
      </section>
    {/if}
  </div>
  <div data-panel="inventory" hidden={panel!=='inventory'}>
    {#if groups.length}
      <section>
        <h2 id="inventory" tabindex="-1">{tr('Installed packages')}</h2>
        <input type="search" aria-label="{tr('Filter installed packages')}" placeholder="{tr('Filter by package, version or location')}" bind:value={filter} />
        {#each visibleGroups as group}
          <details class="collection" open={!!query}>
            <summary>{describe(group.title)} · {group.matches.length}</summary>
            {#each group.matches as copy}
              <details class="package">
                <summary>{copy.name} <span>{copy.version ?? tr('Version unknown')}</span></summary>
                <p>{locationLabel(describe(copy.origin))}</p>
                <code>{copy.path}</code>
                <small>{describe(copy.evidence)}</small>
              </details>
            {:else}
              <small>{query ? tr('No matches.') : tr('No packages confirmed.')}</small>
            {/each}
          </details>
          {#if group.inventory.gaps.length}
            <div class="gaps">
              <strong>{tr('Could not verify ·')} {describe(group.title)}</strong>
              {#each group.inventory.gaps as gap}
                <p>{describe(gap.reason)}</p><code>{gap.path}</code>
              {/each}
            </div>
          {/if}
        {/each}
      </section>
    {/if}
  </div>
  <div data-panel="changes" hidden={panel!=='changes'}>
    {#if comparison}
      <section>
        <h2 id="changes" tabindex="-1">{tr('Package changes')}</h2>
        {#if comparison.state === 'first'}
          <p>{tr('No earlier scan to compare. Scan again to see changes.')}</p>
        {:else if comparison.state === 'invalid'}
          <p role="alert">{tr('Choose two saved scans in order.')} <a href="/#changes">{tr('Show latest scans')}</a></p>
        {:else if comparison.state === 'unreadable'}
          <p role="alert">{tr('Could not load the selected scans.')}</p>
        {/if}
        {#if scans.length >= 2}
          <form method="get" action="/#changes">
            <label>{tr('From')}
              <select name="before" bind:value={() => before, selectFrom} required>
                {#each scans as scan, i}
                  <option value={scan.id} disabled={i === 0}>#{scan.id} · {formatTime(scan.at)}</option>
                {/each}
              </select>
            </label>
            <label>{tr('To')}
              <select name="after" bind:value={after} required>
                {#each scans as scan, i}
                  <option value={scan.id} disabled={i >= boundary}>#{scan.id} · {formatTime(scan.at)}</option>
                {/each}
              </select>
            </label>
            <button type="submit">{tr('Compare')}</button>
          </form>
        {/if}
        {#if comparison.state === 'compared'}
          <p>
            <strong>{comparison.changes.length} {tr('confirmed')} {comparison.changes.length === 1 ? tr('change') : tr('changes')}</strong>
            · #{comparison.before} → #{comparison.after}
          </p>
          {#each comparison.changes as change}
            <article>
              <strong>{describe(change.kind)} · {change.name}</strong> · {locationLabel(describe(change.origin))}
              {#if change.previous}
                <p>{change.previous.version} → {change.version}</p>
                {#if change.previous.path !== change.path}
                  <code>{tr('From')} {change.previous.path}</code>
                {/if}
              {:else}
                <p>{change.version ?? tr('Version unknown')}</p>
              {/if}
              <code>{change.path}</code>
            </article>
          {/each}
          {#if comparison.warnings.length}
            <div class="gaps">
              <strong>{tr('Incomplete comparison')}</strong>
              {#each comparison.warnings as warning}
                <p>{describe(warning.message)}</p>
                {#each warning.paths as path}<code>{path}</code>{/each}
              {/each}
            </div>
          {/if}
        {/if}
      </section>
    {/if}
  </div>
  <div data-panel="export" hidden={panel!=='export'}>
    {#if comparison && comparison.state !== 'unreadable'}
      <section>
        <h2 id="export" tabindex="-1">{tr('Export device inventory (SBOM)')}</h2>
        <p>{tr('Download the selected device scan as CycloneDX 1.6 JSON. Local project scans and GitHub data are excluded.')}</p>
        <form method="get" action="/sbom">
          <label>{tr('Saved scan')}
            <select name="scan" required>
              {#each comparison.scans as scan}
                <option value={scan.id}>#{scan.id} · {formatTime(scan.at)}</option>
              {/each}
            </select>
          </label>
          <button type="submit">{tr('Download JSON')}</button>
        </form>
        <small>{tr('Includes package names and known versions. Local paths are excluded. Review private package names before sharing.')}</small>
      </section>
    {/if}
  </div>
  <footer>{tr('Stored locally · Checks use saved public data. No automatic updates.')}</footer>
</main>

<style>
  :global(body) {
    /* Spacing uses multiples of .5rem (8px at the default text size). */
    --bar:4rem; --rail:18rem; --line:#dce5e7; --accent:#006b59;
    margin:0; background:#f5f8f8; color:#172e39; font:1rem/1.55 system-ui;
  }
  :global(html) { scroll-padding-top: 6rem }
  :global([hidden]) { display:none !important }
  :global(:focus-visible) { outline:3px solid #138879; outline-offset:3px }
  :global(h1:focus),:global(h2:focus) { outline:none }
  main { margin-left:var(--rail); padding:calc(var(--bar) + 2rem) 2rem 2rem; overflow-wrap:anywhere }
  main :global(:is(button,input,textarea,select,fieldset)) { box-sizing:border-box; max-width:100%; min-width:0 }
  main :global(:is(ul,ol)) { padding-inline-start:1.5rem }
  main :global(:is(h3,ul,ol)) { margin-block:1rem }
  main :global(:is(input[type=checkbox],input[type=radio])) { margin:0; accent-color:var(--accent) }
  main > :global(*) { max-width:72rem; margin-inline:auto }
  .title,.summary,.scan,.guide-action,.links { display:flex; align-items:center; gap:.5rem; flex-wrap:wrap }
  .title { justify-content:space-between; margin-bottom:2rem; gap:1rem }
  .title p { margin:.5rem 0 0 }
  .scan { box-shadow:0 2px 4px #052f2b16; font-size:.93rem }
  .review { margin-right:.5rem; margin-top:.5rem; font-size:.86rem; padding:.5rem 1rem }
  button.guide-action { padding:.5rem 1rem; font-size:.86rem }
  main :global(:is(#dependencies,#packages,#impact)) {scroll-margin-top:6rem}
  .scope {margin-bottom:1rem}
  .scope label {display:flex;gap:.5rem;align-items:center;font-size:.875rem;flex-wrap:wrap}
  .scope select {max-width:100%;min-width:0;flex:1 1 12rem;padding:.5rem;font:inherit;background:white;color:inherit;border:1px solid #a0b2be;border-radius:.5rem}
  .queue { background:none; border:0; padding:0 }
  .queue h2 { display:flex; align-items:center; gap:.5rem; font-size:1.22rem }
  .queue h2 span { font-size:.9rem; background:#d8eee8; color:#005547; padding:0 .5rem; border-radius:.5rem }
  .queue > small { display:block; margin:.5rem 0 1rem }
  .notice,.coverage { padding:1rem; border-radius:.75rem; margin:1rem 0; font-size:.9rem }
  .notice { background:#e2f4ed; color:#075b49 }
  .coverage { background:#fff7e7; color:#774110; border:1px solid #f1dfbf }
  .coverage strong { display:block }
  .coverage > strong:not(:first-child) { margin-top:1rem }
  .links { gap:.5rem 1rem; margin-top:.5rem }
  .deferred,.order { padding:1rem 0; border-top:1px solid var(--line); margin:0 }
  .deferred summary,.order summary { font-weight:600 }
  .queue li { border-top:1px solid var(--line); padding:1rem 0; margin:0 }
  .queue li:first-child { margin-top:1rem }
  .queue :global(.content > small) { display:block; margin-top:.5rem }
  .start h2 { margin-bottom:.5rem }
  @media(max-width:54rem) {
    :global(body) { --rail:0rem; --bar:3.5rem }
    main { padding:calc(var(--bar) + 1.5rem) 1rem 1rem }
    section:not(.queue) { padding:1rem }
  }
  @media(max-width:36rem) {
    .title { margin-bottom:1.5rem }
    .scan { justify-content:center; width:100% }
    .title h1 { font-size:1.55rem }
  }
  ol { margin-bottom: 0; padding-left: 1.5rem; }
  li { overflow-wrap: anywhere; margin-top: 1rem; }
  li::marker { color: #006859; font-weight: 700; }
  li small, .projects :global(li small) { display: block; }
  .sync-heading, .sync-report [role=status] { display:flex; flex-wrap:wrap; gap:.5rem 1rem; align-items:center; justify-content:space-between }
  #sync-all { display:flex; gap:.5rem; align-items:center; justify-content:center; min-width:9rem }
  .sync-note { font-size:.875rem; color:#405564 }
  .sync-report { background:#edf5f3; border-radius:.5rem; padding:1rem; margin-top:1rem; font-size:.9rem }
  .sync-report progress { display:block; width:100%; height:.5rem; margin-block:1rem; accent-color:var(--accent) }
  .stop-sync, .stop-sync:hover { background:white; color:var(--accent); border:1px solid var(--accent) }
  @media(max-width:36rem) { #sync-all { width:100% } }
  .source { justify-content: space-between; gap:.5rem 1rem }
  .source a { min-width:0; flex:1 1 12rem }
  .source button { min-width:6rem }
  .source + small { display:block; margin-top:.5rem }
  .selected {overflow-wrap:anywhere;border-left:4px solid #006859}
  .warning { color: #913909; }

  .notes { white-space: pre-wrap; }
  .privacy { color: #405564; }
  .policies { display: flex; flex-wrap: wrap; align-items: baseline; gap: .5rem 1rem; margin: .5rem 0 1.5rem; color: #006859; font-size: .9rem; }
  .policies a { text-underline-offset: .2em; }
  .privacy summary { font-weight: 600; }
  .privacy p { margin-top: 1rem; }
  h1, h2, .projects :global(h2) { margin: 0; line-height: 1.3; }
  h1 { font-size: 2rem; letter-spacing: -.04em; margin-bottom: .5rem; }
  h2, .projects :global(h2) { font-size: 1.1rem; }
  section, .projects :global(section) { background: white; padding: 1.5rem; border: 1px solid #d6dfe7; border-radius: .8rem; margin-bottom: 1rem; }
  article, .projects :global(article) { border-top: 1px solid #e3e8ed; margin-top: 1rem; padding: 1rem 0 .5rem; }
  small, footer, .projects :global(small) { font-size: .875rem; color: #526574; }
  p, .projects :global(p) { margin: .5rem 0 0; overflow-wrap: anywhere; }
  code, .projects :global(code) { display: block; font-size: .875rem; color: #405564; overflow-wrap: anywhere; margin-top: 0; }
  details, .projects :global(details) { margin-top: .5rem; font-size: .9rem; }
  summary, .projects :global(summary) { cursor: pointer; color: #006859; width: fit-content; }
  input { box-sizing: border-box; width: 100%; margin-top: 1rem; border-radius: .5rem; padding: .5rem; border: 1px solid #98a9b5; font: inherit; }
  .collection { border-top: 1px solid #e3e8ed; padding-top: .5rem; overflow-wrap: anywhere; }
  .collection > summary { font-size: 1rem; font-weight: 600; }
  .package { margin-left: 1rem; }
  .package span { color: #405564; padding-left: .5rem; }
  .badge { background: #dcf5ea; color: #00564b; padding: 0 .5rem; font-size: .78rem; border-radius: .3rem; font-weight: 600; }
  .gaps, [role=alert], .projects :global([role=alert]) { padding: 1rem; color: #7c370d; background: #fff4e2; border-radius: .5rem; margin-block: 1rem; }
  form, .projects :global(form) { display: flex; flex-wrap: wrap; gap: 1rem; align-items: end; margin: 1rem 0; }
  label, .projects :global(label) { min-width:0; color:#405564; font-size:.9rem }
  label, .projects :global(form > label) { flex:1 1 18rem }
  .projects :global(form[autocomplete] > label) { flex-basis:100% }
  select { display: block; font: inherit; color: #162a38; background: white; width: 100%; margin-top: .5rem; min-height: 3rem; padding: .5rem 1rem; border: 1px solid #98a9b5; border-radius: .5rem; }
  a { color: inherit; }
  button, .projects :global(button) { min-height:2.5rem; font: inherit; font-weight: 600; background: #006859; color: white; border: 0; border-radius: .5rem; padding: .5rem 1rem; cursor: pointer; }
  button:hover, .projects :global(button:hover) { background: #004d41; }
  button:disabled, .projects :global(button:disabled) { cursor: wait; opacity: .7; }
  .projects :global(input:not([type=checkbox],[type=radio])) { border: 1px solid #98a9b5; border-radius: .5rem; font: inherit; padding: .5rem 1rem; display: block; box-sizing:border-box; width:100%; min-height:3rem; margin-top:.5rem; }
  .projects :global(button) { font-size: .9rem; padding: .5rem 1rem; }
  form button, .projects :global(form > button) { min-height:3rem }
  @media(max-width:54rem) {
    .projects :global(section) { padding:1rem }
  }
  footer { margin-block:1.5rem 2rem; font-size:.8rem }
</style>
