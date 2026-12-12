<script lang="ts">
  import { message, request } from './api'
  import type { Dashboard } from './dashboard.svelte'
  import { ArrowUpRight, ChevronDown, History, ListTree } from '@lucide/svelte'
  import OperationSteps from './OperationSteps.svelte'
  import { duration, stepName } from './operations'
  let { ui, mode, navigate }: { ui: Dashboard; mode: 'running' | 'recent' | 'history'; navigate?: (page: string) => void } = $props()
  let busy = $state(false)
  let error = $state('')
  const records = $derived(ui.history.filter(record => record.profile === ui.selected))
  const date = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })
  const clock = new Intl.DateTimeFormat(undefined, { timeStyle: 'medium', hourCycle: 'h23' })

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
      <OperationSteps steps={record.steps}/>
      <p>{record.events.at(-1)?.message ?? record.message}</p>
    {/if}
    <p>Stopping skips remaining steps. Completed changes stay in place.</p>
    <button disabled={busy || active.stop_requested} onclick={() => stop(active.id)}>Stop after current step</button>
  </section>
{:else if mode !== 'running'}
  <section class="panel activity">
    <div class="heading">
      <h2>{mode === 'recent' ? 'Recent activity' : 'Operations'}</h2>
      {#if mode === 'recent'}<button class="link" onclick={() => navigate?.('Activity')}>View all <ArrowUpRight size={15}/></button>{/if}
    </div>
    {#if ui.historyError}<p role="alert">{ui.historyError}</p>{/if}
    {#each records.slice(0, mode === 'recent' ? 3 : records.length) as record (record.id)}
      {@const count = record.steps.length}
      {@const elapsed = (record.status === 'running' ? ui.now : record.updated_at) - record.started_at}
      <details class="entry">
        <summary>
          <span class="label">
            {count ? stepName(record.steps[0].step) : 'Verify configuration'}
            {#if count > 1}<small>+ {count - 1} more</small>{/if}
          </span>
          <span class="outcome" data-status={record.status}>{record.status}</span>
          <time datetime={new Date(record.updated_at * 1000).toISOString()}>{date.format(record.updated_at * 1000)}</time>
          <span class="duration">{elapsed >= 0 ? duration(elapsed) : ''}</span>
          <ChevronDown size={17}/>
        </summary>
        <div class="body">
          <p>{record.message}</p>
          {#if count}<OperationSteps steps={record.steps}/>{/if}
          {#if record.events.length}
            <details class="log">
              <summary><span class="line"><ListTree size={16}/>Event log ({record.events.length})</span></summary>
              <ol>
                {#each record.events as event}
                  <li><time title={date.format(event.at * 1000)}>{clock.format(event.at * 1000)}</time><span>{event.message}</span></li>
                {/each}
              </ol>
            </details>
          {/if}
        </div>
      </details>
    {:else}
      {#if !ui.historyError}<p class="line"><History size={16}/>No operations recorded for {ui.selected} yet.</p>{/if}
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

<style>
  .activity > .heading { margin-bottom: .8rem }
  .entry { padding: 0 }
  .entry > summary {
    display: grid; align-items: center; gap: 1rem;
    grid-template-columns: minmax(0,1fr) 8rem 14rem 5rem auto;
    padding: 1.05rem 0; list-style: none;
  }
  .entry > summary::-webkit-details-marker { display: none }
  .entry > summary:hover .label { color: var(--accent) }
  .entry[open] > summary :global(svg) { transform: rotate(180deg) }
  .outcome { justify-self: start }
  small { margin-left: .35rem; white-space: nowrap }
  time, .duration { font-size: .9rem; font-weight: 450; color: var(--muted) }
  .duration { text-align: right }
  .body { padding: 1.2rem; border-radius: 9px; background: var(--bg); margin-bottom: 1rem }
  .body > p { margin: 0; color: var(--ink); max-width: 82ch }
  .log { margin-top: 1rem }
  .log summary span { vertical-align: middle; min-height: 30px }
  ol { list-style: none; padding: 0; margin: .5rem 0 0; max-height: 22rem; overflow: auto }
  li { display: grid; grid-template-columns: auto 1fr; gap: 1rem; padding: .5rem 0; font-size: .93rem }
  li time { font-family: ui-monospace, monospace; line-height: 1.7 }
  @media (max-width: 850px) {
    .entry > summary { grid-template-columns: 1fr auto auto; gap: .4rem .65rem }
    .label { grid-column: 1/3 }
    .entry > summary :global(svg) { grid-column: 3; grid-row: 1 }
    .outcome { grid-row: 2; grid-column: 1 }
    time { grid-row: 3; grid-column: 1/3 }
    .duration { grid-row: 2; grid-column: 2/4 }
    .body { padding: .9rem }
    li { display: block }
    li time { display: block }
  }
</style>
