import { expect, it, vi } from 'vitest'
import { request } from './api'
import { canKeepDraft, newProfile, reviewProfile } from './profiles'
import { applyRouteDraft, monitorRoute } from './pi-route'

vi.mock('./api', () => ({ request: vi.fn() }))

const lab = {
  ...newProfile(), host: 'lab.local', user: 'pi', baseline: 'existing',
  caddy: { enabled: true, service_domain: 'home.example.com', not_found_body: 'Not found',
    routes: [{ name: 'demo', response: { status: 200, body: 'Ready' } }] },
}
const config = { revision: 'original', text: '', settings: { profiles: { lab } }, overrides: { lab: ['host'] } }

it('offers a monitor route only for an unused hostname covered by the private wildcard', () => {
  const host = 'pi.home.example.com'
  const caddy = lab.caddy
  expect(monitorRoute('demo.home.example.com', caddy).kind).toBe('static')
  expect(monitorRoute('pi.other.home.example.com', caddy).kind).toBe('domain')
  expect(monitorRoute(host, null).kind).toBe('disabled')
  const next = monitorRoute(host, caddy)
  if (next.kind !== 'missing') throw Error('Expected a new route')
  const updated = { ...caddy, routes: [...caddy.routes, next.route] }
  expect(monitorRoute(host, updated).kind).toBe('ready')
  expect(monitorRoute(host, { ...caddy, routes: [{ name: 'pi', upstream: 'http://127.0.0.1:8096' }] }).kind).toBe('conflict')
})

it('replaces only the reviewed static page and rejects a changed response', () => {
  const host = 'demo.home.example.com'
  const other = { name: 'other', upstream: 'http://127.0.0.1:8096' }
  const draft = { ...lab.caddy, routes: [other, ...lab.caddy.routes] }
  const proposal = monitorRoute(host, structuredClone(draft))
  if (proposal.kind !== 'static') throw Error('Expected a static page')
  const changed = structuredClone(draft)
  changed.routes[1] = { name: 'demo', response: { status: 200, body: 'Changed' } }
  expect(applyRouteDraft(host, changed, proposal)).toBe(false)
  expect(applyRouteDraft(host, draft, proposal)).toBe(true)
  expect(draft.routes).toEqual([other, { name: 'demo', upstream: 'http://127.0.0.1:9100' }])
})

it('pins the loaded revision and isolates the review from later form edits', async () => {
  const draft = structuredClone(lab)
  draft.port = 2222
  const review = await reviewProfile(config, 'edit', 'lab', draft, '')
  draft.caddy.routes[0].response.body = 'Changed'
  expect(review).toEqual({ revision: 'original', name: 'lab', create: false, profile: { ...lab, port: 2222 } })
})

it('keeps edits only when another tab or CLI changed an unrelated profile', () => {
  const latest = { ...config, revision: 'updated', settings: { profiles: { lab, other: newProfile() } } }
  expect(canKeepDraft('edit', 'lab', config, latest)).toBe(true)
  expect(canKeepDraft('toml', 'lab', config, latest)).toBe(false)
  expect(canKeepDraft('edit', 'lab', config, { ...latest, overrides: {} })).toBe(false)
  expect(canKeepDraft('edit', 'lab', config, { ...latest, settings: { profiles: {} } })).toBe(false)
  expect(canKeepDraft('edit', 'lab', config, { ...latest, settings: { profiles: { lab: { ...lab, port: 2222 } } } })).toBe(false)
})

it('requires a new name and uses the controller-reviewed recipe rather than the draft services', async () => {
  const connection = { ...newProfile(), host: 'new.local', user: 'pi' }
  await expect(reviewProfile(config, 'import', ' lab ', connection, 'recipe')).rejects.toThrow('already exists')
  const imported = { ...connection, caddy: lab.caddy }
  vi.mocked(request).mockResolvedValueOnce(imported)
  const review = await reviewProfile(config, 'import', 'new', connection, 'recipe')
  expect(request).toHaveBeenCalledWith('recipes/review', { text: 'recipe', connection })
  expect(review.profile).toEqual(imported)
  expect(review.create).toBe(true)
})
