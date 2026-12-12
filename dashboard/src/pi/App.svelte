<script lang="ts">
  import { onMount } from 'svelte'
  import { Activity, CircuitBoard, Network, HardDrive, Cpu, History, LayoutDashboard, Server, Menu, X, Bell } from '@lucide/svelte'
  import Hardware from '../shared/Hardware.svelte'
  import ResourceChart from '../ResourceChart.svelte'
  import Trends from './Trends.svelte'
  import type { Report } from '../api'

  type Snapshot = Omit<Report, 'services' | 'compatible' | 'incompatible' | 'warnings'> & {
    os: string; kernel: string; memory: NonNullable<Report['memory']>; swap: NonNullable<Report['memory']>
    networks: [string, number, number][]; processes: [string, number, number][]
    volumes: {mount: string; capacity: NonNullable<Report['disk']>; read: number; write: number}[]
    cores: [number, number][]; services: [string, string][]; alerts: string[]; history_error: boolean
  }
  const pages = [
    ['Overview', LayoutDashboard], ['CPU & memory', Cpu], ['Storage', HardDrive],
    ['Network', Network], ['Processes', Activity], ['Services', Server],
    ['History', History], ['Alerts', Bell],
  ] as const
  let page = $state('Overview')
  let drawer = $state<HTMLDialogElement>()
  let sample = $state.raw<Snapshot>()
  let readings = $state.raw<{at:number; cpu:number|null; memory:number|null}[]>([])
  let connected = $state(false)
  let now = $state(Date.now())
  let received = $state(0)
  const live = $derived(connected && now - received < 30000)
  function navigate(name:string) {
    drawer?.close()
    page = name === 'Health' ? 'History' : name
    window.scrollTo(0,0)
  }
  function bytes(n:number) {
    const i = Math.min(4,Math.floor(Math.log2(Math.max(1,n)) / 10))
    return `${(n / 1024 ** i).toFixed(i ? 1 : 0)} ${['B','KiB','MiB','GiB','TiB'][i]}`
  }
  onMount(() => {
    const stream = new EventSource('/api/live')
    stream.onmessage = event => {
      const next: Snapshot | null = JSON.parse(event.data)
      if (!next) return
      received = Date.now()
      connected = true
      sample = next
      const {observed_at: at, cpu_percent: cpu, memory} = next
      readings = [...readings.filter(p => p.at >= at-300 && p.at < at),
        {at,cpu,memory: memory.total_bytes ? 100 * (1-memory.available_bytes/memory.total_bytes) : null}]
    }
    stream.onerror = () => connected = false
    const timer = setInterval(() => now = Date.now(), 2000)
    return () => { stream.close(); clearInterval(timer) }
  })
</script>

{#snippet brand()}
  <div class="brand"><span><CircuitBoard size={21}/></span>Homelab Monitor</div>
{/snippet}
{#snippet navigation()}
  <nav aria-label="Monitor">
    {#each pages as [name, Icon]}
      <button aria-current={page === name ? 'page' : undefined} onclick={() => navigate(name)}>
        <Icon size={18}/>{name}
        {#if name === 'Alerts' && sample?.alerts.length}<span class="count">{sample.alerts.length}</span>{/if}
      </button>
    {/each}
  </nav>
{/snippet}
{#snippet services(data: Snapshot)}
  <section class="panel">
    <h2>Service status</h2>
    {#each data.services as [name,state]}
      <div class="row"><b>{name}</b><span class="state" class:good={state === 'active'} class:warn={state === 'failed'}>{state}</span></div>
    {/each}
  </section>
{/snippet}
<div class="shell">
  <aside>{@render brand()}{@render navigation()}</aside>
  <header class="compact">
    <button aria-label="Open navigation" onclick={() => drawer?.showModal()}><Menu size={20}/></button>
    {@render brand()}
  </header>
  <dialog bind:this={drawer} aria-label="Navigation">
    <div class="heading">{@render brand()}<button aria-label="Close" onclick={() => drawer?.close()}><X size={18}/></button></div>
    {@render navigation()}
  </dialog>
  <main>
    <div class="heading">
      <div><h1>{page}</h1><p>{sample?.hostname ?? 'Connecting to device…'}</p></div>
      <span class="state" class:good={live} class:warn={!live}>
        {live ? 'Live' : sample ? 'Stale' : 'Waiting'}
        {#if sample} · {new Date(sample.observed_at*1000).toLocaleTimeString()}{/if}
      </span>
    </div>
    {#if !live && sample}<p role="alert">No recent readings. Waiting for the monitor to reconnect.</p>{/if}
    {#if sample?.history_error}<p role="alert">History writes paused. Check available disk space and database access.</p>{/if}
    {#if sample}
      {@const data = sample}
      {#if page === 'Overview' || page === 'Alerts'}
        {#each data.alerts as alert}<div class="panel" role="alert">{alert}</div>{/each}
      {/if}
      {#if page === 'Overview'}
        <Hardware report={data}/>
        <div class="pair"><ResourceChart {readings} {navigate}/>{@render services(data)}</div>
        <section class="panel">
          <h2>{data.model ?? data.hostname}</h2>
          <p>{data.os} · {data.architecture} · Kernel {data.kernel}</p>
          <p>Uptime: {data.uptime_seconds == null ? 'Unavailable' : `${Math.floor(data.uptime_seconds/3600)}h ${Math.floor(data.uptime_seconds/60)%60}m`}</p>
        </section>
      {:else if page === 'CPU & memory'}
        <Hardware report={data}/>
        <section class="panel">
          <h2>Processor cores</h2>
          {#each data.cores as [load,mhz], i}
            <div class="row"><b>CPU {i}</b><span>{load.toFixed(1)}% · {mhz ? `${mhz} MHz` : 'Frequency unavailable'}</span>
              <progress max="100" value={load} aria-label="CPU {i} usage"></progress>
            </div>
          {/each}
          <div class="row">Swap<span>{bytes(data.swap.total_bytes-data.swap.available_bytes)} of {bytes(data.swap.total_bytes)} used</span></div>
        </section>
      {:else if page === 'Services'}
        {@render services(data)}
      {:else if page === 'Storage'}
        {#each data.volumes as volume}
          <section class="panel"><h2>{volume.mount}</h2>
            <p>{bytes(volume.capacity.available_bytes)} free of {bytes(volume.capacity.total_bytes)}</p>
            <div class="row">Read {bytes(volume.read)}/s <span>Write {bytes(volume.write)}/s</span></div>
          </section>
        {:else}<p>No volumes found.</p>{/each}
      {:else if page === 'Network' || page === 'Processes'}
        {@const network = page === 'Network'}
        <section class="panel">
          <div class="columns"><b>{network ? 'Interface' : 'Process'}</b><b>{network ? 'Download' : 'CPU'}</b><b>{network ? 'Upload' : 'Memory'}</b></div>
          {#each network ? data.networks : data.processes as [name,a,b]}
            <div class="columns">{name}<span>{network ? `${bytes(a)}/s` : `${a.toFixed(1)}%`}</span><span>{bytes(b)}{network ? '/s' : ''}</span></div>
          {:else}<p>No readings available.</p>{/each}
          {#if !network}<p>Top 20 by CPU. Each core contributes up to 100%.</p>{/if}
        </section>
      {:else}
        {#if page === 'Alerts' && !data.alerts.length}<p>No current alerts.</p>{/if}
        <Trends alerts={page === 'Alerts'}/>
      {/if}
    {/if}
  </main>
</div>

<style>
  .brand { font-size: 1.1rem }
  .pair { display: grid; grid-template-columns: minmax(0,1.45fr) minmax(260px,1fr); gap: var(--gap) }
  .columns { display: grid; grid-template-columns: 1.35fr 1fr 1fr; padding: .8rem 0; gap:.5rem }
  .columns + .columns { border-top: 1px solid var(--line) }
  .columns > :nth-last-child(-n+2) { text-align: right }
  @media(max-width:740px) { .pair { grid-template-columns: minmax(0,1fr) } }
</style>
