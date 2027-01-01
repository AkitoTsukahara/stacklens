<script module lang="ts">
  export const labels = {
    open: 'Open', investigating: 'Investigating', planned: 'Planned',
    accepted: 'Risk accepted', false_positive: 'False positive', done: 'Done'
  } as const
  export type Entry = {
    scan: string, generation: string, path: string, advisory: string,
    status: keyof typeof labels, reason: string, review: string | null, due: boolean, at: number
  }
</script>

<script lang="ts">
  import { router } from '@inertiajs/svelte'
  let { scan, generation, path, advisory, latest }: {
    scan: string, generation: string, path: string, advisory: string, latest?: Entry
  } = $props()
  let status = $state<keyof typeof labels>('open')
  let reason = $state('')
  let review = $state('')
  let saving = $state(false)
  let feedback = $state('')

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (saving) return
    saving = true
    feedback = ''
    router.post('/decisions', {
      scan, generation, path, advisory, status, reason,
      review: status === 'accepted' ? review : null
    }, {
      preserveScroll: true,
      onSuccess: page => { feedback = String(page.props.decisionMessage ?? '') },
      onFinish: () => { saving = false }
    })
  }
</script>

<details>
  <summary>Decision · {labels[latest?.status ?? 'open']}{latest?.due ? ' · Review due' : ''}</summary>
  <p>{advisory} · {path}</p>
  {#if latest}
    <p>{latest.reason}{latest.review ? ' · Review ' + latest.review : ''}</p>
  {/if}
  <form onsubmit={submit}>
    <label>New decision
      <select bind:value={status}>
        {#each Object.entries(labels) as [value, title]}
          <option {value}>{title}</option>
        {/each}
      </select>
    </label>
    <label>Reason
      <textarea bind:value={reason} maxlength="1000" required={status === 'accepted'}></textarea>
    </label>
    {#if status === 'accepted'}
      <label>Future review date (UTC)<input type="date" bind:value={review} required /></label>
    {/if}
    <button disabled={saving}>Save decision</button>
    <span role="status">{feedback}</span>
  </form>
</details>

<style>
  details { margin-top: .6rem; border-left: 3px solid #d6dfe7; padding-left: .75rem; }
  summary { cursor: pointer; color: #006859; }
  p { overflow-wrap: anywhere; }
  form { display: grid; gap: .6rem; margin-bottom: 1rem; }
  select, textarea, input { box-sizing: border-box; display: block; width: 100%; font: inherit; padding: .5rem; border: 1px solid #98a9b5; border-radius: .4rem; background: white; color: inherit; }
  button { width: fit-content; padding: .6rem 1rem; border: none; border-radius: .5rem; font: inherit; color: white; background: #006859; cursor: pointer; }
</style>
