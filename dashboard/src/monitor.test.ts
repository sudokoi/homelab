import { afterEach, expect, it, vi } from 'vitest'
import { request, type Sample } from './api'
import { Dashboard } from './dashboard.svelte'
import { trend } from './trends'

vi.mock('./api', async importOriginal => ({
  ...await importOriginal<typeof import('./api')>(),
  request: vi.fn(),
}))

afterEach(() => {
  vi.unstubAllGlobals()
  vi.resetAllMocks()
})

it('distinguishes zero from missing data and leaves gaps between measurements', () => {
  const sample = (bucket: number, cpu_percent: number | null, connected = true): Sample => ({
    observed_at: bucket * 360, connected, cpu_percent, temperature_c: null,
    memory_free_percent: null, disk_free_percent: null, diagnostics: [],
  })
  const chart = trend([
    sample(10, 0), sample(11, 25), sample(12, null), sample(13, 40),
    sample(14, 90, false), sample(15, 10),
  ], 'cpu_percent', 1, 15 * 360)
  expect(chart.coordinates.map(point => point.value)).toEqual([0, 25, 40, 10])
  expect(chart.path.match(/[ML]/g)).toEqual(['M', 'L', 'M', 'M'])
})

it('discards a delayed response for a superseded history range', async () => {
  const ui = new Dashboard()
  ui.selected = 'office'
  let finish!: (result: unknown) => void
  vi.mocked(request).mockReturnValueOnce(new Promise(resolve => { finish = resolve }))
    .mockResolvedValueOnce({ samples: [], alerts: [] })
  const pending = ui.monitor.load(30)
  await ui.monitor.load(7)
  finish({ samples: [{ observed_at: 100 }], alerts: [] })
  await pending
  expect(ui.monitor.days).toBe(7)
  expect(ui.monitor.history?.samples).toHaveLength(0)
})

it('notifies only for newly opened alerts, never on initial load or a profile switch', async () => {
  const ui = new Dashboard()
  ui.selected = 'lab'
  const notify = vi.fn(function () {})
  vi.stubGlobal('Notification', notify)
  ui.monitor.notifications = true
  const load = async (id: string) => {
    vi.mocked(request).mockResolvedValueOnce({ samples: [], alerts: [{ id, resolved_at: null }] })
    await ui.monitor.load()
  }
  await load('existing')
  expect(notify).not.toHaveBeenCalled()
  await load('new')
  await load('new')
  ui.monitor.reset()
  ui.selected = 'other'
  await load('another')
  expect(notify).toHaveBeenCalledOnce()
})
