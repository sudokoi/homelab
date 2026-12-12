import type { Sample } from './api'

export const metrics = [
  ['cpu_percent', 'CPU usage', '%'],
  ['temperature_c', 'Temperature', '°C'],
  ['memory_free_percent', 'Free memory', '%'],
  ['disk_free_percent', 'Free disk', '%'],
] as const

export function trend(samples: Sample[], metric: typeof metrics[number][0], days: number, end: number) {
  const span = days * 86400
  const points = samples.flatMap(sample => {
    const value = sample[metric]
    if (!sample.connected || value == null || sample.observed_at < end - span) return []
    return [{ at: sample.observed_at, value }]
  })
  const values = points.map(p => p.value)
  const min = Math.min(0, ...values)
  const max = Math.max(100, ...values)
  let previous = 0
  let path = ''
  const coordinates = points.map(({ at, value }) => {
    const x = 4 + 392 * (1 - (end - at) / span)
    const y = 104 - 100 * (value - min) / (max - min)
    // The controller returns one sample per 6-minute bucket per day of range.
    const bucket = Math.floor(at / (days * 360))
    path += `${previous && bucket === previous + 1 ? 'L' : 'M'}${x},${y}`
    previous = bucket
    return { x, y, at, value }
  })
  return { coordinates, path, min, max }
}
