<script lang="ts">
  import { router } from '@inertiajs/svelte'

  type Props = {
    status: 'empty' | 'observed' | 'unsupported' | 'failed' | 'invalid' | 'unreadable'
    saveFailed: boolean
    attemptedAt: number | null
    observedAt: number | null
    version: string | null
    build: string | null
  }
  let { status, saveFailed, attemptedAt, observedAt, version, build }: Props = $props()
  let scanning = $state(false)
  const formatTime = (seconds: number) => new Date(seconds * 1000).toLocaleString()

  function scan() {
    if (scanning) return
    scanning = true
    router.post('/scans', {}, { onFinish: () => { scanning = false } })
  }
</script>

<main>
  <header><strong>StackLens</strong> / This device</header>
  <h1>Local inventory</h1>
  {#if saveFailed}
    <p role="alert">The scan could not be saved. Check access to the local database and try again.</p>
  {/if}
  <section aria-live="polite">
    <h2>Operating system</h2>
    {#if status === 'empty'}
      <p>No scans yet.</p>
    {:else if status === 'unreadable'}
      <p role="alert">StackLens could not read the scan history.</p>
    {:else if status === 'unsupported'}
      <p>OS inventory is available on macOS only.</p>
    {:else if status === 'invalid'}
      <p>The macOS version or build number could not be recognized.</p>
    {:else if status === 'failed'}
      <p>StackLens could not read the macOS release.</p>
    {/if}
    {#if attemptedAt !== null}
      <small>Last scan · {formatTime(attemptedAt)}</small>
    {/if}
    {#if observedAt !== null}
      {#if status !== 'observed'}
        <h3>Last successful scan · {formatTime(observedAt)}</h3>
      {/if}
      <p><strong>macOS {version}</strong> · Build {build}</p>
    {/if}
    <small>Vulnerability and update checks have not run.</small>
  </section>
  <small>Scans macOS, Homebrew Composer and local Composer PHARs. Results stay on this Mac.</small>
  <button type="button" onclick={scan} disabled={scanning}>
    {scanning ? 'Scanning…' : 'Scan this Mac'}
  </button>
</main>

<style>
  :global(body) { margin: 0; background: #f5f7fa; color: #132637; font: 1rem/1.6 system-ui; }
  main { max-width: 46rem; margin: 8vh auto; padding: 0 6vw; }
  header, small, h3 { color: #485c6f; }
  header strong { color: #006859; }
  h1 { font-size: 2rem; margin: 1.5rem 0 1rem; letter-spacing: -.04em; }
  section { background: white; padding: 1.5rem; border: 1px solid #d6dfe7; border-radius: .75rem; margin-bottom: 1rem; }
  h2 { font-size: 1rem; margin: 0; }
  h3 { font-size: .9rem; margin: 1rem 0 0; }
  p { font-size: 1.25rem; margin: .5rem 0; }
  small { display: block; margin-top: .5rem; }
  [role=alert] { color: #962e18; font-size: 1rem; }
  button { margin-top: .75rem; font: inherit; font-weight: 600; background: #006859; color: white; border: 0; border-radius: .45rem; padding: .65rem 1rem; cursor: pointer; }
  button:hover { background: #004d41; }
  button:disabled { cursor: wait; opacity: .7; }
</style>
