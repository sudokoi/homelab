<script lang="ts">
  import { message, request } from './api'

  let { close, saved }: { close: () => void; saved: (name: string) => void } = $props()
  let name = $state('')
  let host = $state('')
  let user = $state('')
  let port = $state(22)
  let identity = $state('')
  let review = $state(false)
  let busy = $state(false)
  let error = $state('')

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (busy) return
    error = ''
    if (!review) {
      review = true
      return
    }
    busy = true
    try {
      const { revision } = await request<{revision: string}>('configuration')
      await request('profiles/save', {
        revision, name: name.trim(), create: true,
        profile: { host: host.trim(), user: user.trim(), port, identity_file: identity.trim() || null },
      })
      saved(name.trim())
    } catch (cause) {
      error = message(cause)
    } finally {
      busy = false
    }
  }
</script>

<form class="panel narrow" onsubmit={submit}>
  <h1>{review ? 'Review profile' : 'Add a Raspberry Pi'}</h1>
  <p>Save connection details on this controller. You choose when to connect.</p>
  {#if review}
    <h2>{name}</h2>
    <p>{user}@{host} · Port {port}</p>
    <p>{identity || 'Default SSH authentication'}</p>
    <p>Tailscale is enabled in the desired configuration. No changes will be applied to the Pi.</p>
  {:else}
    <label>Profile name<input required bind:value={name} placeholder="office" /></label>
    <label>Hostname or IP address<input required bind:value={host} placeholder="raspberrypi.local" /></label>
    <label>SSH user<input required bind:value={user} /></label>
    <label>SSH port<input required type="number" min="1" max="65535" bind:value={port} /></label>
    <label>Private key path on controller (optional)<input bind:value={identity} /></label>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="actions">
    <button class="primary" disabled={busy}>{busy ? 'Saving…' : review ? 'Save profile' : 'Review profile'}</button>
    <button type="button" disabled={busy} onclick={() => review ? review = false : close()}>{review ? 'Back' : 'Cancel'}</button>
  </div>
</form>
