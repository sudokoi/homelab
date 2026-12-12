<script lang="ts">
  type Point = { at:number; metric:number; min:number; max:number; avg:number }
  type History = { step:number; points:Point[]; alerts:[number,string][] }
  let { alerts }: { alerts:boolean } = $props()
  let hours = $state(24)
  let history = $state.raw<History>()
  let error = $state(false)
  const time = (at:number) => new Date(at*1000).toLocaleString()

  $effect(() => {
    const url = `/api/history/${hours}`
    const abort = new AbortController()
    history = undefined
    error = false
    async function refresh() {
      try {
        const res = await fetch(url, { signal: abort.signal })
        if (!res.ok) throw Error()
        const next = await res.json()
        if (!abort.signal.aborted) { history = next; error = false }
      } catch { if (!abort.signal.aborted) error = true }
    }
    void refresh()
    const timer = setInterval(refresh,60000)
    return () => { clearInterval(timer); abort.abort() }
  })

  function plot(points:Point[], step:number) {
    const end = history?.points.at(-1)?.at ?? 0
    let path = ''
    const max = Math.max(100,...points.map(p => p.max))
    const dots = points.map((p,i) => {
      const x = 4+592*(1-(end-p.at)/(hours*3600))
      const y = 104-100*p.avg/max
      path += `${i && p.at-points[i-1].at === step ? 'L' : 'M'}${x},${y}`
      return {x,y,p}
    })
    return {dots,path,max}
  }
</script>

<div class="actions segmented">
  {#each [1,24,168,720] as range}
    <button aria-pressed={hours===range} onclick={() => hours=range}>{range<=24 ? `${range}h` : `${range/24}d`}</button>
  {/each}
</div>
{#if error}<p role="alert">History unavailable. Retrying automatically.</p>
{:else if !history}<p>Loading history…</p>
{:else if alerts}
  <section class="panel">
    <h2>Recent alert samples</h2>
    {#each history.alerts as [at,message]}
      <div class="row">{message}<time>{time(at)}</time></div>
    {:else}<p>No alerts recorded in this period.</p>{/each}
  </section>
{:else if !history.points.length}
  <p>Waiting for history. Samples are saved once a minute.</p>
{:else}
  <p>Bucket averages through {time(history.points.at(-1)!.at)} · {history.step}s resolution</p>
  {#each ['CPU usage','Memory used','Root disk used','Temperature'] as name,i}
    {@const unit = i===3 ? '°C' : '%'}
    {@const points = history.points.filter(p => p.metric===i)}
    {@const chart = plot(points,history.step)}
    <section class="panel">
      <h2>{name}</h2>
      {#if points.length}
        <div class="heading">
          <span>Min {Math.min(...points.map(p => p.min)).toFixed(1)}{unit}</span>
          <span>Max {Math.max(...points.map(p => p.max)).toFixed(1)}{unit}</span>
        </div>
        <svg viewBox="0 0 600 108" role="img" aria-label="{name} over {hours} hours, scale 0 to {chart.max}{unit}">
          <path d="M4 4H596 M4 54H596 M4 104H596" stroke="var(--line)"/>
          <path d={chart.path} stroke="var(--accent)" fill="none"/>
          {#each chart.dots as {x,y,p}}
            <circle cx={x} cy={y} r="1.3" fill="var(--accent)"><title>{time(p.at)} · {p.avg.toFixed(1)}{unit}</title></circle>
          {/each}
        </svg>
      {:else}<p>No measurements recorded.</p>{/if}
    </section>
  {/each}
{/if}
