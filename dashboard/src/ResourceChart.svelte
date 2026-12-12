<script lang="ts">
  import { ArrowUpRight } from '@lucide/svelte'
  import type { Dashboard } from './dashboard.svelte'

  let { readings, navigate }: { readings: Dashboard['readings']; navigate: (name: string) => void } = $props()
  const series = ['cpu', 'memory'] as const
  const end = $derived(readings.at(-1)?.at ?? 0)
  const span = $derived(Math.max(60, end - (readings[0]?.at ?? end)))
  const clock = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23' })

  function line(key: typeof series[number]) {
    let path = ''
    const points = readings.flatMap((sample, index) => {
      const value = sample[key]
      if (value == null) return []
      const x = 4 + 392 * (1 - (end - sample.at) / span)
      const y = 104 - value
      const prev = readings[index - 1]
      path += `${prev?.[key] != null && sample.at - prev.at <= 45 ? 'L' : 'M'}${x},${y}`
      return [{ x, y, value, at: sample.at }]
    })
    return { path, points }
  }
</script>

<section class="panel chart">
  <div class="heading">
    <h2>Resource usage</h2>
    <button class="link" onclick={() => navigate('Health')}>History <ArrowUpRight size={15}/></button>
  </div>
  <div class="legend">
    <span class="cpu">CPU</span><span class="memory">Memory</span>
    <small>{readings.length < 2 ? 'Collecting samples' : `${Math.ceil(span / 60)} min · this tab`}</small>
  </div>
  <div class="plot">
    <div class="scale"><span>100%</span><span>50%</span><span>0%</span></div>
    <svg viewBox="0 0 400 108" preserveAspectRatio="none" role="img" aria-label="CPU and memory usage over the last {span} seconds. Current readings above.">
      <path stroke="var(--line)" stroke-dasharray="4 4" d="M4 4H396 M4 54H396 M4 104H396"/>
      {#each series as key}
        {@const data = line(key)}
        <g class={key}>
          <path d={data.path} fill="none" stroke="currentColor" vector-effect="non-scaling-stroke" stroke-width="2.3" stroke-linejoin="round"/>
          {#each data.points as point, i}
            <circle cx={point.x} cy={point.y} r={i === data.points.length - 1 ? 3 : 1.6} fill="currentColor">
              <title>{clock.format(point.at * 1000)} · {key === 'cpu' ? 'CPU' : 'Memory'} {point.value.toFixed(1)}%</title>
            </circle>
          {/each}
        </g>
      {/each}
    </svg>
    <div class="axis">
      {#each [1, .5, 0] as fraction}<span>{clock.format((end - span * fraction) * 1000)}</span>{/each}
    </div>
  </div>
</section>

<style>
  .chart { display: flex; flex-direction: column; gap: .8rem }
  .legend, .axis, .scale { display: flex; color: var(--muted); font-size: .8rem; justify-content: space-between }
  .legend { gap: 1rem; flex-wrap: wrap; justify-content: start; font-size: .9rem }
  .legend small { margin-left: auto; font-size: .85em }
  .cpu { --series: var(--accent) }
  .memory { --series: var(--positive) }
  g { color: var(--series) }
  .legend span::before { content: ''; display: inline-block; background: var(--series); width: 10px; height: 3px; vertical-align: middle; margin-right: 6px }
  .plot { display: grid; grid-template-columns: auto 1fr; gap: .35rem .6rem; flex: 1; min-height: 148px }
  .scale { flex-direction: column; text-align: right }
  svg { width: 100%; height: 100%; min-width: 0 }
  .axis { grid-column: 2 }
</style>
