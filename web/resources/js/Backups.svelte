<script lang="ts">
  import { router } from '@inertiajs/svelte'
  import { tr, language } from './i18n.svelte'
  let { data }: {data:{packaged:boolean,ids:string[]}|null} = $props()
  let busy = $state(false)
  let result = $state('')
  let selected = $derived(data?.ids[0])
  function save() {
    if (busy) return
    busy = true
    result = ''
    router.post('/backups', {}, {
      preserveScroll:true, preserveState:true, preserveUrl:true,
      onSuccess: page => { result = String(page.props.backupResult ?? 'failed') },
      onError: () => { result = 'failed' },
      onFinish: () => { busy = false },
    })
  }
</script>

<div class="backups">
  <h3>{tr('Backup and restore')}</h3>
  {#if data}
    <p>{tr('Save history, settings and the app key on this Mac. Backups are not encrypted. Keep them private and copy the entire backup folder to a secure drive.')}</p>
    <code>{data.packaged ? '~/Library/Application Support/StackLens Backups' : 'web/storage/backups'}</code>
    <button type="button" onclick={save} disabled={busy}>{busy ? tr('Saving backup…') : tr('Create backup')}</button>
    <div role="status">
      {#if result === 'empty'}{tr('No saved data yet. Scan this Mac first.')}
      {:else if result === 'failed'}{tr('Could not save. Check free space and folder permissions, then retry.')}
      {:else if result}{tr('Backup saved')} · {result}{/if}
    </div>
    {#if data.ids.length}
      <label>{tr('Restore point')}
        <select bind:value={selected}>
          {#each data.ids as id}
            <option value={id}>{new Date(Number(id.split('-')[1])*1000).toLocaleString(language.code)} · {id}</option>
          {/each}
        </select>
      </label>
      <details>
        <summary>{tr('How to restore')}</summary>
        <p>{tr('This replaces your current data after saving a safety copy. Check the selected date. In Terminal, stop StackLens with Ctrl+C, run this command, then restart and check your history.')}</p>
        <code>{(data.packaged ? 'stacklens' : './target/debug/stacklens') + ' restore ' + selected + ' --confirm'}</code>
      </details>
    {:else}<p>{tr('No backups yet.')}</p>{/if}
  {:else}
    <p role="alert">{tr('Backups unavailable. Check the data folder and permissions.')}</p>
  {/if}
</div>

<style>
  .backups { display:grid; gap:1rem; min-width:0; margin:1.5rem 0; overflow-wrap:anywhere; grid-template-columns:minmax(0,1fr) }
  p,h3 { margin:0 }
  code { display:block; padding:1rem; background:#f3f7f6; border-radius:.5rem; user-select:all }
  button { justify-self:start; border:0; border-radius:.5rem; padding:.5rem 1rem; color:white; background:#006859; cursor:pointer; font:inherit }
  button:disabled { opacity:.6 }
  label { display:grid; gap:.5rem; grid-template-columns:minmax(0,1fr) }
  select { padding:.5rem; max-width:100%; font:inherit }
  summary { cursor:pointer; color:#006859 }
  details p { margin:1rem 0 }
  [role=status]:empty { display:none }
</style>
