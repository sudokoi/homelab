import { request } from './api'

export type EditorMode = 'create' | 'edit' | 'import' | 'export' | 'toml'
export interface Caddy {
  enabled: boolean
  service_domain: string
  not_found_body: string
  routes: { name: string; upstream?: string; response?: { body: string; status: number } }[]
}

export interface Settings {
  host: string
  user: string
  port: number
  identity_file: string | null
  known_hosts_file: string | null
  baseline: string | null
  tailscale: { enabled: boolean; advertise_routes: string[]; advertise_exit_node: boolean }
  caddy: Caddy | null
  monitoring: {
    enabled: boolean
    interval_seconds: number
    temperature_c: number
    disk_free_percent: number
    memory_free_percent: number
    certificate_days: number
  }
}

export interface Configuration {
  revision: string
  text: string
  settings: { profiles: Record<string, Settings> }
  overrides: Record<string, string[]>
}

// An unrelated edit can be reconciled without overwriting the user's draft.
// Whole-file edits and changes to the same profile require starting over.
export function canKeepDraft(mode: EditorMode, name: string, original: Configuration, latest: Configuration) {
  if (mode === 'toml') return false
  if (mode !== 'edit') return true
  return Object.hasOwn(latest.settings.profiles, name)
    && JSON.stringify(original.settings.profiles[name]) === JSON.stringify(latest.settings.profiles[name])
    && JSON.stringify(original.overrides[name]) === JSON.stringify(latest.overrides[name])
}

export function newProfile(): Settings {
  return {
    host: '', user: '', port: 22, identity_file: null, known_hosts_file: null, baseline: null,
    tailscale: { enabled: true, advertise_routes: [], advertise_exit_node: false },
    caddy: null,
    monitoring: {
      enabled: false, interval_seconds: 300, temperature_c: 80, disk_free_percent: 10,
      memory_free_percent: 5, certificate_days: 14,
    },
  }
}

export async function reviewProfile(config: Configuration, mode: EditorMode, name: string,
  draft: Settings, source: string) {
  const create = mode !== 'edit'
  if (!name.trim()) throw new Error('Enter a profile name.')
  if (create && Object.hasOwn(config.settings.profiles, name.trim())) {
    throw new Error('Choose a new profile name. This one already exists.')
  }
  const connection = structuredClone(draft)
  connection.host = connection.host.trim()
  connection.user = connection.user.trim()
  connection.identity_file = connection.identity_file?.trim() || null
  connection.known_hosts_file = connection.known_hosts_file?.trim() || null
  const profile = mode === 'import'
    ? await request<Settings>('recipes/review', { text: source, connection })
    : connection
  return { revision: config.revision, name: name.trim(), create, profile }
}
