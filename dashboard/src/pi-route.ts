import type { Caddy } from './profiles'

export function monitorRoute(host: string, caddy: Caddy | null) {
  if (!caddy?.enabled) return { kind: 'disabled' } as const
  const name = host.split('.')[0]
  if (!name || host !== `${name}.${caddy.service_domain}`) return { kind: 'domain' } as const
  const route = { name, upstream: 'http://127.0.0.1:9100' }
  const current = caddy.routes.find(r => r.name === name)
  if (!current) return { kind: 'missing', route } as const
  if (current.response || current.upstream !== route.upstream) return { kind: 'conflict' } as const
  return { kind: 'ready' } as const
}
