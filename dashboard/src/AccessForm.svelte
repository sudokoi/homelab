<script lang="ts">
  import type { Access, ApiError } from './api'
  let { error, label, disabled, certificate = false, sudo = false, submit, cancel }: {
    cancel?: () => void
    error?: ApiError; label: string; disabled: boolean; certificate?: boolean; sudo?: boolean
    submit: (access: Access, certificateToken?: string) => void
  } = $props()

  function send(event: SubmitEvent & {currentTarget: HTMLFormElement}) {
    event.preventDefault()
    if (disabled) return
    const data = new FormData(event.currentTarget)
    const access: Access = {}
    for (const key of ['password', 'key_passphrase', 'sudo_password'] as const) {
      const value = data.get(key)
      if (typeof value === 'string' && value) access[key] = value
    }
    if (error?.kind === 'unknown_host') access.approved_fingerprint = error.fingerprint
    event.currentTarget.reset()
    submit(access, data.get('certificate')?.toString())
  }
</script>

<form autocomplete="off" onsubmit={send}>
  {#if error?.kind === 'unknown_host'}
    <p>Compare the host fingerprint through a trusted connection before saving it.</p>
    <pre>{error.fingerprint}</pre>
    <label><input type="checkbox" required /> Trust this fingerprint</label>
  {:else if error}
    <p>Credentials are used only for this request. Re-enter any SSH credentials needed to connect.</p>
    <label>SSH password<input name="password" type="password" autocomplete="off" /></label>
    <label>SSH key passphrase<input name="key_passphrase" type="password" autocomplete="off" /></label>
    {#if sudo || error.kind === 'sudo'}
      <label>Sudo password<input name="sudo_password" type="password" required={error.kind === 'sudo'} autocomplete="off" /></label>
    {/if}
  {/if}
  {#if certificate}
    <label>Cloudflare API token<input name="certificate" type="password" required minlength="10" maxlength="4096" autocomplete="off" /></label>
    <p>Use DNS Edit and Zone Read for this zone. The Pi stores the token for certificate renewal.</p>
  {/if}
  <div class="actions submit-actions">
    <button class="primary" {disabled}>{label}</button>
    {#if cancel}<button type="button" onclick={cancel}>Cancel review</button>{/if}
  </div>
</form>

<style>
  .submit-actions:first-child { margin: 0 }
</style>
