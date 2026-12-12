import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { ApiError, request } from './api'
import { Dashboard } from './dashboard.svelte'

vi.mock('./api', async importOriginal => ({
  ...await importOriginal<typeof import('./api')>(),
  request: vi.fn(),
}))

const api = vi.mocked(request)
const profiles = [{ name: 'office' }, { name: 'home' }]
const inspect = vi.fn()

beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal('sessionStorage', { getItem: () => null, setItem: vi.fn() })
  api.mockImplementation(async (path, data) => {
    switch (path) {
      case 'profiles': return profiles
      case 'operation': return null
      case 'observe': return inspect(data)
      case 'history': return []
      case 'health': return { alerts: [], samples: [] }
      default: throw Error(path)
    }
  })
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.resetAllMocks()
})

it('recovers after an unavailable Pi without erasing the last observation', async () => {
  const ui = new Dashboard()
  inspect.mockResolvedValueOnce({ report: { hostname: 'first' } })
    .mockRejectedValueOnce(new ApiError('offline', 'error'))
    .mockResolvedValueOnce({ report: { hostname: 'recovered' } })
  await ui.sync()
  vi.advanceTimersByTime(15000)
  await ui.sync()
  expect(ui.report?.hostname).toBe('first')
  expect(ui.inspectionError).toBe('offline')
  vi.advanceTimersByTime(15000)
  await ui.sync()
  expect(ui.inspectionError).toBe('')
  expect(ui.report?.hostname).toBe('recovered')
})

it('does not retry SSH authentication or send credentials in background requests', async () => {
  const ui = new Dashboard()
  inspect.mockRejectedValue(new ApiError('password required', 'password'))
  await ui.sync()
  vi.advanceTimersByTime(60000)
  await ui.sync()
  expect(ui.needsAccess).toBe(true)
  expect(inspect.mock.calls).toEqual([[{ profile: 'office' }]])
  expect(api.mock.calls.some(([path]) => path === 'inspect')).toBe(false)
})

it('keeps a newly saved profile local until the user connects', async () => {
  const ui = new Dashboard()
  ui.select('home', true)
  await ui.sync()
  vi.advanceTimersByTime(60000)
  await ui.sync()
  expect(ui.profile?.name).toBe('home')
  expect(inspect).not.toHaveBeenCalled()
})

it('continues to reconcile profiles during an edit and resumes inspection on cancel', async () => {
  const ui = new Dashboard()
  ui.editing = true
  await ui.sync()
  expect(ui.profile?.name).toBe('office')
  expect(inspect).not.toHaveBeenCalled()
  inspect.mockResolvedValue({ report: { hostname: 'office' } })
  ui.editing = false
  ui.inspect()
  await vi.advanceTimersByTimeAsync(0)
  expect(ui.report?.hostname).toBe('office')
})

it('does not inspect a replacement selection when a TOML save removes the selected Pi', async () => {
  const ui = new Dashboard()
  ui.select('removed', true)
  await ui.sync()
  expect(ui.profile?.name).toBe('office')
  expect(ui.saved).toBe(true)
  expect(inspect).not.toHaveBeenCalled()
})

it('discards a delayed response when the selected Pi changes', async () => {
  const ui = new Dashboard()
  let finish!: (data: unknown) => void
  inspect.mockReturnValueOnce(new Promise(resolve => { finish = resolve }))
    .mockResolvedValueOnce({ report: { hostname: 'home' } })
  await ui.sync()
  ui.select('home')
  finish({ report: { hostname: 'office' } })
  await vi.advanceTimersByTimeAsync(0)
  expect(ui.report?.hostname).toBe('home')
  expect(inspect).toHaveBeenCalledTimes(2)
})
