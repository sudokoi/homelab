import type { Caddy } from './profiles'

export function monitorRoute(host: string, caddy: Caddy | null) {
  if (!caddy?.enabled) return { kind: 'disabled' } as const
  const name = host.split('.')[0]
  if (!name || host !== `${name}.${caddy.service_domain}`) return { kind: 'domain' } as const
  const route = { name, upstream: 'http://127.0.0.1:9100' }
  const current = caddy.routes.find(r => r.name === name)
  if (!current) return { kind: 'missing', host, route } as const
  if (current.response) return { kind: 'static', host, route, response: current.response } as const
  if (current.upstream !== route.upstream) return { kind: 'conflict' } as const
  return { kind: 'ready' } as const
}

export type RouteProposal = Extract<ReturnType<typeof monitorRoute>, { kind: 'static' | 'missing' }>

export function applyRouteDraft(host: string, caddy: Caddy | null, proposal: RouteProposal) {
  const current = monitorRoute(host, caddy)
  if (!caddy || host !== proposal.host || current.kind !== proposal.kind) return false
  if (current.kind === 'static') {
    if (proposal.kind !== 'static' || current.response.body !== proposal.response.body ||
        current.response.status !== proposal.response.status) return false
    caddy.routes = caddy.routes.map(r => r.name === current.route.name ? current.route : r)
  } else {
    caddy.routes.push(current.route)
  }
  return true
}
