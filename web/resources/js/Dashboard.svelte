<script lang="ts">
  type Props = {
    status: 'observed' | 'unsupported' | 'failed' | 'invalid'
    version: string | null
    build: string | null
  }
  let { status, version, build }: Props = $props()
</script>

<main>
  <header><strong>StackLens</strong> / This device</header>
  <h1>Local inventory</h1>
  <section>
    <h2>Operating system</h2>
    {#if status === 'observed'}
      <p><strong>macOS {version}</strong> · Build {build}</p>
    {:else if status === 'unsupported'}
      <p>OS inventory is available on macOS only.</p>
    {:else if status === 'invalid'}
      <p>The macOS version or build number could not be recognized.</p>
    {:else}
      <p>StackLens could not read the macOS release.</p>
    {/if}
    <small>Vulnerability and update checks have not run.</small>
  </section>
  <a href="/">Refresh inventory</a>
</main>

<style>
  :global(body) { margin: 0; background: #f5f7fa; color: #132637; font: 1rem/1.6 system-ui; }
  main { max-width: 46rem; margin: 8vh auto; padding: 0 6vw; }
  header, small { color: #485c6f; }
  header strong, a { color: #006859; }
  h1 { margin: 2rem 0 1rem; letter-spacing: -.04em; }
  section { background: white; padding: 1.5rem; border: 1px solid #d6dfe7; border-radius: .75rem; margin-bottom: 1rem; }
  h2 { font-size: 1rem; margin: 0; }
  p { font-size: 1.25rem; }
</style>
