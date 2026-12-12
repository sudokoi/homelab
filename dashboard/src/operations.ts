import type { Step } from './api'

const names: Record<string, string> = {
  install_tailscale: 'Install Tailscale',
  start_tailscale: 'Start Tailscale',
  enable_forwarding: 'Enable IP forwarding',
  configure_tailscale: 'Configure Tailscale',
  authenticate_tailscale: 'Authenticate Tailscale',
  stop_tailscale: 'Stop Tailscale',
  install_caddy: 'Install Caddy',
  store_certificate_credential: 'Save certificate credentials',
  configure_caddy: 'Configure Caddy',
  stop_caddy: 'Stop Caddy',
  upgrade_tailscale: 'Upgrade Tailscale',
  upgrade_caddy: 'Upgrade Caddy',
}

export function stepName({ kind }: Step) {
  if (typeof kind === 'string') return names[kind] ?? 'Configuration step'
  const [key, target] = Object.entries(kind)[0] ?? []
  return target ? `${names[key] ?? 'Upgrade'} to ${target.version}` : 'Configuration step'
}

export function duration(seconds: number) {
  const minutes = Math.floor(seconds / 60)
  return minutes ? `${minutes}m ${seconds % 60}s` : `${seconds}s`
}
