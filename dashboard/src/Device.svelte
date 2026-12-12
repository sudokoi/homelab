<script lang="ts">
  import { Cpu, MemoryStick, HardDrive, Thermometer } from '@lucide/svelte'
  import type { Report } from './api'

  let { report, details }: { report: Report; details: boolean } = $props()
  const services = $derived(report.services)
  function usage(data: Report['memory']) {
    return data?.total_bytes ? 100 * (1 - data.available_bytes / data.total_bytes) : null
  }
  function status(service: Report['services']['caddy']['service']) {
    if (!service.installed) return 'Not installed'
    return service.active === null ? 'Unknown' : service.active ? 'Running' : 'Stopped'
  }
  const metrics = $derived([
    { name: 'CPU', icon: Cpu, value: report.cpu_percent },
    { name: 'Memory', icon: MemoryStick, value: usage(report.memory) },
    { name: 'Disk', icon: HardDrive, value: usage(report.disk) },
    { name: 'Temperature', icon: Thermometer, value: report.temperature_c },
  ])
  const rows = $derived([
    { name: 'Tailscale', state: services.tailscale.backend || status(services.tailscale.service),
      info: [services.tailscale.service.version, ...services.tailscale.addresses, ...services.tailscale.health] },
    { name: 'Caddy', state: status(services.caddy.service),
      info: [services.caddy.service.version, ...services.caddy.web_listeners] },
    { name: 'Raspberry Pi Connect', state: !services.connect.installed ? 'Not installed' :
      services.connect.signed_in === null ? 'Unknown' : services.connect.signed_in ? 'Signed in' : 'Signed out',
      info: [services.connect.remote_shell] },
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
        {/if}
      </div>
    {/each}
  </section>
{/if}
<section class="panel">
  <h2>Service status</h2>
  {#each rows as row}
    <div class="row">
      <div><b>{row.name}</b>
        {#if details && row.info.some(Boolean)}<p>{row.info.filter(Boolean).join(' · ')}</p>{/if}
      </div>
      <span class:good={['Running','Signed in'].includes(row.state)}>{row.state}</span>
    </div>
  {/each}
</section>
