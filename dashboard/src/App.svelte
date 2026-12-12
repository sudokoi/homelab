<script lang="ts">
  import { onMount } from 'svelte'
  import { Activity, Blocks, CircuitBoard, History, LayoutDashboard, Plus, Package, Upload, Server, ListChecks, Menu, X, Pause, Play, ChevronDown } from '@lucide/svelte'
  import { Dashboard } from './dashboard.svelte'
  import Editor from './Editor.svelte'
  import type { EditorMode } from './profiles'
  import Device from './Device.svelte'
  import Changes from './ChangePanel.svelte'
  import AccessForm from './AccessForm.svelte'
  import Operations from './Operations.svelte'
  import ServiceChecks from './ServiceChecks.svelte'
  import PiService from './PiService.svelte'
  import type { RouteProposal } from './pi-route'
  import HealthPanel from './HealthPanel.svelte'
  import Releases from './Releases.svelte'

  const dashboard = new Dashboard()
  onMount(() => dashboard.start())
  const groups = [
    { title: 'Monitor', pages: [
    { name: 'Overview', icon: LayoutDashboard }, { name: 'Services', icon: Blocks },
    { name: 'Health', icon: Activity }, { name: 'Activity', icon: History },
    ] },
    { title: 'Manage', pages: [
    { name: 'Changes', icon: ListChecks },
    { name: 'Profiles', icon: Server }, { name: 'Releases', icon: Package },
    ] },
  ]
  let drawer = $state<HTMLDialogElement>()
  let main: HTMLElement
  function navigate(name: string) {
    drawer?.close()
    page = name
    window.scrollTo(0, 0)
    main.focus({ preventScroll: true })
  }
  let page = $state('Overview')
  let editor = $state<{mode: EditorMode; name: string; monitorRoute?: RouteProposal}>()
  const profile = $derived(dashboard.profile)
  const report = $derived(dashboard.report)
  const alerts = $derived(dashboard.monitor.history?.alerts.filter(a => !a.resolved_at) ?? [])

  function open(mode: EditorMode, name = dashboard.selected, monitorRoute?: RouteProposal) {
    dashboard.changes.cancel()
    dashboard.editing = true
    editor = { mode, name, monitorRoute }
    window.scrollTo(0, 0)
  }

  function close() {
    editor = undefined
    dashboard.editing = false
    dashboard.inspect()
  }

  function saved(name: string) {
    const route = editor?.monitorRoute
    editor = undefined
    page = route ? 'Services' : 'Overview'
    dashboard.editing = false
    dashboard.select(name, !route)
    void dashboard.sync()
  }
</script>

{#snippet brand()}
  <div class="brand"><span><CircuitBoard size={21}/></span>Homelab</div>
{/snippet}

{#snippet picker()}
  <div class="picker">
    <Server size={17}/>
    <select aria-label="Selected profile" value={dashboard.selected} disabled={!!dashboard.changes.running}
      onchange={e => { dashboard.select(e.currentTarget.value); navigate('Overview') }}>
      {#each dashboard.profiles as p}<option value={p.name}>{p.name}</option>{/each}
    </select>
    <ChevronDown size={16}/>
  </div>
{/snippet}

{#snippet navigation()}
    <nav aria-label="Dashboard">
      {#each groups as group}
        <div class="group-label">{group.title}</div>
        {#each group.pages as item}
        {@const Icon = item.icon}
        <button disabled={item.name === 'Profiles' && !!dashboard.changes.running}
          aria-current={page === item.name ? 'page' : undefined} onclick={() => navigate(item.name)}>
          <Icon size={18} />{item.name}
          {#if item.name === 'Health' && alerts.length}<span class="count">{alerts.length}</span>{/if}
        </button>
        {/each}
      {/each}
    </nav>
    <button class="add" disabled={!!dashboard.changes.running} onclick={() => { drawer?.close(); open('create') }}><Plus size={17} /> Add Pi</button>
{/snippet}

<div class:shell={profile && !editor && !dashboard.fatal}>
  {#if profile && !editor && !dashboard.fatal}
    <aside>
      {@render brand()}
      {@render picker()}
      {@render navigation()}
    </aside>
    <header class="compact">
      <button aria-label="Open navigation" onclick={() => drawer?.showModal()}><Menu size={20}/></button>
      {@render brand()}
      {@render picker()}
    </header>
    <dialog bind:this={drawer} aria-label="Navigation">
      <div class="heading">
        {@render brand()}
        <button aria-label="Close navigation" onclick={() => drawer?.close()}><X size={19}/></button>
      </div>
      {@render navigation()}
    </dialog>
  {:else}
    <header>{@render brand()}</header>
  {/if}
  <main tabindex="-1" bind:this={main}>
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
      {:else if page === 'Releases'}
        <div class="heading">
          <h1>Releases</h1>
          {#if !profile}<button onclick={() => page = 'Overview'}>Back to setup</button>{/if}
        </div>
        <Releases />
      {:else if !profile}
        <section class="narrow welcome">
          <CircuitBoard size={46} />
          <h1>Add your first Raspberry Pi</h1>
          <p>Monitor health, check services and review changes from this controller.</p>
          <div class="actions">
            <button class="primary" onclick={() => open('create')}><Plus size={18} />Add Pi profile</button>
            <button onclick={() => open('import')}><Upload size={16}/>Import setup</button>
          </div>
          <p><button class="link" onclick={() => page = 'Releases'}>Check controller releases</button></p>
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
        <div class="panel heading">
          <div><b>Advanced configuration</b><p>Edit the saved TOML for all profiles.</p></div>
          <button onclick={() => open('toml')}>Edit TOML</button>
        </div>
      {:else}
        <div class="heading page-heading">
          <div>
            <h1>{page}</h1>
            {#if page !== 'Overview' || !report}<p>{profile.effective.host}</p>{/if}
          </div>
          {#if !dashboard.saved && !dashboard.needsAccess}
            <div class="actions refresh">
              <span class="state" class:good={report && !dashboard.stale && !dashboard.paused && !dashboard.active} class:warn={dashboard.stale}>
                {dashboard.paused ? 'Paused' : dashboard.stale ? (report ? 'Stale' : 'Unavailable') : dashboard.active ? 'Waiting' : report ? 'Live' : 'Connecting'}
                {#if report} · {dashboard.age}s ago{/if}
              </span>
              <button aria-label={dashboard.paused ? 'Resume' : 'Pause'} onclick={() => {
                dashboard.paused = !dashboard.paused
                if (!dashboard.paused) dashboard.inspect({})
              }}>
                {#if dashboard.paused}<Play size={14}/>{:else}<Pause size={14}/>{/if}
                <span>{dashboard.paused ? 'Resume' : 'Pause'}</span>
              </button>
            </div>
          {/if}
        </div>
        {#if dashboard.active}<Operations ui={dashboard} mode="running" />{/if}
        {#if dashboard.saved}
          <div class="panel"><h2>Profile saved locally</h2>
            <button class="primary" onclick={() => { dashboard.saved = false; dashboard.inspect() }}>Connect to Pi</button>
          </div>
        {:else if dashboard.inspectionError}
          <div class="panel" role="alert">
            <h2>Inspection failed</h2>{dashboard.inspectionError}
            {#if dashboard.accessError}
              {#key dashboard.generation}
                <AccessForm error={dashboard.accessError} label="Connect to Pi"
                  disabled={!!dashboard.active || dashboard.inspecting || !!dashboard.controllerError || !!dashboard.changes.running}
                  submit={access => dashboard.inspect(access)} />
              {/key}
            {:else if !dashboard.paused}<p>Retrying automatically.</p>{/if}
          </div>
        {:else if !report && dashboard.inspecting}
          <p role="status">Inspecting {profile.name}…</p>
        {/if}
        {#if page === 'Overview' || page === 'Health'}
          {#if dashboard.monitor.error}<p role="alert">Health history: {dashboard.monitor.error}</p>{/if}
          {#if page === 'Overview' && (alerts.length || report?.warnings.length || report?.incompatible.length)}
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
        {#if page === 'Services' && report}
          {#key dashboard.generation}
            <PiService ui={dashboard} edit={(add) => open('edit', dashboard.selected, add)} {navigate}/>
          {/key}
        {/if}
        {#if report && (page === 'Overview' || page === 'Services')}
          <Device {report} details={page === 'Services'} host={profile.effective.host}
            readings={dashboard.readings} {navigate} />
        {/if}
        {#if page === 'Changes'}
          {#key dashboard.generation}<Changes ui={dashboard} />{/key}
        {:else if page === 'Services' && report}
          {#key dashboard.generation}<ServiceChecks ui={dashboard} />{/key}
        {:else if page === 'Health'}
          {#key dashboard.generation}<HealthPanel ui={dashboard} />{/key}
        {:else if page === 'Activity' || page === 'Overview'}
          <Operations ui={dashboard} mode={page === 'Overview' ? 'recent' : 'history'} {navigate} />
        {/if}
        {#if page === 'Overview'}
          <details class="panel">
            <summary>Effective profile and environment overrides</summary>
            <p>Environment overrides: {profile.overrides.join(', ') || 'None'}</p>
            <pre>{JSON.stringify(profile.effective, null, 2)}</pre>
          </details>
        {/if}
      {/if}
    {/if}
  </main>
</div>
