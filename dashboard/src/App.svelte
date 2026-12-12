<script lang="ts">
  import { onMount } from 'svelte'
  import { Activity, Blocks, CircuitBoard, History, LayoutDashboard, Plus, Settings2, Upload, Server } from '@lucide/svelte'
  import { Dashboard } from './dashboard.svelte'
  import Editor from './Editor.svelte'
  import type { EditorMode } from './profiles'
  import Device from './Device.svelte'

  const dashboard = new Dashboard()
  onMount(() => dashboard.start())
  const pages = [
    { name: 'Overview', icon: LayoutDashboard }, { name: 'Services', icon: Blocks },
    { name: 'Health', icon: Activity }, { name: 'Activity', icon: History },
    { name: 'Profiles', icon: Server },
  ]
  let page = $state('Overview')
  let editor = $state<{mode: EditorMode; name: string}>()
  const profile = $derived(dashboard.profile)
  const report = $derived(dashboard.report)
  const management = $derived(`/manage/index.html?profile=${encodeURIComponent(dashboard.selected)}`)
  const alerts = $derived(dashboard.health?.alerts.filter(a => !a.resolved_at) ?? [])
  const records = $derived(dashboard.history.filter(r => r.profile === dashboard.selected))
  const samples = $derived([...(dashboard.health?.samples ?? [])].sort((a,b) => b.observed_at - a.observed_at))
  const time = (seconds: number) => new Date(seconds * 1000).toLocaleString()

  function open(mode: EditorMode, name = dashboard.selected) {
    dashboard.editing = true
    editor = { mode, name }
    window.scrollTo(0, 0)
  }

  function close() {
    editor = undefined
    dashboard.editing = false
    dashboard.inspect()
  }

  function saved(name: string) {
    editor = undefined
    page = 'Overview'
    dashboard.select(name, true)
    dashboard.editing = false
    void dashboard.sync()
  }
</script>

<header>
  <div class="brand"><CircuitBoard size={24} /> Homelab</div>
  {#if !editor && profile}
    <select aria-label="Selected profile" value={dashboard.selected}
      onchange={e => dashboard.select(e.currentTarget.value)}>
      {#each dashboard.profiles as p}<option value={p.name}>{p.name}</option>{/each}
    </select>
    <button onclick={() => open('create')}><Plus size={16} /> Add Pi</button>
  {/if}
</header>

<div class:shell={profile && !editor && !dashboard.fatal}>
  {#if profile && !editor && !dashboard.fatal}
    <nav aria-label="Dashboard">
      {#each pages as item}
        {@const Icon = item.icon}
        <button aria-current={page === item.name ? 'page' : undefined} onclick={() => page = item.name}>
          <Icon size={18} />{item.name}
        </button>
      {/each}
      <a href={management}><Settings2 size={18} />Manage</a>
    </nav>
  {/if}
  <main>
    {#if dashboard.fatal}
      <p class="panel narrow" role="alert">{dashboard.fatal}</p>
    {:else}
      {#if dashboard.controllerError}
        <p class="panel" role="alert">{dashboard.controllerError} Retrying automatically.</p>
      {/if}
      {#if editor}
        <Editor {...editor} {close} {saved} />
      {:else if !dashboard.ready || (!profile && dashboard.saved)}
        <p role="status">Loading profiles…</p>
      {:else if !profile}
        <section class="narrow welcome">
          <CircuitBoard size={46} />
          <h1>Add your first Raspberry Pi</h1>
          <p>Monitor health, check services and review changes from this controller.</p>
          <div class="actions">
            <button class="primary" onclick={() => open('create')}><Plus size={18} />Add Pi profile</button>
            <button onclick={() => open('import')}><Upload size={16}/>Import setup</button>
          </div>
        </section>
      {:else if page === 'Profiles'}
        <div class="heading">
          <h1>Profiles</h1>
          <button onclick={() => open('import')}><Upload size={16}/>Import setup</button>
        </div>
        <section class="panel">
          <h2>Saved on this controller</h2>
          {#each dashboard.profiles as p (p.name)}
            <div class="row">
              <div><b>{p.name}</b><p>{p.effective.user}@{p.effective.host}:{p.effective.port}</p></div>
              <div class="actions">
                <button aria-label="Edit {p.name}" onclick={() => open('edit', p.name)}>Edit</button>
                <button aria-label="Export setup for {p.name}" onclick={() => open('export', p.name)}>Export setup</button>
              </div>
            </div>
          {/each}
        </section>
        <div class="row">
          <div><b>Advanced configuration</b><p>Edit the saved TOML for all profiles.</p></div>
          <button onclick={() => open('toml')}>Edit TOML</button>
        </div>
      {:else}
        <div class="heading">
          <div>
            <h1>{page === 'Overview' ? report?.hostname ?? profile.name : page}</h1>
            <p>{profile.effective.host}{report ? ` · ${report.model ?? report.architecture}` : ''}</p>
          </div>
          {#if !dashboard.saved && !dashboard.needsAccess}
            <div class="actions">
              <span class:good={report && !dashboard.stale && !dashboard.paused}>
                {dashboard.paused ? 'Paused' : dashboard.stale ? (report ? 'Stale' : 'Unavailable') : dashboard.active ? 'Waiting' : report ? 'Live' : 'Connecting'}
                {#if report} · {dashboard.age}s ago{/if}
              </span>
              <button onclick={() => { dashboard.paused = !dashboard.paused; dashboard.inspect() }}>
                {dashboard.paused ? 'Resume' : 'Pause'}
              </button>
            </div>
          {/if}
        </div>
        {#if dashboard.active}
          <p class="panel" role="status">{dashboard.active.profile}: {dashboard.active.stop_requested ? 'Stopping operation' : 'Operation in progress'}. Inspection resumes when it finishes.</p>
        {/if}
        {#if dashboard.saved}
          <div class="panel"><h2>Profile saved locally</h2>
            <button class="primary" onclick={() => { dashboard.saved = false; dashboard.inspect() }}>Connect to Pi</button>
          </div>
        {:else if dashboard.inspectionError}
          <div class="panel" role="alert">
            <h2>Inspection failed</h2>{dashboard.inspectionError}
            {#if dashboard.needsAccess}
              <p><a href={management}>Review SSH access in Manage</a></p>
            {:else if !dashboard.paused}<p>Retrying automatically.</p>{/if}
          </div>
        {:else if !report && dashboard.inspecting}
          <p role="status">Inspecting {profile.name}…</p>
        {/if}
        {#if page === 'Overview' || page === 'Health'}
          {#if dashboard.healthError}<p role="alert">Health history: {dashboard.healthError}</p>{/if}
          {#if alerts.length || report?.warnings.length || report?.incompatible.length}
            <section class="panel attention">
              <h2>Needs attention</h2>
              {#each [...(report?.warnings ?? []), ...(report?.incompatible ?? [])] as warning}<p>{warning}</p>{/each}
              {#each alerts as alert (alert.id)}
                <details><summary>{alert.diagnostic.title}</summary>
                  <p>{alert.diagnostic.detail}</p>
                  {#each alert.diagnostic.actions as action}<p>{action}</p>{/each}
                </details>
              {/each}
            </section>
          {/if}
        {/if}
        {#if report && (page === 'Overview' || page === 'Services')}
          <Device {report} details={page === 'Services'} />
        {/if}
        {#if page === 'Health'}
          <section class="panel">
            <h2>Latest 100 samples · Last 24 hours</h2>
            <p>Periodic monitoring is {profile.effective.monitoring.enabled ? 'on' : 'off'}. Inspections also record samples.</p>
            {#each samples.slice(0, 100) as sample}
              <div class="row"><time>{time(sample.observed_at)}</time>
                <span>{sample.connected ? `CPU ${sample.cpu_percent?.toFixed(1) ?? '—'}% · ${sample.temperature_c?.toFixed(1) ?? '—'} °C` : 'Disconnected'}</span>
              </div>
            {:else}<p>{dashboard.health ? 'No samples recorded.' : 'Waiting for samples…'}</p>{/each}
          </section>
        {:else if page === 'Activity' || page === 'Overview'}
          <section class="panel">
            <h2>{page === 'Overview' ? 'Recent activity' : 'Operations'}</h2>
            {#if dashboard.historyError}<p role="alert">{dashboard.historyError}</p>{/if}
            {#each records.slice(0, page === 'Overview' ? 3 : records.length) as record (record.id)}
              <details>
                <summary>{record.status} · {time(record.updated_at)}</summary>
                <p>{record.message}</p>
                {#each record.events as event}<p>{time(event.at)} · {event.message}</p>{/each}
              </details>
            {:else}<p>No operations recorded for {profile.name}.</p>{/each}
          </section>
        {/if}
        <a href={management}>Manage changes, diagnostics and upgrades →</a>
      {/if}
    {/if}
  </main>
</div>
