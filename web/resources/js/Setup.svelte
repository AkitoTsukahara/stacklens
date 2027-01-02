<script lang="ts">
  import type {Checks} from './checks'
  import {tr,describe} from './i18n.svelte'
  let {checks,observed,busy,sync,failed}:{
    checks:Checks,observed:boolean,busy:boolean,sync:()=>void,failed:boolean
  }=$props()
  const feed=$derived(checks.sources.find(s=>s.id==='macos'))
  const ready=$derived(observed && feed?.syncedAt!=null && !!checks.os && !checks.os.incomplete)
  const retry=$derived(failed || !!feed?.error)
  const complete=$derived(ready && !retry && !feed?.stale)
</script>
<section class="setup">
  <details open={!complete}>
    <summary id="setup">{tr('Initial setup')} · {complete?tr('Setup complete'):observed?'1 / 2':'0 / 2'}</summary>
    <progress max="2" value={complete?2:observed?1:0} aria-label={tr('Initial setup')}></progress>
    <div class="step"><strong>{observed?'✓':'1.'} {tr('Device scan')}</strong>
      <small>{observed?tr('Scan recorded'):tr('Local scan')}</small>
    </div>
    <div class="step">
      <strong>{complete?'✓':'2.'} {tr('Check for macOS updates')}</strong>
      {#if observed && feed && !complete}
        {#if retry || feed.stale || feed.syncedAt==null}
          <button disabled={busy} onclick={sync}>{busy?tr('Syncing…'):tr('Sync macOS data')}</button>
        {:else}
          <a href="#os">{tr('Review the installed build')}</a>
        {/if}
      {:else if complete}<a href="#os">{tr('Operating system')} →</a>{/if}
    </div>
    <small aria-live="polite">
      {#if observed && retry}{tr('Sync failed')} · {feed?.syncedAt!=null?tr('Using saved data'):tr('No usable copy')}
      {:else if observed && feed?.stale}{tr('Stale feed')}
      {:else if observed && checks.os && feed?.syncedAt!=null}{describe(checks.os.reason)}
      {:else}{tr('Online · manual')} · {tr('Download release data without sending your inventory.')}{/if}
    </small>
    <div class="step">
      <a href="#projects">{tr('Local projects')} →</a>
      <a href="#github">{tr('GitHub · optional')}</a>
    </div>
  </details>
  <a href="https://akitotsukahara.github.io/stacklens/docs/setup.html" target="_blank" rel="noopener noreferrer">{tr('Setup guide')} ↗</a>
</section>
<style>
  .setup{background:white;border:1px solid var(--line);border-radius:1rem;padding:1rem;margin-bottom:1.5rem}
  summary{cursor:pointer;font-weight:650;scroll-margin-top:6rem}
  :global(.start) .setup{border:0;border-block:1px solid var(--line);border-radius:0;padding-inline:0;margin-top:1rem}
  progress{display:block;width:100%;height:.5rem;margin-block:1rem;accent-color:#006859;border:0;appearance:none}
  progress::-webkit-progress-bar{background:#e4eeeb;border-radius:.5rem}
  progress::-webkit-progress-value{background:#006859;border-radius:.5rem}
  .step{display:flex;gap:.5rem 1rem;align-items:center;flex-wrap:wrap;justify-content:space-between;margin-block:1rem .5rem}
  small{color:#405564}
  a{color:#006859}
  .setup>a{display:inline-block;margin-top:1rem;font-size:.875rem}
  button{border:0;border-radius:.5rem;padding:.5rem 1rem;min-height:2.5rem;color:white;background:#006859;cursor:pointer;font:inherit}
  button:hover{background:#004d41}
  button:disabled{opacity:.7;cursor:wait}
</style>
