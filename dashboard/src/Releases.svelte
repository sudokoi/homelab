<script lang="ts">
  import { request, message, type Catalog } from './api'
  let catalog = $state.raw<Catalog>()
  let previews = $state(false)
  let loading = $state(false)
  let error = $state('')

  async function check() {
    loading = true
    error = ''
    catalog = undefined
    try {
      catalog = await request<Catalog>('updates', { previews })
    } catch (cause) {
      error = message(cause)
    } finally {
      loading = false
    }
  }
</script>

<section class="panel">
  <h2>Controller and service releases</h2>
  <p>Check official release sources from this controller. Review Pi service upgrades in Changes.</p>
  <label><input type="checkbox" disabled={loading} bind:checked={previews} onchange={() => catalog = undefined}/> Include Homelab preview releases</label>
  <button class="primary" disabled={loading} onclick={check}>{loading ? 'Checking…' : 'Check releases'}</button>
  {#if error}<p role="alert">{error}</p>{/if}
  {#if catalog}
    <p>Running Homelab {catalog.current} · Checked {new Date(catalog.checked_at * 1000).toLocaleString()}</p>
    {#each catalog.errors as issue}<p role="alert">{issue}</p>{/each}
    {#each ['homelab', 'tailscale', 'caddy'] as key}
      {@const release = catalog[key as 'homelab' | 'tailscale' | 'caddy']}
      {#if release}
        <div class="row">
          <b>{key === 'homelab' ? 'Homelab' : key === 'tailscale' ? 'Tailscale' : 'Caddy'} {release.version}{release.preview ? ' · Preview' : ''}</b>
          <a href={release.url} target="_blank" rel="noreferrer">Release notes ↗</a>
        </div>
      {/if}
    {/each}
    {#if catalog.homelab && catalog.homelab.version !== catalog.current}
      <details>
        <summary>Install Homelab {catalog.homelab.version}</summary>
        <p>Check the version before replacing a newer build. Copy this command, stop the controller, run the command and restart Homelab.</p>
        <pre>curl -fsSL https://raw.githubusercontent.com/sudokoi/homelab/main/scripts/install-homelab.sh | HOMELAB_VERSION={catalog.homelab.version} sh</pre>
      </details>
    {/if}
  {/if}
</section>
