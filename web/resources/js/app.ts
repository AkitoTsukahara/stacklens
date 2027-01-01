import { createInertiaApp } from '@inertiajs/svelte'
import Dashboard from './Dashboard.svelte'

void createInertiaApp({
  resolve(name) {
    if (name !== 'Dashboard') throw new Error('Unknown page')
    return Dashboard
  },
})
