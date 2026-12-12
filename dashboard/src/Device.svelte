<script lang="ts">
  import { Cpu, MemoryStick, HardDrive, Thermometer } from '@lucide/svelte'
  import type { Report } from './api'

  let { report, details }: { report: Report; details: boolean } = $props()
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
    { name: 'Tailscale', state: ts.backend || status(ts.service) },
    { name: 'Caddy', state: status(caddy.service) },
    { name: 'Raspberry Pi Connect', state: !connect.installed ? 'Not installed' :
      connect.signed_in === null ? 'Unknown' : connect.signed_in ? 'Signed in' : 'Signed out' },
  ])
</script>

{#if !details}
  <section class="metrics" aria-label="Hardware health">
    {#each metrics as metric}
      {@const Icon = metric.icon}
      <div class="panel">
        <span class="line"><Icon size={17} />{metric.name}</span>
        {#if metric.value === null}
          <p>Unavailable</p>
        {:else}
          <strong>{metric.value.toFixed(1)}<small>{metric.icon === Thermometer ? ' °C' : '%'}</small></strong>
          {#if metric.icon !== Thermometer}
            <progress aria-label={metric.name + ' used'} max="100" value={metric.value}></progress>
          {/if}
          <p><small>{metric.detail}</small></p>
        {/if}
      </div>
    {/each}
  </section>
  <p>{report.compatible ? 'Compatible Pi OS' : 'Unsupported system'} · Uptime: {report.uptime_seconds == null ? 'Unavailable' : `${(report.uptime_seconds / 3600).toFixed(1)} hours`}</p>
{/if}
<section class="panel">
  <h2>Service status</h2>
  {#each rows as row}
    <div class="row">
      <b>{row.name}</b>
      <span class:good={['Running','Signed in'].includes(row.state)}>{row.state}</span>
    </div>
  {/each}
</section>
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
  .metrics small { font-size: .82rem }
</style>
