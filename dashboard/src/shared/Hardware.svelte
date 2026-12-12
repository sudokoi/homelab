<script lang="ts">
  import { Cpu, MemoryStick, HardDrive, Thermometer } from '@lucide/svelte'
  import type { Report } from '../api'
  let { report }: { report: Pick<Report, 'memory' | 'disk' | 'cpu_percent' | 'load' | 'temperature_c' | 'throttled'> } = $props()
  function capacity(data: Report['memory']) {
    return data ? `${(data.available_bytes / 2 ** 30).toFixed(1)} of ${(data.total_bytes / 2 ** 30).toFixed(1)} GiB free` : ''
  }
  function usage(data: Report['memory']) {
    return data?.total_bytes ? 100 * (1 - data.available_bytes / data.total_bytes) : null
  }
  const metrics = $derived([
    { name: 'CPU', icon: Cpu, value: report.cpu_percent, detail: report.load ? `Load ${report.load.map(n => n.toFixed(2)).join(' / ')}` : '' },
    { name: 'Memory', icon: MemoryStick, value: usage(report.memory), detail: capacity(report.memory) },
    { name: 'Disk', icon: HardDrive, value: usage(report.disk), detail: capacity(report.disk) },
    { name: 'Temperature', icon: Thermometer, value: report.temperature_c,
      detail: report.throttled == null ? 'Throttling unavailable' : report.throttled ? `Throttling flags 0x${report.throttled.toString(16)}` : 'No throttling flags' },
  ])
</script>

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
