<script lang="ts">
  import AccessForm from './AccessForm.svelte'
  import { request, message, challenge, type Access, type ApiError } from './api'
  import type { Dashboard } from './dashboard.svelte'
  let { ui }: {ui: Dashboard} = $props()
  type Action = 'install' | 'upgrade' | 'uninstall' | 'status'
  type Review = {action: Action; revision: string; host: string; sha256: string | null}
  let plan = $state.raw<Review & {snapshot:string}>()
  let busy = $state(false)
  let error = $state('')
  let result = $state('')
  let accessError = $state.raw<ApiError>()
  let url = $state('')
  const disabled = $derived(busy || !!ui.active || !!ui.controllerError || !!ui.changes.running)

  async function review(action:Action) {
    if (!ui.snapshot || disabled) return
    busy = true
    result = error = url = ''
    accessError = undefined
    const snapshot = ui.snapshot.id
    try {
      const next = await request<Review>('monitor',{snapshot,action,access:{}})
      plan = {...next,snapshot}
      if (action === 'status') await apply({})
    } catch (e) { error = message(e) }
    finally { busy = false }
  }
  async function apply(access:Access) {
    if (!plan) return
    const {snapshot,revision,action,host} = plan
    busy = true
    error = ''
    try {
      result = await request<string>('monitor',{snapshot,revision,action,access})
      if (action === 'install' || action === 'upgrade' || result.includes('ActiveState=active')) {
        url = `https://${host}/`
      }
      plan = undefined
    } catch (e) {
      error = message(e)
      accessError = challenge(e)
      if (!accessError) plan = undefined
    } finally { busy = false }
  }
</script>

<section class="panel">
  <div class="heading"><h2>Pi monitor</h2>
    {#if url}<a href={url} target="_blank" rel="noreferrer">Open monitor ↗</a>{/if}
  </div>
  <p>Read live metrics while this controller is offline. Add the Pi monitor route in Profiles and apply it in Changes first.</p>
  {#if error}<p role="alert">{error}</p>{/if}
  {#if result}<pre role="status">{result}</pre>{/if}
  {#if plan}
    <h3>Review: {plan.action} on {plan.host}</h3>
    {#if plan.sha256}
      <p>Enable the service at boot on 127.0.0.1:9100. Devices with private HTTPS access can see metrics and process names. Keep up to 30 days of history.</p>
      <pre>SHA256: {plan.sha256}</pre>
    {:else if plan.action === 'uninstall'}
      <p>Stop and remove the service. Keep its history and Caddy route.</p>
    {/if}
    <AccessForm {disabled} sudo error={accessError} label={busy ? 'Working…' : `Confirm ${plan.action}`}
      submit={apply} cancel={() => { plan = undefined; error = '' }}/>
  {:else}
    <div class="actions">
      {#each ['status','install','upgrade','uninstall'] as action}
        <button disabled={disabled || !ui.snapshot} onclick={() => review(action as Action)}>
          {action === 'status' ? 'Check status' : `Review ${action}`}
        </button>
      {/each}
    </div>
  {/if}
</section>
