<script lang="ts">
  import type { Settings } from './profiles'
  let { name, profile, original }: { name: string; profile: Settings; original?: Settings } = $props()
  const monitoring = $derived(profile.monitoring)
  const ts = $derived(profile.tailscale)
</script>

<h2>{name}</h2>
<p>{profile.user}@{profile.host} · Port {profile.port}</p>
<p>{profile.identity_file || 'SSH agent'} · {profile.known_hosts_file || 'Default known hosts'}</p>
{#if original?.baseline && (original.host !== profile.host || original.port !== profile.port || original.user !== profile.user)}
  <p role="alert">Changing the connection clears the saved device baseline.</p>
{/if}
<h2>Monitoring · {monitoring.enabled ? `Every ${monitoring.interval_seconds}s` : 'Off'}</h2>
<p>Temperature {monitoring.temperature_c} °C · Free disk {monitoring.disk_free_percent}% · Free memory {monitoring.memory_free_percent}% · Certificate expiry {monitoring.certificate_days} days</p>
<h2>Tailscale · {ts.enabled ? 'Enabled' : 'Disabled'}</h2>
<p>Advertised subnets: {ts.advertise_routes.join(', ') || 'None'}</p>
<p>Advertise exit node: {ts.advertise_exit_node ? 'Yes' : 'No'}</p>
<h2>Caddy · {profile.caddy ? profile.caddy.enabled ? 'Enabled' : 'Disabled' : 'Unmanaged'}</h2>
{#if profile.caddy}
  <p>{profile.caddy.service_domain} · Unmatched hosts: {profile.caddy.not_found_body}</p>
  {#each profile.caddy.routes as route}
    <div class="row"><b>{route.name}.{profile.caddy.service_domain}</b>
      {#if route.response}<pre>HTTP {route.response.status} · {route.response.body}</pre>{:else}{route.upstream}{/if}
    </div>
  {/each}
  <p>Check DNS records and upstream addresses. Supply certificate credentials separately when applying changes.</p>
{/if}
<p>Saving updates the local profile only.</p>
