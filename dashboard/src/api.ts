export interface Profile {
  name: string
  effective: { host: string; user: string; port: number; monitoring: { enabled: boolean } }
}

interface Capacity { total_bytes: number; available_bytes: number }
interface Service { installed: boolean; active: boolean | null; version: string | null }

export interface Report {
  observed_at: number
  hostname: string
  architecture: string
  model: string | null
  uptime_seconds: number | null
  cpu_percent: number | null
  temperature_c: number | null
  memory: Capacity | null
  disk: Capacity | null
  warnings: string[]
  incompatible: string[]
  services: {
    tailscale: { service: Service; backend: string | null; addresses: string[]; health: string[] }
    caddy: { service: Service; web_listeners: string[] }
    connect: { installed: boolean; signed_in: boolean | null; remote_shell: string | null }
  }
}

export interface Health {
  alerts: { id: string; resolved_at: number | null; diagnostic: { title: string; detail: string; actions: string[] } }[]
  samples: { observed_at: number; cpu_percent: number | null; temperature_c: number | null; connected: boolean }[]
}

export interface Operation {
  id: string
  profile: string
  status: string
  updated_at: number
  message: string
  events: { at: number; message: string }[]
}

export class ApiError extends Error {
  kind: string
  constructor(message: string, kind: string) {
    super(message)
    this.kind = kind
  }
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
      response.status === 401 ? 'session' : error.kind ?? 'error')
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
