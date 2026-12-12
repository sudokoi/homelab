<script lang="ts">
  import AccessForm from './AccessForm.svelte'
  import { request, message, challenge, type Access, type ApiError } from './api'
  import type { Dashboard } from './dashboard.svelte'
  import { monitorRoute, type RouteProposal } from './pi-route'
  import { ArrowRight, Check, ExternalLink } from '@lucide/svelte'
  let { ui, edit, navigate }: {ui: Dashboard; edit: (proposal?: RouteProposal) => void; navigate:(page:string)=>void} = $props()
  type Action = 'install' | 'upgrade' | 'uninstall'
  type Review = {action: Action; revision: string; host: string; sha256: string | null}
  let plan = $state.raw<Review & {snapshot:string}>()
  let busy = $state(false)
  let error = $state('')
  let result = $state('')
  let accessError = $state.raw<ApiError>()
  const host = $derived(ui.profile?.effective.host ?? '')
  const route = $derived(monitorRoute(host, ui.profile?.effective.caddy ?? null))
  const deployed = $derived(monitorRoute(host, ui.report?.services.caddy.desired ?? null))
  const service = $derived(ui.report?.services.monitor)
  const ready = $derived(route.kind === 'ready' && deployed.kind === 'ready' && ui.report?.services.tailscale.backend === 'Running')
  const installed = $derived(service?.installed)
  const step = $derived(route.kind !== 'ready' ? 1 : !ready ? 2 : 3)
  const disabled = $derived(busy || !!ui.active || !!ui.controllerError || !!ui.changes.running)

  async function review(action:Action) {
    if (!ui.snapshot || disabled) return
    busy = true
    result = error = ''
    accessError = undefined
    const snapshot = ui.snapshot.id
    try {
      const next = await request<Review>('monitor',{snapshot,action,access:{}})
      plan = {...next,snapshot}
    } catch (e) { error = message(e) }
    finally { busy = false }
  }
  async function apply(access:Access) {
    if (!plan) return
    const {snapshot,revision,action} = plan
    busy = true
    error = ''
    try {
      result = await request<string>('monitor',{snapshot,revision,action,access})
      plan = undefined
      ui.inspect({})
    } catch (e) {
      error = message(e)
      accessError = challenge(e)
      if (!accessError) plan = undefined
    } finally { busy = false }
  }
</script>

<section class="panel setup" aria-label="Pi monitor">
  <div class="heading">
    <h2>Pi monitor</h2>
    <span class="state" class:good={service?.active} class:warn={installed && !service?.active}>
      {service?.active ? 'Running' : installed ? 'Not running' : service ? 'Not installed' : 'Status unavailable'}
    </span>
  </div>
  {#if !installed}
    <p>Check live metrics and 30 days of history at <b>https://{host}</b> even when this computer is off.</p>
    <ol aria-label="Installation progress">
      {#each ['Set up HTTPS', 'Apply changes', 'Install monitor'] as label, i}
        <li aria-current={step === i+1 ? 'step' : undefined} class:done={step > i+1}>
          <span>{#if step > i+1}<Check size={14} aria-label="Complete"/>{:else}{i+1}{/if}</span>{label}
        </li>
      {/each}
    </ol>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
  {#if result}<p role="status">{result}</p>{/if}
  {#if plan}
    <h3>Confirm {plan.action} on {plan.host}</h3>
    {#if plan.sha256}
      <p>Enable the service at boot on 127.0.0.1:9100. Devices with private HTTPS access can see metrics and process names. Keep up to 30 days of history.</p>
      <p>Homelab creates or reuses the <code>homelab-metrics</code> system account to read service status without root access. It cannot log in. Existing history stays in place.</p>
      <details><summary>Executable checksum</summary><pre>SHA256: {plan.sha256}</pre></details>
    {:else if plan.action === 'uninstall'}
      <p>Stop and remove the service. Keep its history and Caddy route.</p>
    {/if}
    <AccessForm {disabled} sudo error={accessError} label={busy ? 'Working…' : `Confirm ${plan.action}`}
      submit={apply} cancel={() => { plan = undefined; error = '' }}/>
  {:else}
    {#if !ui.report?.compatible}
      <p role="alert">This Pi is incompatible. Check the warnings in Overview.</p>
    {:else if route.kind === 'static' && deployed.kind !== 'conflict'}
      {@const proposal = route}
      <p>HTTPS on port 443 currently serves a static page. Replace it with the monitor? SSH stays on port {ui.profile?.effective.port}.</p>
      <pre>{proposal.response.body}</pre>
      <button class="primary" {disabled} onclick={() => edit(proposal)}>Review page replacement <ArrowRight size={16}/></button>
    {:else if route.kind === 'missing' && deployed.kind !== 'conflict'}
      {@const proposal = route}
      <p>Route private HTTPS traffic for {host} to the monitor on <code>{route.route.upstream}</code>. Review the profile before saving.</p>
      <button class="primary" {disabled} onclick={() => edit(proposal)}>Add monitor route <ArrowRight size={16}/></button>
    {:else if route.kind !== 'ready' || deployed.kind === 'conflict'}
      <p>{route.kind === 'disabled' ? 'Enable Caddy under Private web services in this profile.'
        : route.kind === 'domain' ? 'The SSH hostname must be one level below the Caddy service domain.'
        : `${host} already points to another service. Resolve the route conflict before installing.`}</p>
      <button class="primary" {disabled} onclick={() => edit()}>Edit profile</button>
    {:else if !ready}
      {#if deployed.kind === 'static'}
        <p>Applying changes will replace the current HTTPS page on {host}:</p>
        <pre>{deployed.response.body}</pre>
      {/if}
      <p>{deployed.kind !== 'ready' ? 'The route is saved locally. Review and apply the configuration to the Pi, then return to Services to install the monitor.' : 'Connect Tailscale on the Pi before continuing.'}</p>
      <button class="primary" {disabled} onclick={() => { navigate('Changes'); void ui.changes.prepare({kind:'configuration',reconcile:false}) }}>
        Review changes <ArrowRight size={16}/>
      </button>
    {:else if !installed}
      <p>The private route is ready. Review the installation details, then select <b>Confirm install</b>.</p>
      <button class="primary" {disabled} onclick={() => review('install')}>{busy ? 'Preparing review…' : 'Install monitor'} <ArrowRight size={16}/></button>
    {:else if service?.active}
      <a class="button primary" href="https://{host}/" target="_blank" rel="noreferrer">Open monitor <ExternalLink size={16}/></a>
    {/if}
    {#if installed}
      <div class="actions">
        {#if ready}<button {disabled} onclick={() => review('upgrade')}>Review upgrade</button>{/if}
        <button {disabled} onclick={() => review('uninstall')}>Review uninstall</button>
      </div>
    {/if}
  {/if}
</section>

<style>
  .setup { overflow-wrap: anywhere }
  ol { display:flex; flex-wrap:wrap; gap:.8rem 1.5rem; padding:1rem 0; margin:1rem 0; border-block:1px solid var(--line) }
  li { display:flex; gap:.5rem; align-items:center; font-size:.92rem; color:var(--muted) }
  li span { display:grid; place-items:center; width:1.55rem; height:1.55rem; border:1px solid var(--line); border-radius:50% }
  li[aria-current], .done { color:var(--accent); font-weight:600 }
  li[aria-current] span, .done span { background:var(--tint); border-color:currentColor }
  .setup > .actions, .setup > .button { margin-top:1rem }
  @media(max-width:560px) { ol { flex-direction:column } }
</style>
