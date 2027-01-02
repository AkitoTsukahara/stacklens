<script lang="ts">
  import { locationLabel, tr, describe, language, switchLanguage } from './i18n.svelte'
  $effect(() => {
    document.documentElement.lang = language.code
    document.title = 'StackLens · ' + tr('Local inventory')
  })
  import Cooldown from './Cooldown.svelte'
  import { onMount, tick } from 'svelte'
  import DependencyOverview, {type Group} from './DependencyOverview.svelte'
  import PackageRisk from './PackageRisk.svelte'
  import Packages, {type PackageCheck} from './Packages.svelte'
  import GitHub, {type Repo} from './GitHub.svelte'
  import ImpactView, {type Impact} from './Impact.svelte'
  import Projects, { type Project } from './Projects.svelte'
  import Rechecks, { type Recheck } from './Rechecks.svelte'
  import Decision, { labels, type Entry, type PackageEntry, type Draft } from './Decision.svelte'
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
  type Release = { version: string, builds: string[] }
  type Checks = {
    impact: Impact
    packages: PackageCheck[] | null
    overview: Group[]
    os: { incomplete: boolean, reason: string, sameSeries: Release | null, migration: Release | null } | null
    epssDate: string | null
    kevDate: string | null
    cooldown?: { days:number, bypass:boolean, unavailable:boolean }
    deferred?: Checks['priorities']
    priorities: {
      timing?: 'ready' | 'security' | 'hold' | 'unknown'
      until?: number | null
      package: number | null,
      name: string, path: string, kind: string, reason: string, source: string,
      severity: string | null, advisory: string | null
    }[]
    versions: Record<'brew' | 'phar', string[] | null>
    decisions: Entry[] | null
    packageDecisions: PackageEntry[] | null
    rechecks: Recheck[] | null
    checkedAt: number
    runtimes: {
      name: string, version: string | null, path: string, series: string | null, status: string,
      source: 'php' | 'node', transition: string | null, end: string | null
    }[]
    sources: {
      id: string, title: string, url: string, attemptedAt: number | null,
      syncedAt: number | null, stale: boolean, error: string | null, generation: string | null
    }[]
    composer: {
      path: string, scan: string, generation: string | null, status: string, reason: string,
      guidance: { source: 'brew' | 'phar', command: string | null, url: string, steps: string } | null
      findings: {
        id: string, aliases: string[], url: string,
        cvss: number | null, updated: string | null,
        evidence: { cve: string, epss: number | null, listedOn: string | null }[],
        start: string | null, end: string | null, fixed: string | null
      }[]
    }[]
  }
  type Props = {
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
  let { repositories, githubMessage, projects, projectError, status, checks, syncFailed, saveFailed, attemptedAt, observedAt, version, build, composer, comparison, groups }: Props = $props()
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
    p.latest && (latest === null || latest < p.latest.at) ? p.latest.at : latest, null) ?? null)

  let packageList = $state<Packages>()
  const lockGaps = $derived(!projects || projects.some(p=>p.active && p.latest?.locks.some(l=>l.incomplete)))
  const incompletePackages = $derived(!checks?.packages || checks.packages.some(p=>!p.inactive && !p.complete))
  const showReview = $derived(checks && (attemptedAt !== null || checks.priorities.length > 0 || !!checks.deferred?.length))
  function position(p:PackageCheck | PackageEntry){
    return JSON.stringify([p.source,p.name,p.scope,p.position])
  }
  function observation(p:PackageCheck){
    return JSON.stringify([position(p),p.version,p.scan,p.generation])
  }
  function latestPackage(p:PackageCheck,id:string) {
    return checks?.packageDecisions?.find(e=>e.advisory===id && position(e)===position(p))
  }
  let selected = $state.raw<{key:string, advisory:string, button:HTMLButtonElement} | null>(null)
  const chosen = $derived(selected ? checks?.packages?.find(p=>!p.inactive && observation(p)===selected?.key) : null)
  const finding = $derived(chosen?.risks.find(r=>r.id===selected?.advisory))
  async function inspect(row:number,advisory:string,button:HTMLButtonElement) {
    const p=checks?.packages?.[row]
    if (!p) return
    await inspectPackage(p,advisory,button)
  }
  async function inspectPackage(p:PackageCheck,advisory:string,button:HTMLButtonElement) {
    selected={key:observation(p),advisory,button}
    await tick()
    reveal('dependency-detail')
  }
  async function backToList(){
    const button=selected?.button
    selected=null
    await tick()
    if (!button?.isConnected) return reveal('dependencies')
    const details=button.closest('details')
    if(details) details.open=true
    button.focus({preventScroll:true})
    button.scrollIntoView({block:'center'})
  }
  const missingSources = $derived.by(() => {
    const relevant = new Set<string>(checks?.runtimes.map(r => r.source))
    if (observedAt !== null) relevant.add('macos')
    if (checkedCopies.length) relevant.add('composer')
    return checks?.sources.filter(s => relevant.has(s.id) &&
      (s.syncedAt === null || s.stale || s.error)) ?? []
  })
  const gaps = $derived([
    ...(lockGaps || incompletePackages ? [['packages','Package coverage']] : []),
    ...((status !== 'observed' || checks?.os?.incomplete) ? [['os','macOS release']] : []),
    ...(composer?.gaps.length || checkedCopies.some(c => !c.check || !['Affected','Checked · no matches'].includes(c.check.status))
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

  function reveal(id: string) {
    const target = document.getElementById(id)
    if (!target) return
    const details = target.closest('details')
    if (details) details.open = true
    target.focus({preventScroll: true})
    target.scrollIntoView()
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

  let destination: HTMLSelectElement

  onMount(() => {
    if (location.hash === '#changes') {
      // Inertia restores the saved scroll position on its first frame after reload.
      let frame = requestAnimationFrame(() => { frame = requestAnimationFrame(showComparison) })
      function showComparison() {
        reveal('changes')
      }
      return () => cancelAnimationFrame(frame)
    }
  })

  function sync(id: string) {
    if (syncing || scanning) return
    syncing = id
    router.post('/sync/' + id, {}, {
      preserveScroll: true,
      onFinish: async () => {
        syncing = null
        await tick()
        // Priority rows above the source can change height during a refresh.
        const row = document.getElementById('source-' + id)
        row?.querySelector('button')?.focus({preventScroll: true})
        row?.scrollIntoView({block: 'nearest'})
      },
    })
  }

  function scan() {
    if (scanning) return
    scanning = true
    router.post('/scans', {}, { onFinish: () => { scanning = false } })
  }
</script>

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

{#snippet priority(item: Checks['priorities'][number], detail: string | null)}
  <li>
    {#if item.timing === 'security'}
      <p class="warning"><strong>{tr('Security alert · Review now')}</strong></p>
    {:else if item.timing === 'hold' && item.until}
      <p>{tr('Waiting until')} {formatTime(item.until)}</p>
    {:else if item.timing === 'unknown'}
      <p>{tr('Release date unknown · Verify with the publisher')}</p>
    {/if}
    <strong>{describe(item.kind)}</strong> · {item.name} {item.advisory ?? ''}
    {#if item.path}<code>{item.path}</code>{/if}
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
    {#if item.package != null && item.advisory}
      <button class="review" type="button" onclick={e=>inspect(item.package!,item.advisory!,e.currentTarget)}>{tr('Review details')}</button>
    {:else if detail}
      <button class="review" type="button" onclick={e => review(detail, e.currentTarget)}>{tr('Review details')}</button>
    {:else}
      <small>{tr('Details unavailable for this scan.')}</small>
    {/if}
  </li>
{/snippet}

<header>
  <svg width="26" height="26" viewBox="0 0 26 26" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true">
    <path d="M2 8 13 2l11 6-11 6z" fill="#dcf5ea"/><path d="m2 13 11 6 11-6M2 18l11 6 11-6"/>
  </svg>
  <strong>StackLens</strong>
  <span>{tr('This device')}</span>
  <nav aria-label="{tr('Dashboard sections')}">
    <select aria-label="{tr('Jump to section')}" bind:this={destination}>
      <option value="top">{tr('Local inventory')}</option>
      {#if checks}<option value="dependencies">{tr('Dependency vulnerabilities')}</option>{/if}
      {#if showReview}<option value="review">{tr('What to review first')}</option>{/if}
      <option value="os">{tr('Operating system')}</option>
      {#if checks}<option value="impact">{tr('Impact by product')}</option>{/if}
      <option value="projects">{tr('Local projects')}</option>
      <option value="github">{tr('GitHub · optional')}</option>
      {#if checks}<option value="packages">{tr('Package checks')}</option>{/if}
      {#if checks}<option value="sources">{tr('Public data')}</option>{/if}
      <option value="composer">Composer</option>
      {#if checks?.rechecks?.length}<option value="rechecks">{tr('Recheck history')}</option>{/if}
      {#if checks?.packageDecisions?.length}<option value="package-history">{tr('Package decisions')}</option>{/if}
      {#if checks?.decisions?.length}<option value="decisions">{tr('Decision history')}</option>{/if}
      {#if checks?.runtimes.length}<option value="runtimes">{tr('Runtime support')}</option>{/if}
      {#if groups.length}<option value="inventory">{tr('Installed packages')}</option>{/if}
      {#if comparison}<option value="changes">{tr('Package changes')}</option>{/if}
      {#if comparison && comparison.state !== 'unreadable'}<option value="export">{tr('Export SBOM')}</option>{/if}
    </select>
    <button type="button" onclick={() => reveal(destination.value)}>{tr('Go')}</button>
  </nav>
  <button type="button" class="language" onclick={switchLanguage} lang={language.code === 'ja' ? 'en' : 'ja'}>
    {language.code === 'ja' ? 'English' : '日本語'}
  </button>
</header>
<main>
  <div class="title">
    <div>
      <h1 id="top" tabindex="-1">{tr('Local inventory')}</h1>
      {#if attemptedAt !== null}
        <small>{tr('Last device scan ·')} {formatTime(attemptedAt)}</small>
      {:else if status === 'empty'}
        <small>{tr('No device scans yet. Results stay on this Mac.')}</small>
      {/if}
      {#if latestProject !== null}
        <p><small><a href="#projects">{tr('Last project scan')}</a> · {formatTime(latestProject)}</small></p>
      {:else if projects?.length}
        <p><small><a href="#projects">{tr('No project scans yet')}</a></small></p>
      {/if}
    </div>
    <button type="button" onclick={scan} disabled={scanning || !!syncing}>
      {scanning ? tr('Scanning…') : tr('Scan this Mac')}
    </button>
  </div>
  {#if newIssues}
    <button type="button" class="review" onclick={()=>reveal('github')}>{tr('New GitHub issues at last fetch')} · {newIssues}</button>
  {/if}
  <details class="privacy">
    <summary>{tr('What does StackLens scan and share?')}</summary>
    <p>{tr('Device scans check macOS, Homebrew, Composer and global npm locations, including configured paths. Projects are scanned separately in folders you select. StackLens never runs the tools or scripts it finds.')}</p>
    <p>{tr('Scan results stay on this Mac. The developer does not collect or reuse them. Paths, versions and decisions (including package notes and review dates) are stored in a plain-text database under')} <code>~/Library/Application Support/StackLens</code></p>
    <p>{tr('Sync contacts the selected public feed without uploading your inventory. Optional GitHub requests send the selected repository and your token to GitHub for that request. Review private package names before sharing an SBOM.')}</p>
    <p>{tr('Use a trusted personal Mac. Other local processes can access the dashboard. Do not forward the port. To report an issue privately, see the security policy.')}</p>
  </details>
  {#if checks?.cooldown}<Cooldown policy={checks.cooldown} />{/if}
  <div class="policies">
    <a href="/privacy.html" hreflang="ja" target="_blank" rel="noopener noreferrer">{tr('Privacy policy')}</a>
    <a href="/security.html" hreflang="ja" target="_blank" rel="noopener noreferrer">{tr('Security policy')}</a>
    <small>{tr('Offline ·')} <span lang="ja">日本語</span></small>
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
  <div aria-live="polite">
    {#if checks}
      <DependencyOverview groups={checks.overview ?? []} packages={checks.packages} context={checks}
        {inspect} {lockGaps} incomplete={()=>packageList?.showIncomplete()} />
    {/if}
    {#if selected && chosen && finding && checks}
      <section class="selected">
        <h2 id="dependency-detail" tabindex="-1">{chosen.name} {chosen.version}</h2>
        <code>{locationLabel(chosen.scope)} · {chosen.position}</code>
        <p>{finding.id} · {@render sourceLink(chosen.source,tr('Source and last sync'))}</p>
        <PackageRisk risk={finding} context={checks}/>
        {#if chosen.reason}<p class="warning">{tr('Additional ranges could not be evaluated.')}</p>{/if}
        {#if checks.packageDecisions === null}
          <p role="alert">{tr('Package decision history unavailable. Saving disabled.')}</p>
        {:else if chosen.generation && chosen.scan && chosen.version}
          {#key JSON.stringify([selected.key,finding.id])}
            <Decision scan={chosen.scan} generation={chosen.generation} advisory={finding.id}
              dependency={{source:chosen.source,name:chosen.name,scope:chosen.scope,position:chosen.position,version:chosen.version}}
              path={[chosen.source,chosen.name,chosen.version,chosen.scope,chosen.position].join(' · ')}
              onRejected={recover} latest={latestPackage(chosen,finding.id)}/>
          {/key}
          {#if checks.packageDecisions?.length}<p><a href="#package-history">{tr('Package decisions')}</a></p>{/if}
        {/if}
        <button class="review" onclick={backToList}>{tr('Back to list')}</button>
      </section>
    {/if}
    {#if checks && showReview}
      <section>
        <h2 id="review" tabindex="-1">{tr('What to review first')}</h2>
        <small>{tr('Known exploitation first, then end of life, other security fixes and routine updates. Use and external exposure are unknown. PATH order does not prove use.')}</small>
        {#if !checks.priorities.length}
          {#if missingSources.length || gaps.length}
            <p class="warning">{checks.deferred?.length ? tr('Assessment incomplete. Check the deferred items below.') : tr('No candidates yet · Assessment incomplete.')}</p>
            {#if missingSources.length}
              <p>{tr('Review the sources below and choose Sync to update them.')}</p>
              {#each missingSources as s}
                <p>{@render sourceLink(s.id,s.title)} · {s.syncedAt !== null ? tr('Using saved data') : s.error ? tr('No usable copy') : tr('Never synced')}</p>
              {/each}
            {/if}
            {#each gaps as [id, title]}
              <p><a href={'#'+id}>{tr('Check')} {describe(title)}</a></p>
            {/each}
          {:else if checks.deferred?.length}
            <p>{tr('No additional prompts. Check the deferred items below.')}</p>
          {:else}
            <p>{tr('No priority candidates for the observed versions in the saved data.')}</p>
          {/if}
        {:else}
          <ol>
            {#each checks.priorities.slice(0, 3) as item}
              {@render priority(item, detailFor(item))}
            {/each}
          </ol>
          {#if checks.priorities.length > 3}
            <details>
              <summary>{tr('Show')} {checks.priorities.length - 3} {tr('more')}</summary>
              <ol start="4">
                {#each checks.priorities.slice(3) as item}
                  {@render priority(item, detailFor(item))}
                {/each}
              </ol>
            </details>
          {/if}
        {/if}
        {#if checks.deferred?.length}
          <details class="deferred">
            <summary>{tr('Waiting or missing a release date')} · {checks.deferred.length}</summary>
            <small>{tr('Refresh to recheck release dates.')}</small>
            <ol>
              {#each checks.deferred as item}
                {@render priority(item, detailFor(item))}
              {/each}
            </ol>
          </details>
        {/if}
      </section>
    {/if}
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
    <div class="projects">
      {#if checks}<ImpactView impact={checks.impact} />{/if}
      <Projects {projects} {projectError} />
      <GitHub {repositories} {githubMessage} />
      {#if checks}<Packages inspect={inspectPackage} bind:this={packageList} context={checks} {projects} packages={checks.packages} />{/if}
    </div>
    {#if syncFailed}
      <p role="alert">{tr('Could not save the sync attempt. Check database access.')}</p>
    {/if}
    {#if checks}
      <section>
        <h2 id="sources" tabindex="-1">{tr('Public data')}</h2>
        <small>{tr('Sync downloads the selected public feed. Your inventory stays on this Mac.')}</small>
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
                <summary>{tr('Update this copy ·')} {check.guidance.source === 'brew' ? 'Homebrew' : tr('Manual PHAR')}</summary>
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
    {#if checks?.rechecks === null}
      <p role="alert">{tr('Could not verify the history of earlier findings.')}</p>
    {:else if checks?.rechecks.length}
      <section>
        <h2 id="rechecks" tabindex="-1">{tr('Recheck history')}</h2>
        <small>{@render sourceLink('composer', tr('Composer advisories and last sync'))}</small>
        <Rechecks rechecks={checks.rechecks} decisions={checks.decisions} />
      </section>
    {/if}
    {#if checks?.packageDecisions === null}
      <p role="alert">{tr('Package decision history is unreadable.')}</p>
    {:else if checks?.packageDecisions?.length}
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
    {#if checks?.decisions === null}
      <p role="alert">{tr('Decision history is unreadable.')}</p>
    {:else if checks?.decisions.length}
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
    {#if comparison && comparison.state !== 'unreadable'}
      <section>
        <h2 id="export" tabindex="-1">{tr('Export SBOM')}</h2>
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
  :global(body) { margin: 0; background: #f5f7fa; color: #162a38; font: 1rem/1.55 system-ui; }
  main, header { max-width: 48rem; margin: auto; padding: 0 6vw; }
  header, .title, .summary { display: flex; align-items: center; gap: .7rem; flex-wrap: wrap; }
  :global(html) { scroll-padding-top: 5.5rem; }
  header { position: sticky; top: 0; z-index: 2; background: #f5f7fa; padding-block: .7rem; color: #006859; border-bottom: 1px solid #d6dfe7; flex-wrap: nowrap; }
  nav { margin-left: auto; display: flex; align-items: center; gap: .4rem; min-width: 0; font-size: .9rem; }
  nav select { min-width: 0; margin: 0; padding: .5rem; }
  .language { background: white; color: #006859; border: 1px solid #92bdb3; white-space: nowrap; }
  @media(max-width: 44rem) {
    :global(html) { scroll-padding-top: 8rem; }
    header { flex-wrap: wrap; }
    nav { order: 1; width: 100%; }
    nav select { flex: 1; }
    .language { margin-left: auto; }
  }
  .language, nav button { white-space: nowrap; padding: .5rem .8rem; }
  .review { margin-top: .4rem; font-size: .85rem; padding: .4rem .8rem; }
  @media (max-width: 40rem) {
    header span { display: none; }
    header { padding-inline: 3vw; gap: .4rem; }
    section, .projects :global(section) { padding: 1rem; }
  }
  @media (max-width: 24rem) { header svg { display: none; } }
  header strong { font-size: 1.1rem; }
  header span { padding-left: .9rem; border-left: 1px solid #ced8e0; }
  ol { margin-bottom: 0; padding-left: 1.5rem; }
  li { overflow-wrap: anywhere; margin-top: .85rem; }
  li::marker { color: #006859; font-weight: 700; }
  li small, .projects :global(li small) { display: block; }
  .source { justify-content: space-between; }
  .selected {overflow-wrap:anywhere;border-left:4px solid #006859}
  .warning { color: #913909; }
  .title { justify-content: space-between; margin: 1.6rem 0 .5rem; gap: 1rem; }
  .notes { white-space: pre-wrap; }
  .privacy { color: #405564; }
  .policies { display: flex; flex-wrap: wrap; align-items: baseline; gap: .3rem 1rem; margin: .45rem 0 1.4rem; color: #006859; font-size: .9rem; }
  .policies a { text-underline-offset: .2em; }
  .privacy summary { font-weight: 600; }
  .privacy p { margin-top: .75rem; }
  h1, h2, .projects :global(h2) { margin: 0; line-height: 1.3; }
  h1 { font-size: 2rem; letter-spacing: -.04em; margin-bottom: .3rem; }
  h2, .projects :global(h2) { font-size: 1.1rem; }
  section, .projects :global(section) { background: white; padding: 1.4rem; border: 1px solid #d6dfe7; border-radius: .8rem; margin-bottom: 1rem; }
  article, .projects :global(article) { border-top: 1px solid #e3e8ed; margin-top: 1rem; padding: 1rem 0 .6rem; }
  header span, small, footer, .projects :global(small) { font-size: .875rem; color: #526574; }
  p, .projects :global(p) { margin: .45rem 0 0; overflow-wrap: anywhere; }
  code, .projects :global(code) { display: block; font-size: .875rem; color: #405564; overflow-wrap: anywhere; margin-top: .2rem; }
  details, .projects :global(details) { margin-top: .65rem; font-size: .9rem; }
  summary, .projects :global(summary) { cursor: pointer; color: #006859; width: fit-content; }
  input { box-sizing: border-box; width: 100%; margin-top: 1rem; border-radius: .5rem; padding: .68rem; border: 1px solid #98a9b5; font: inherit; }
  .collection { border-top: 1px solid #e3e8ed; padding-top: .65rem; overflow-wrap: anywhere; }
  .collection > summary { font-size: 1rem; font-weight: 600; }
  .package { margin-left: 1rem; }
  .package span { color: #405564; padding-left: .5rem; }
  .badge { background: #dcf5ea; color: #00564b; padding: .15rem .55rem; font-size: .78rem; border-radius: .3rem; font-weight: 600; }
  .gaps, [role=alert], .projects :global([role=alert]) { padding: 1rem; color: #7c370d; background: #fff4e2; border-radius: .5rem; margin-block: 1rem; }
  form, .projects :global(form) { display: flex; flex-wrap: wrap; gap: .7rem; align-items: end; margin: 1rem 0; }
  label, .projects :global(label) { flex: 1 1 14rem; min-width: 0; color: #405564; font-size: .9rem; }
  select { display: block; font: inherit; color: #162a38; background: white; width: 100%; margin-top: .3rem; padding: .75rem .4rem; border: 1px solid #98a9b5; border-radius: .5rem; }
  a { color: inherit; }
  button, .projects :global(button) { font: inherit; font-weight: 600; background: #006859; color: white; border: 0; border-radius: .5rem; padding: .65rem 1rem; cursor: pointer; }
  button:hover, .projects :global(button:hover) { background: #004d41; }
  button:disabled, .projects :global(button:disabled) { cursor: wait; opacity: .7; }
  .projects :global(input:not([type=checkbox],[type=radio])) { border: 1px solid #98a9b5; border-radius: .5rem; font: inherit; padding: .6rem; display: block; box-sizing: border-box; max-width: 100%; }
  .projects :global(button) { font-size: .9rem; padding: .58rem .85rem; }
  footer { margin: 1.5rem 0 3rem; }
</style>
