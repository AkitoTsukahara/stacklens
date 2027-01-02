<script lang="ts">
  import { language, tr } from './i18n.svelte'
  import { needsFeed } from './checks'
  import type { PackageCheck } from './Packages.svelte'

  let { rows, inspect }: { rows: PackageCheck[], inspect?: () => void } = $props()

  // The server assigns one reason per incomplete observation, even when it also has a hit.
  const groups = $derived.by(() => {
    const counts = new Map<string, {source:string, reason:PackageCheck['reason'], count:number}>()
    for (const {source,reason} of rows) {
      const key = source + ':' + reason
      const group = counts.get(key)
      if (group) group.count++
      else counts.set(key, {source,reason,count:1})
    }
    return [...counts.values()].sort((a,b) => b.count - a.count)
  })
</script>

{#if rows.length}
  <div class="package-gaps">
    {#if inspect}
      <button type="button" onclick={inspect}>{rows.length} {tr('unverified or incomplete')} {language.code==='en' ? (rows.length===1?'entry':'entries') : ''}</button>
    {/if}
    <small>{tr('These counts are package entries by location, not vulnerabilities.')}</small>
    {#each groups as {source,reason,count}}
      <div class="gap-row">
        <span><strong>{source} · {count}{language.code==='ja' ? ' 件' : ''}</strong> ·
          {#if reason==='notSynced'}{tr('Advisory data has not been synced')}
          {:else if reason==='unavailable'}{tr('Sync failed and no saved data is available')}
          {:else if reason==='version'}{tr('Version missing or unsupported')}
          {:else if reason==='identity'}{tr('Package could not be identified')}
          {:else if reason==='ranges'}{tr('Some affected versions could not be determined')}
          {:else}{tr('Unverified')}{/if}
        </span>
        {#if needsFeed({reason})}
          <a href={'#source-'+source}>{#if language.code==='ja'}{source} {tr('Open sync settings')}{:else if inspect}{tr('Check')} {source} {tr('sync')}{:else}{tr('Review')} {source} {tr('sync')}{/if}</a>
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .package-gaps { display:grid; gap:.5rem; width:100%; min-width:0; margin-block:.5rem; overflow-wrap:anywhere }
  .gap-row { display:flex; flex-wrap:wrap; align-items:baseline; gap:.5rem 1rem }
  small { font-size:.875rem }
  a, button { font:inherit; font-weight:600; color:#005c50; text-decoration:underline; text-underline-offset:.2em }
  button, button:hover { cursor:pointer; text-align:start; background:none; padding:0; border:none; justify-self:start }
</style>
