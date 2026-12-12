<script lang="ts">
  import { message, request } from './api'
  import type { Dashboard } from './dashboard.svelte'
  let { ui, mode }: { ui: Dashboard; mode: 'running' | 'recent' | 'history' } = $props()
  let busy = $state(false)
  let error = $state('')
  const records = $derived(ui.history.filter(record => record.profile === ui.selected))
  const time = (seconds: number) => new Date(seconds * 1000).toLocaleString()

  async function stop(id: string) {
    if (busy || ui.active?.id !== id) return
    busy = true
    error = ''
    try {
      await request('operation/stop', { id })
      if (ui.active?.id === id) ui.active = { ...ui.active, stop_requested: true }
    } catch (cause) {
      error = message(cause)
    } finally {
      busy = false
    }
  }

  async function clear() {
    if (busy || ui.active) return
    busy = true
    error = ''
    try {
      await request('history/clear', {})
      ui.history = []
    } catch (cause) {
      error = message(cause)
    } finally {
      busy = false
    }
  }
</script>

{#if mode === 'running' && ui.active}
  {@const active = ui.active}
  {@const record = ui.history.find(r => r.profile === active.profile && r.status === 'running')}
  <section class="panel attention">
    <h2 role="status">{active.profile} · {active.stop_requested ? 'Stopping after this step' : 'Operation in progress'}</h2>
    {#if record}
      <ol>{#each record.steps as step}<li>{step.step.description} · {step.status}</li>{/each}</ol>
      <p>{record.events.at(-1)?.message ?? record.message}</p>
    {/if}
    <p>Stopping skips remaining steps. Completed changes stay in place.</p>
    <button disabled={busy || active.stop_requested} onclick={() => stop(active.id)}>Stop after current step</button>
  </section>
{:else if mode !== 'running'}
  <section class="panel">
    <h2>{mode === 'recent' ? 'Recent activity' : 'Operations'} · {ui.selected}</h2>
    {#if ui.historyError}<p role="alert">{ui.historyError}</p>{/if}
    {#each records.slice(0, mode === 'recent' ? 3 : records.length) as record (record.id)}
      <details>
        <summary>{record.status} · {time(record.updated_at)}</summary>
        <p>{record.message}</p>
        <ol>{#each record.steps as step}<li>{step.status} · {step.step.description}</li>{/each}</ol>
        {#each record.events as event}<p>{time(event.at)} · {event.message}</p>{/each}
      </details>
    {:else}
      {#if !ui.historyError}<p>No operations recorded for {ui.selected}.</p>{/if}
    {/each}
    {#if mode === 'history' && ui.history.length}
      <details>
        <summary>Clear history for all profiles</summary>
        <p>This permanently deletes all operation records on this controller, including other profiles.</p>
        <button disabled={!!ui.active || busy || !!ui.changes.running} onclick={clear}>Delete all operation records</button>
      </details>
    {/if}
  </section>
{/if}
{#if error}<p role="alert">{error}</p>{/if}
