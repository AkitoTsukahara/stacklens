<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tr } from './i18n.svelte'

  let { subject, id, count, children }: {
    subject: string, id?: string, count?: number, children: Snippet
  } = $props()
  let open = $state(false)
  let trigger: HTMLButtonElement

  function show(dialog: HTMLDialogElement) {
    // Explicit links to other categories may change the hash. Opening and closing never do.
    const leave = () => dialog.close()
    const onClick = (event: MouseEvent) => {
      if (event.target === dialog && event.clientX < dialog.getBoundingClientRect().left) leave()
      if (event.target instanceof Element && event.target.closest('a[href^="#"]') &&
        !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey) leave()
    }
    // Make keyboard and pointer activations restore the same focus on native close.
    trigger.focus({preventScroll:true})
    dialog.showModal()
    window.addEventListener('hashchange', leave, true)
    dialog.addEventListener('click', onClick)
    return () => {
      window.removeEventListener('hashchange', leave, true)
      dialog.removeEventListener('click', onClick)
      dialog.close()
    }
  }

</script>

<button type="button" class="review-findings" {id} bind:this={trigger} aria-haspopup="dialog" onclick={() => open = true}>
  {tr('Review findings')}{#if count} · {count}{/if}
</button>
{#if open}
  <dialog class="findings" aria-label={tr('Review findings')+' · '+subject} {@attach show} onclose={() => open=false}>
    <header>
      <div><h2>{tr('Review findings')}</h2><strong>{subject}</strong></div>
      <button type="button" class="close" onclick={e => e.currentTarget.closest('dialog')?.close()}>{tr('Close')}</button>
    </header>
    <div class="content">{@render children()}</div>
  </dialog>
{/if}

<style>
  :global(html:has(dialog.findings[open])) { overflow:hidden }
  button.review-findings, button.close {
    display:inline-flex; justify-content:center; align-items:center; min-height:2.5rem;
    font:inherit; font-weight:600; background:#006859; color:white; border:0;
    border-radius:.5rem; padding:.5rem 1rem; cursor:pointer; scroll-margin-top:6rem
  }
  button.review-findings:hover { background:#004d41 }
  dialog.findings {
    box-sizing:border-box; position:fixed; inset:0 0 0 auto; margin:0; border:0; padding:0;
    width:min(44rem,100%); max-width:100%; height:100dvh; max-height:100%;
    background:white; color:#203342; box-shadow:-8px 0 32px #0f283325;
    font-size:1rem; text-align:left; overflow:hidden; overflow-wrap:anywhere
  }
  dialog[open] { display:flex; flex-direction:column }
  dialog::backdrop { background:#11283659 }
  header { display:flex; align-items:flex-start; justify-content:space-between; gap:1rem;
    padding:1.5rem; border-bottom:1px solid #d6dfe7; background:#f4f8fa }
  header h2 { margin:0 0 .5rem; font-size:1.125rem }
  strong { display:block; font-size:.875rem; color:#405564; max-height:20dvh; overflow:auto }
  dialog.findings button.close { flex:none; background:white; color:#005c50; border:1px solid #a0b2be }
  dialog.findings button.close:hover { background:#daeee8 }
  .content { padding:1.5rem; overflow:auto; overscroll-behavior:contain }
  @media (max-width:40rem) { header,.content { padding:1rem } }
  @media (prefers-reduced-motion:no-preference) {
    dialog[open] { animation:slide-in .18s ease-out }
  }
  @keyframes slide-in { from { transform:translateX(100%) } }
</style>
