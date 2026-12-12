<script lang="ts">
  import type { Settings, EditorMode, Caddy } from './profiles'
  let { draft = $bindable(), profileName = $bindable(), mode, overrides }: {
    draft: Settings; profileName: string; mode: EditorMode; overrides: string[]
  } = $props()
  let removed = $state<Caddy>()
  const thresholds = [
    ['interval_seconds', 'Interval (seconds)', 60, 86400],
    ['temperature_c', 'Temperature alert (°C)', 1, 150],
    ['disk_free_percent', 'Disk free alert (%)', 1, 99],
    ['memory_free_percent', 'Memory free alert (%)', 1, 99],
    ['certificate_days', 'Certificate expiry (days)', 1, 365],
  ] as const
</script>

{#if overrides.length}<p>Read-only environment overrides: {overrides.join(', ')}. The fields show the saved values.</p>{/if}
<div class="fields">
  <label>Profile name<input required disabled={mode === 'edit'} bind:value={profileName} placeholder="office" /></label>
  <label>Hostname or IP address<input required disabled={overrides.includes('host')} bind:value={draft.host} placeholder="raspberrypi.local" /></label>
  <label>SSH user<input required disabled={overrides.includes('user')} bind:value={draft.user} /></label>
  <label>SSH port<input required type="number" min="1" max="65535" bind:value={draft.port} /></label>
</div>
<details open={!!draft.identity_file || !!draft.known_hosts_file}>
  <summary>SSH files</summary>
  <p>Enter paths on the controller, not key contents. Leave the private key blank to use the SSH agent.</p>
  <label>Private key path<input disabled={overrides.includes('identity_file')} bind:value={draft.identity_file} /></label>
  <label>Known hosts path<input bind:value={draft.known_hosts_file} /></label>
</details>
<details>
  <summary>Monitoring · {draft.monitoring.enabled ? 'On' : 'Off'}</summary>
  <label><input type="checkbox" bind:checked={draft.monitoring.enabled} /> Monitor while the controller is running</label>
  <p>Uses the saved SSH key or agent. The controller retains samples for 30 days.</p>
  <div class="fields">
    {#each thresholds as [key, label, min, max]}
      <label>{label}<input type="number" required {min} {max} bind:value={draft.monitoring[key]} /></label>
    {/each}
  </div>
</details>
{#if mode !== 'import'}
  <details>
    <summary>Tailscale · {draft.tailscale.enabled ? 'Enabled' : 'Disabled'}</summary>
    <label><input type="checkbox" bind:checked={draft.tailscale.enabled} /> Enable Tailscale</label>
    <label>Advertised IPv4 subnets (comma-separated)
      <input placeholder="192.168.1.0/24" disabled={overrides.includes('tailscale.advertise_routes')}
        value={draft.tailscale.advertise_routes.join(', ')}
        onchange={e => draft.tailscale.advertise_routes = e.currentTarget.value.split(',').map(s => s.trim()).filter(Boolean)} />
    </label>
    <label><input type="checkbox" disabled={overrides.includes('tailscale.advertise_exit_node')} bind:checked={draft.tailscale.advertise_exit_node} /> Advertise as an exit node</label>
    <p>Approve routes and select the exit node separately in Tailscale.</p>
  </details>
  <details>
    <summary>Private web services · {draft.caddy ? draft.caddy.enabled ? 'Enabled' : 'Disabled' : 'Unmanaged'}</summary>
    <label><input type="checkbox" checked={!!draft.caddy} onchange={e => {
      if (e.currentTarget.checked) draft.caddy = removed ?? { enabled: true, service_domain: '', not_found_body: 'Not found', routes: [] }
      else { removed = draft.caddy ?? undefined; draft.caddy = null }
    }} /> Manage Caddy</label>
    <p>Removing settings leaves Caddy unmanaged. To stop it, keep the settings and disable Caddy.</p>
    {#if draft.caddy}
      <label><input type="checkbox" bind:checked={draft.caddy.enabled} /> Enable Caddy</label>
      <label>Service domain<input required placeholder="home.example.com" bind:value={draft.caddy.service_domain} /></label>
      <label>Unmatched-host response<textarea rows="2" bind:value={draft.caddy.not_found_body}></textarea></label>
      {#each draft.caddy.routes as route, i (route)}
        <fieldset class="route">
          <legend>Route {i + 1}</legend>
          <label>Service name<input required placeholder="media" bind:value={route.name} /></label>
          <label>Route type
            <select value={route.response ? 'response' : 'proxy'} onchange={e => {
              if (e.currentTarget.value === 'response') {
                delete route.upstream
                route.response = { status: 200, body: '' }
              } else {
                delete route.response
                route.upstream = ''
              }
            }}>
              <option value="proxy">Reverse proxy</option><option value="response">Static response</option>
            </select>
          </label>
          {#if route.response}
            <label>HTTP status<input required type="number" min="200" max="599" bind:value={route.response.status} /></label>
            <label>Response body<textarea bind:value={route.response.body}></textarea></label>
          {:else}
            <label>Upstream URL<input required type="url" placeholder="http://127.0.0.1:8080" bind:value={route.upstream} /></label>
          {/if}
          <button type="button" onclick={() => draft.caddy?.routes.splice(i, 1)}>Remove route {i+1}</button>
        </fieldset>
      {/each}
      <button type="button" onclick={() => draft.caddy?.routes.push({ name: '', upstream: '' })}>Add service route</button>
      {@const label = draft.host.split('.')[0]}
      {#if label && draft.host === `${label}.${draft.caddy.service_domain}` && !draft.caddy.routes.some(r => r.name === label)}
        <button type="button" onclick={() => draft.caddy?.routes.push({name: label, upstream: 'http://127.0.0.1:9100'})}>Add Pi monitor route for {draft.host}</button>
      {/if}
    {/if}
  </details>
{/if}
