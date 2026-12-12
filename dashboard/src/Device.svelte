<script lang="ts">
  import { Cpu, MemoryStick, HardDrive, Thermometer, CircuitBoard, Network, Globe, Monitor, ArrowUpRight } from '@lucide/svelte'
  import type { Report } from './api'
  import type { Dashboard } from './dashboard.svelte'
  import ResourceChart from './ResourceChart.svelte'

  let { report, details, host, readings, navigate }: {
    report: Report; details: boolean; host: string; readings: Dashboard['readings']; navigate: (name: string) => void
  } = $props()
  function uptime(seconds: number | null) {
    if (seconds == null) return 'Unavailable'
    const hours = Math.floor(seconds / 3600)
    return hours >= 24 ? `${Math.floor(hours / 24)}d ${hours % 24}h` : `${hours}h ${Math.floor(seconds / 60) % 60}m`
  }
  const services = $derived(report.services)
  const ts = $derived(services.tailscale)
  const caddy = $derived(services.caddy)
  const connect = $derived(services.connect)
  const flag = (value?: boolean | null) => value == null ? 'Unavailable' : value ? 'Yes' : 'No'
  const list = (values?: string[] | null) => values ? values.join(', ') || 'None' : 'Unavailable'
  function capacity(data: Report['memory']) {
    return data ? `${(data.available_bytes / 2 ** 30).toFixed(1)} of ${(data.total_bytes / 2 ** 30).toFixed(1)} GiB free` : ''
  }
  function usage(data: Report['memory']) {
    return data?.total_bytes ? 100 * (1 - data.available_bytes / data.total_bytes) : null
  }
  function status(service: Report['services']['caddy']['service']) {
    if (!service.installed) return 'Not installed'
    return service.active === null ? 'Unknown' : service.active ? 'Running' : 'Stopped'
  }
  const metrics = $derived([
    { name: 'CPU', icon: Cpu, value: report.cpu_percent, detail: report.load ? `Load ${report.load.map(n => n.toFixed(2)).join(' / ')}` : '' },
    { name: 'Memory', icon: MemoryStick, value: usage(report.memory), detail: capacity(report.memory) },
    { name: 'Disk', icon: HardDrive, value: usage(report.disk), detail: capacity(report.disk) },
    { name: 'Temperature', icon: Thermometer, value: report.temperature_c,
      detail: report.throttled == null ? 'Throttling unavailable' : report.throttled ? `Throttling flags 0x${report.throttled.toString(16)}` : 'No throttling flags' },
  ])
  const rows = $derived([
    { name: 'Tailscale', icon: Network, state: ts.backend || status(ts.service) },
    { name: 'Caddy', icon: Globe, state: status(caddy.service) },
    { name: 'Raspberry Pi Connect', icon: Monitor, state: !connect.installed ? 'Not installed' :
      connect.signed_in === null ? 'Unknown' : connect.signed_in ? 'Signed in' : 'Signed out' },
  ])
</script>

{#if !details}
  <section class="panel identity">
    <div class="machine">
      <span class="board"><CircuitBoard size={26}/></span>
      <div><h2>{report.hostname}</h2><p>{host}</p></div>
    </div>
    <div><span>Hardware</span><b>{report.model ?? report.architecture}</b></div>
    <div><span>System</span><b>{report.compatible ? 'Compatible Pi OS' : 'Unsupported system'}</b></div>
    <div class="uptime"><span>Uptime</span><b>{uptime(report.uptime_seconds)}</b></div>
  </section>
  <section class="metrics" aria-label="Hardware health">
    {#each metrics as metric}
      {@const Icon = metric.icon}
      <div class="panel">
        <div class="heading">{metric.name}<Icon size={18} /></div>
        {#if metric.value === null}
          <p>Unavailable</p>
        {:else}
          <strong>{metric.value.toFixed(1)}<small>{metric.icon === Thermometer ? ' °C' : '%'}</small></strong>
          {#if metric.icon !== Thermometer}
            <progress aria-label={metric.name + ' used'} max="100" value={metric.value}></progress>
          {/if}
          <p>{metric.detail}</p>
        {/if}
      </div>
    {/each}
  </section>
{/if}
<div class:overview={!details}>
<section class="panel">
  <div class="heading">
    <h2>Service status</h2>
    {#if !details}<button class="link" onclick={() => navigate('Services')}>Details <ArrowUpRight size={15}/></button>{/if}
  </div>
  {#each rows as row}
    {@const Icon = row.icon}
    <div class="row">
      <span class="service"><Icon size={17}/>{row.name}</span>
      <span class="state" class:good={['Running','Signed in'].includes(row.state)} class:warn={['Stopped','Signed out','NeedsLogin'].includes(row.state)}>{row.state}</span>
    </div>
  {/each}
</section>
{#if !details}<ResourceChart {readings} {navigate}/>{/if}
</div>
{#if details}
  <section class="panel">
    <h2>Tailscale</h2>
    <p>{ts.service.version ?? 'Version unavailable'} · Active: {flag(ts.service.active)} · Starts at boot: {flag(ts.service.enabled)}</p>
    {#each [ts.conflict, ...ts.health] as issue}{#if issue}<p role="alert">{issue}</p>{/if}{/each}
    {#if ts.auth_url?.startsWith('https://login.tailscale.com/')}
      <a href={ts.auth_url} target="_blank" rel="noreferrer">Authenticate Tailscale ↗</a>
    {/if}
    <dl>
      <dt>Addresses</dt><dd>{list(ts.addresses)}</dd>
      <dt>Advertised subnets</dt><dd>{list(ts.desired?.advertise_routes)}</dd>
      <dt>Exit-node advertising</dt><dd>{flag(ts.desired?.advertise_exit_node)}</dd>
      <dt>Reported primary routes</dt><dd>{list(ts.approved_routes)}</dd>
      <dt>Key expiry</dt><dd>{ts.key_expiry ?? 'Unavailable'}</dd>
      <dt>IPv4 / IPv6 forwarding</dt><dd>{flag(services.ipv4_forwarding)} / {flag(services.ipv6_forwarding)}</dd>
      <dt>LAN subnets</dt><dd>{list(services.subnets)}</dd>
    </dl>
    <a href="https://login.tailscale.com/admin/machines" target="_blank" rel="noreferrer">Review route and exit-node approvals ↗</a>
  </section>
  <section class="panel">
    <h2>Caddy</h2>
    <p>{caddy.service.version ?? 'Version unavailable'} · Active: {flag(caddy.service.active)} · Starts at boot: {flag(caddy.service.enabled)}</p>
    {#if caddy.conflict}<p role="alert">{caddy.conflict}</p>{/if}
    <dl>
      <dt>Cloudflare module</dt><dd>{flag(caddy.cloudflare_module)}</dd>
      <dt>Credential file present</dt><dd>{flag(caddy.credential_file_present)}</dd>
      <dt>Web-port listeners</dt><dd>{list(caddy.web_listeners)}</dd>
      <dt>Service domain</dt><dd>{caddy.desired?.service_domain ?? 'Unavailable'}</dd>
    </dl>
    {#each caddy.desired?.routes ?? [] as route}
      <div class="row"><b>{route.name}</b>{route.response ? `HTTP ${route.response.status}: ${route.response.body}` : route.upstream}</div>
    {/each}
    <p>Listeners alone do not establish process ownership or certificate health.</p>
  </section>
  <section class="panel">
    <h2>Raspberry Pi Connect · Read-only</h2>
    <dl>
      <dt>Signed in</dt><dd>{flag(connect.signed_in)}</dd>
      <dt>Remote shell</dt><dd>{connect.remote_shell ?? 'Unavailable'}</dd>
      <dt>Screen sharing</dt><dd>{connect.screen_sharing ?? 'Unavailable'}</dd>
      <dt>User lingering</dt><dd>{flag(connect.linger)}</dd>
    </dl>
    <a href="https://connect.raspberrypi.com/" target="_blank" rel="noreferrer">Open Connect portal ↗</a>
  </section>
{/if}

<style>
  dl { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 2fr); gap: .6rem 1rem }
  dt { color: var(--muted) }
  dd { margin: 0 }
  .identity, .overview { display: grid; align-items: center; gap: var(--gap) }
  .identity { grid-template-columns: 1.2fr 1.25fr 1fr auto }
  .identity h2 { font-size: 1.2rem; margin: 0 }
  .identity p { margin: .1rem 0 0 }
  .identity span, .identity p { color: var(--muted); font-size: .88rem }
  .identity b { display: block; font-weight: 550; margin-top: .2rem }
  .machine, .service { display: flex; align-items: center; gap: .8rem; font-weight: 550 }
  .machine .board { background: var(--tint); color: var(--accent); border-radius: 10px; padding: .75rem; display: flex }
  .overview { grid-template-columns: minmax(0, 1.3fr) minmax(350px, 1fr); align-items: stretch }
  .overview > section { grid-column: 2; grid-row: 1; display: grid; grid-template-rows: auto repeat(3,1fr) }
  .row { padding: .9rem 0; gap: .4rem }
  .heading + .row { border: none }
  .service :global(svg) { color: var(--muted); flex-shrink: 0 }
  @media (max-width: 1020px) {
    .identity { grid-template-columns: 1fr 1fr }
    .overview { grid-template-columns: minmax(0, 1fr) }
    .overview > section { grid-column: 1 }
  }
  @media (max-width: 580px) {
    .identity { grid-template-columns: 1fr auto; gap: .4rem .7rem }
    .uptime { grid-column: 2; grid-row: 1; text-align: right }
    .identity > div:nth-child(2), .identity > div:nth-child(3) { grid-column: 1/-1 }
    .identity > div:nth-child(2) span, .identity > div:nth-child(3) span { display: none }
    .identity > div:nth-child(3) b { margin: 0; font-size: .88rem; color: var(--muted); font-weight: 400 }
    .service { gap: .45rem; font-size: .92rem }
  }
</style>
