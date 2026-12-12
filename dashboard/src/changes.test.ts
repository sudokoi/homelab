import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { ApiError, request, type Snapshot } from './api'
import { Dashboard } from './dashboard.svelte'
import { newProfile } from './profiles'

vi.mock('./api', async importOriginal => ({
  ...await importOriginal<typeof import('./api')>(),
  request: vi.fn(),
}))

const api = vi.mocked(request)
const profile = { name: 'office', effective: newProfile(), overrides: [] }
const observed_at = 1800000000
const snapshot: Snapshot = {
  id: 'first', profile,
  report: {
    observed_at, compatible: true, hostname: 'pi', architecture: 'aarch64', model: null,
    uptime_seconds: null, cpu_percent: null, temperature_c: null, memory: null, disk: null,
    warnings: [], incompatible: [],
    services: {
      tailscale: { service: { installed: true, active: true, version: null }, backend: 'Running',
        desired: profile.effective.tailscale, addresses: [], health: [], conflict: null },
      caddy: { service: { installed: true, active: true, version: null }, desired: null,
        web_listeners: [], conflict: 'Custom configuration' },
      connect: { installed: false, signed_in: null, remote_shell: null },
    },
  },
}
const plan = { id: 'reviewed', plan: { observed_at, profile: 'office', blockers: [], steps: [], guidance: [] } }
const configuration = { kind: 'configuration', reconcile: false } as const

function setup() {
  const ui = new Dashboard()
  ui.profiles = [profile]
  ui.selected = profile.name
  ui.snapshot = snapshot
  vi.spyOn(ui, 'sync').mockResolvedValue()
  return ui
}

beforeEach(() => {
  vi.useFakeTimers()
  vi.setSystemTime(observed_at * 1000)
  vi.stubGlobal('sessionStorage', { setItem: vi.fn() })
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  api.mockReset()
})

it('pins the reviewed plan through live observations and prevents double submission', async () => {
  const ui = setup()
  api.mockResolvedValueOnce(plan).mockResolvedValueOnce({ id: 'operation', status: 'completed', message: 'OK' })
  await ui.changes.prepare(configuration)
  ui.snapshot = { ...snapshot, id: 'new' }
  expect(ui.changes.review?.snapshot.id).toBe('first')
  await Promise.all([ui.changes.confirm({}), ui.changes.confirm({})])
  expect(api.mock.calls).toEqual([
    ['plan', { snapshot: 'first', reconcile: false }],
    ['apply', { plan: 'reviewed', access: {}, certificate_token: null }],
  ])
  expect(ui.changes.review).toBeUndefined()
  expect(ui.history[0].id).toBe('operation')
  expect(ui.sync).toHaveBeenCalledOnce()
})

it('prevents expired and blocked plans from being submitted', async () => {
  const ui = setup()
  api.mockResolvedValueOnce({ ...plan, plan: { ...plan.plan, blockers: ['Adoption required'] } })
    .mockResolvedValueOnce(plan)
  await ui.changes.prepare(configuration)
  await ui.changes.confirm({})
  ui.changes.cancel()
  await ui.changes.prepare(configuration)
  vi.advanceTimersByTime(121000)
  await ui.changes.confirm({})
  expect(api.mock.calls.map(([path]) => path)).toEqual(['plan', 'plan'])
})

it('discards an upgrade review that arrives after a profile switch', async () => {
  const ui = setup()
  api.mockResolvedValueOnce(plan)
  const preparing = ui.changes.prepare({ kind: 'upgrade', selection: { tailscale: true, caddy: false } })
  ui.select('other')
  await preparing
  await ui.changes.confirm({})
  expect(ui.changes.review).toBeUndefined()
  expect(api.mock.calls).toEqual([['upgrades/plan', { snapshot: 'first', tailscale: true, caddy: false }]])
})

it('allows explicit retry for a credential challenge but never replays an uncertain apply', async () => {
  const ui = setup()
  api.mockResolvedValueOnce(plan).mockRejectedValueOnce(new ApiError('Enter password', 'sudo'))
    .mockRejectedValueOnce(new TypeError('lost response'))
  await ui.changes.prepare(configuration)
  await ui.changes.confirm({})
  expect(ui.changes.accessError?.kind).toBe('sudo')
  await ui.changes.confirm({ sudo_password: 'test-only' })
  expect(ui.changes.review).toBeUndefined()
  expect(ui.changes.accessError).toBeUndefined()
  await ui.changes.confirm({})
  expect(api).toHaveBeenCalledTimes(3)
  expect(ui.changes.error).toContain('Activity')
})

it('rejects conflicting adoption and submits only explicitly reviewed services', async () => {
  const ui = setup()
  await ui.changes.prepare({ kind: 'adopt', selection: { tailscale: false, caddy: true } })
  expect(ui.changes.review).toBeUndefined()
  const selection = { tailscale: true, caddy: false }
  await ui.changes.prepare({ kind: 'adopt', selection })
  ui.snapshot = { ...snapshot, id: 'second' }
  expect(api).not.toHaveBeenCalled()
  await ui.changes.confirm({})
  expect(api.mock.calls).toEqual([['adopt', { snapshot: 'first', selection, access: {} }]])
})
