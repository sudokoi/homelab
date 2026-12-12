import type { Settings } from './profiles'

export interface Profile {
  name: string
  effective: Settings
  overrides: string[]
}

export interface Snapshot { id: string; profile: Profile; report: Report }
export interface Access {
  approved_fingerprint?: string
  password?: string
  key_passphrase?: string
  sudo_password?: string
}
export interface Verification {
  observed_at: number
  checks: { category: string; target: string; status: string; detail: string }[]
}
export interface Step { kind: string | Record<string, { version: string }>; description: string }
export interface Plan {
  id: string
  plan: { profile: string; observed_at: number; steps: Step[]; blockers: string[]; guidance: string[] }
}

interface Capacity { total_bytes: number; available_bytes: number }
interface Service { installed: boolean; active: boolean | null; enabled?: boolean | null; version: string | null }

export interface Report {
  observed_at: number
  hostname: string
  architecture: string
  model: string | null
  uptime_seconds: number | null
  load?: number[] | null
  throttled?: number | null
  cpu_percent: number | null
  temperature_c: number | null
  memory: Capacity | null
  disk: Capacity | null
  warnings: string[]
  compatible: boolean
  incompatible: string[]
  services: {
    monitor?: Service | null
    subnets?: string[]
    ipv4_forwarding?: boolean | null
    ipv6_forwarding?: boolean | null
    tailscale: { service: Service; backend: string | null; addresses: string[]; health: string[]
      desired: Settings['tailscale'] | null; conflict: string | null; auth_url?: string | null
      approved_routes?: string[] | null; key_expiry?: string | null }
    caddy: { service: Service; web_listeners: string[]; desired: Settings['caddy']; conflict: string | null
      cloudflare_module?: boolean; credential_file_present?: boolean | null }
    connect: { installed: boolean; signed_in: boolean | null; remote_shell: string | null
      screen_sharing?: string | null; linger?: boolean | null }
  }
}

export interface Diagnostic { severity: string; title: string; detail: string; actions: string[] }
export interface Sample {
  observed_at: number
  connected: boolean
  cpu_percent: number | null
  temperature_c: number | null
  memory_free_percent: number | null
  disk_free_percent: number | null
  diagnostics: Diagnostic[]
}
export interface Health {
  alerts: { id: string; first_seen: number; last_seen: number; resolved_at: number | null; diagnostic: Diagnostic }[]
  samples: Sample[]
}

interface Release { version: string; url: string; preview: boolean }
export interface Catalog {
  checked_at: number
  current: string
  homelab: Release | null
  tailscale: Release | null
  caddy: Release | null
  errors: string[]
}

export interface Operation {
  id: string
  profile: string
  status: string
  started_at: number
  updated_at: number
  message: string
  steps: { status: string; step: Step }[]
  events: { at: number; message: string }[]
}

export class ApiError extends Error {
  kind: string
  fingerprint?: string
  constructor(message: string, kind: string, fingerprint?: string) {
    super(message)
    this.kind = kind
    this.fingerprint = fingerprint
  }
}

export function challenge(error: unknown) {
  return error instanceof ApiError && ['unknown_host', 'password', 'passphrase', 'sudo'].includes(error.kind)
    ? error : undefined
}

export async function request<T>(path: string, body?: unknown): Promise<T> {
  const response = await fetch(`/api/${path}`, body === undefined ? {} : {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
  if (!response.ok) {
    const error = await response.json().catch(() => ({}))
    throw new ApiError(error.message ?? `Controller returned ${response.status}`,
      response.status === 401 ? 'session' : error.kind ?? 'error', error.fingerprint)
  }
  return response.json()
}

export function message(error: unknown) {
  return error instanceof ApiError ? error.message : 'Cannot reach the local controller.'
}

export async function launch() {
  const token = new URLSearchParams(location.hash.slice(1)).get('token')
  if (token) {
    history.replaceState(null, '', '/')
    await request('session', { token })
  }
}
