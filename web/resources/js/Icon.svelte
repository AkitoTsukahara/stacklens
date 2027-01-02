<script lang="ts">
  const paths = {
    book: 'M12 6Q7 3 2 5v15q5-2 10 1 5-3 10-1V5q-5-2-10 1v15',
    menu: 'M3 5h18M3 12h18M3 19h18',
    close: 'M5 5l14 14M5 19 19 5',
    list: 'M9 5h12M9 12h12M9 19h12M3 5h1M3 12h1M3 19h1',
    settings: 'M3 7h4m6 0h8M3 17h10m6 0h2 M13 7a3 3 0 1 1-6 0 3 3 0 0 1 6 0 M19 17a3 3 0 1 1-6 0 3 3 0 0 1 6 0',
    branch: 'M6 9v6m12-6v1q0 3-5 3t-7 3 M9 6a3 3 0 1 1-6 0 3 3 0 1 1 6 0 M21 6a3 3 0 1 1-6 0 3 3 0 1 1 6 0 M9 18a3 3 0 1 1-6 0 3 3 0 1 1 6 0',
    export: 'M12 3v12m-5-5 5 5 5-5M3 15v5h18v-5',
    code: 'm7 7-5 5 5 5m10-10 5 5-5 5M14 3l-4 18',
    layers: 'M12 2 2 7l10 5 10-5z M2 12l10 5 10-5 M2 17l10 5 10-5',
    external: 'M14 4h6v6m0-6-9 9M10 5H4v15h15v-6',
    changes: 'M3 7h17l-4-4M21 17H4l4 4',
    grid: 'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
    device: 'M3 4h18v13H3z M8 21h8 M12 17v4',
    shield: 'M12 2 3.5 5.5V11c0 5.6 4.7 9.4 8.5 11 3.8-1.6 8.5-5.4 8.5-11V5.5z M12 7v5 M12 16v.1',
    folder: 'M2 6a2 2 0 0 1 2-2h5l2.5 3H20a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z',
    history: 'M3 11a9 9 0 1 1 2 7 M3 5v6h6 M12 7v5l4 2',
    database: 'M3 6a9 3.5 0 0 0 18 0 9 3.5 0 0 0-18 0v12a9 3.5 0 0 0 18 0V6 M3 12a9 3.5 0 0 0 18 0',
    scan: 'M3 8V5q0-2 2-2h3 M16 3h3q2 0 2 2v3 M3 16v3q0 2 2 2h3 M16 21h3q2 0 2-2v-3 M2 12h20',
    box: 'M12 2 3 7v10l9 5 9-5V7z M3 7l9 5 9-5 M12 12v10 M7.5 4.5l9 5',
    arrow: 'M4 12h16m-6-6 6 6-6 6',
    next: 'm9 6 6 6-6 6',
    check: 'm5 12 4 4L19 6',
    info: 'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0 M12 11v5 M12 7v.2',
    clock: 'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0 M12 6v6l4 2',
  }
  let { name, size = 18 }: {name: keyof typeof paths, size?: number} = $props()
</script>
<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name]} />
</svg>
<style>svg { flex: none; vertical-align: middle }</style>
