<script lang="ts">
  import type { Dashboard } from './dashboard.svelte'
  import { metrics, trend } from './trends'
  import AccessForm from './AccessForm.svelte'
  let { ui }: { ui: Dashboard } = $props()
  const monitor = $derived(ui.monitor)
  const history = $derived(monitor.history)
  const monitoring = $derived(ui.profile?.effective.monitoring)
  const busy = $derived(!!(ui.active || ui.inspecting || ui.changes.running || ui.controllerError))
  const latest = $derived(history?.samples.at(-1))
  const end = $derived(Math.max(latest?.observed_at ?? 0, Math.floor(ui.now / 60) * 60))
  const time = (at: number) => new Date(at * 1000).toLocaleString()
  let confirming = $state(false)
</script>

<section class="panel">
  <div class="heading">
    <h2>Health history</h2>
    <div class="actions segmented">
      {#each [1, 7, 30] as days}
        <button aria-pressed={monitor.days === days} onclick={() => monitor.load(days)}>
          {days === 1 ? '24 hours' : `${days} days`}
        </button>
      {/each}
    </div>
  </div>
  <p>{monitoring?.enabled ? `Monitoring every ${monitoring.interval_seconds} seconds.` : 'Periodic monitoring is off.'}
    Inspections also record samples. Change monitoring in Profiles.</p>
  {#if latest}
    {@const age = Math.floor((ui.now - latest.observed_at) / 60)}
    <p title={time(latest.observed_at)}>Latest sample: {age < 1 ? 'just now' : age < 60 ? `${age} min ago` : time(latest.observed_at)} · {latest.connected ? 'Connected' : 'Inspection unavailable'}</p>
  {:else if history}<p>No samples recorded for this period.</p>
  {:else if !monitor.error}<p role="status">Loading history…</p>{/if}
</section>

{#if history && latest}
  <div class="charts">
    {#each metrics as [metric, title, unit]}
      {@const chart = trend(history.samples, metric, monitor.days, end)}
      <section class="panel">
        <div class="heading">
          <h2>{title}</h2>
          <strong>{latest.connected && latest[metric] != null ? `${latest[metric].toFixed(1)}${unit}` : 'Unavailable'}</strong>
        </div>
        {#if chart.coordinates.length}
          <svg viewBox="0 0 400 108" role="img" aria-label="{title} over {monitor.days} days. See sample values below.">
            <path d="M4 4H396 M4 54H396 M4 104H396" stroke="var(--line)" fill="none" />
            <path d={chart.path} stroke="var(--accent)" stroke-width="2" fill="none"/>
            {#each chart.coordinates as point}
              <circle cx={point.x} cy={point.y} r={chart.coordinates.length > 80 ? 1.3 : 2.2} fill="var(--accent)">
                <title>{time(point.at)} · {point.value.toFixed(1)}{unit}</title>
              </circle>
            {/each}
          </svg>
          <div class="heading">
            <small>{monitor.days === 1 ? '24h' : `${monitor.days}d`} ago</small>
            <small>{chart.min}–{Math.ceil(chart.max)}{unit}</small>
            <small>Now</small>
          </div>
        {:else}<p>No readings in this period.</p>{/if}
      </section>
    {/each}
  </div>
  <details class="panel">
    <summary>Sample values · {history.samples.length}</summary>
    <p>Gaps indicate missing measurements. Values are listed newest first.</p>
    <div class="samples">
      {#each [...history.samples].reverse() as sample}
        <div class="row">
          <time>{time(sample.observed_at)}</time>
          {#if sample.connected}
            {#each metrics as [key, label, unit]}
              <span>{label}: {sample[key] == null ? '—' : `${sample[key].toFixed(1)}${unit}`}</span>
            {/each}
          {:else}Disconnected{/if}
        </div>
      {/each}
    </div>
  </details>
{/if}

<section class="panel">
  <h2>Diagnostics</h2>
  <p>Inspect the Pi and check configured private web services. This records a health sample.</p>
  <AccessForm error={monitor.accessError} disabled={busy || ui.saved}
    label={ui.changes.running === 'diagnose' ? 'Checking Pi…' : 'Run diagnostics'}
    submit={access => monitor.run('diagnose', access)} />
  {#if monitor.result}
    <p>Checked {time(monitor.result.observed_at)}</p>
    {#each monitor.result.diagnostics as issue}
      <details><summary>{issue.severity} · {issue.title}</summary>
        <p>{issue.detail}</p>
        {#each issue.actions as action}<p>{action}</p>{/each}
      </details>
    {:else}<p class="good">No issues reported.</p>{/each}
  {/if}
  {#if monitor.actionError}<p role="alert">{monitor.actionError}</p>{/if}
</section>
<section class="panel">
  <h2>Alerts and recovery</h2>
  {#each history?.alerts ?? [] as alert (alert.id)}
    <details>
      <summary>{alert.resolved_at ? 'Resolved' : 'Open'} · {alert.diagnostic.severity} · {alert.diagnostic.title}</summary>
      <p>{alert.diagnostic.detail}</p>
      <p>First seen {time(alert.first_seen)} · Last seen {time(alert.last_seen)}</p>
      {#if alert.resolved_at}<p>Resolved {time(alert.resolved_at)}</p>{/if}
      {#each alert.diagnostic.actions as action}<p>{action}</p>{/each}
    </details>
  {:else}{#if history}<p>No alerts recorded.</p>{/if}{/each}
  <button onclick={() => monitor.toggleNotifications()}>{monitor.notifications ? 'Disable' : 'Enable'} browser notifications</button>
  <p>Keep this tab open for new alerts on the selected Pi. Notifications do not enable monitoring.</p>
  {#if monitor.notificationError}<p role="alert">{monitor.notificationError}</p>{/if}
  <details bind:open={confirming}>
    <summary>Clear health history</summary>
    <p>Permanently remove all 30 days of samples and alerts for {ui.selected}. Future inspections will create new samples.</p>
    <button disabled={busy} onclick={async () => {
      await monitor.run('clear')
      if (!monitor.actionError) confirming = false
    }}>Delete samples and alerts</button>
  </details>
</section>

<style>
  .charts { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1rem }
  .heading h2 { margin: 0 }
  svg { display: block; width: 100%; margin: 1rem 0 .4rem }
  .samples { max-height: 25rem; overflow: auto; font-size: .9rem }
  details.panel { padding: 1.2rem }
  @media (max-width: 700px) { .charts { grid-template-columns: 1fr } }
</style>
