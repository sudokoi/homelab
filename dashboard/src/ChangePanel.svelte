<script lang="ts">
  import { adoptionOptions } from './changes.svelte'
  import type { Dashboard } from './dashboard.svelte'
  import AccessForm from './AccessForm.svelte'

  let { ui }: { ui: Dashboard } = $props()
  const changes = $derived(ui.changes)
  const review = $derived(changes.review)
  const plan = $derived(review?.plan?.plan)
  const choices = { configuration: 'Configuration', adopt: 'Adoption', upgrade: 'Upgrades' }
  let kind = $state<keyof typeof choices>('configuration')
  let tailscale = $state(false)
  let caddy = $state(false)
  let reconcile = $state(false)
  const options = $derived(ui.snapshot && adoptionOptions(ui.snapshot))
  const tsAllowed = $derived(kind !== 'adopt' || options?.tailscale)
  const caddyAllowed = $derived(kind !== 'adopt' || options?.caddy)
  const selection = $derived({ tailscale: !!tsAllowed && tailscale, caddy: !!caddyAllowed && caddy })
  const busy = $derived(!!(changes.running || ui.active || ui.controllerError))
  const remaining = $derived(review ? review.snapshot.report.observed_at + 120 - ui.now : 0)

  function prepare() {
    void changes.prepare(kind === 'configuration' ? { kind, reconcile } : { kind, selection })
    reconcile = false
  }
</script>

{#if changes.notice}<p class="panel" role="status">{changes.notice}</p>{/if}
{#if changes.error}<p class="panel" role="alert">{changes.error}</p>{/if}
{#if review}
  {@const services = review.snapshot.report.services}
  <section class="panel">
    <h2>{choices[review.proposal.kind]} · {review.snapshot.profile.name}</h2>
    <p>{review.snapshot.profile.effective.user}@{review.snapshot.profile.effective.host}:{review.snapshot.profile.effective.port}</p>
    <p>Reviewed observation: {new Date(review.snapshot.report.observed_at * 1000).toLocaleTimeString()}</p>
    {#if plan}
      {#each plan.blockers as blocker}<p role="alert">{blocker}</p>{/each}
      {#if plan.steps.length}
        <ol>{#each plan.steps as step}<li>{step.description}</li>{/each}</ol>
        <p>Changes use sudo. Closing the dashboard does not stop an operation.</p>
      {:else if !plan.blockers.length}
        <p>No changes needed. Confirmation rechecks the Pi and records the result.</p>
      {/if}
      {#each plan.guidance as guidance}<p>{guidance}</p>{/each}
    {:else if review.proposal.kind === 'adopt'}
      {#if review.proposal.selection.tailscale}
        <h3>Tailscale</h3><pre>{JSON.stringify(services.tailscale.desired, null, 2)}</pre>
      {/if}
      {#if review.proposal.selection.caddy}
        <h3>Caddy</h3>
        {#if services.caddy.desired}<pre>{JSON.stringify(services.caddy.desired, null, 2)}</pre>
        {:else}<p>Remove Caddy from the desired configuration. No installation was detected.</p>{/if}
      {/if}
      <p>Homelab rechecks the Pi and saves these settings locally. Other settings stay unchanged.</p>
    {/if}
    {#if changes.running === 'adopt' || changes.running === 'apply'}
      <p role="status">{changes.running === 'adopt' ? 'Rechecking settings…' : 'Applying reviewed plan…'}</p>
    {:else if remaining < 0}
      <p role="alert">Review expired. Start a new review with a recent observation.</p>
    {:else if !plan?.blockers.length}
      <p>Expires in {remaining}s</p>
      <AccessForm error={changes.accessError} disabled={busy || ui.inspecting}
        certificate={plan?.steps.some(step => step.kind === 'store_certificate_credential')}
        sudo={!!plan?.steps.length} label={plan ? 'Confirm and apply' : 'Confirm adoption'}
        submit={(access, token) => changes.confirm(access, token)} />
    {/if}
    <button disabled={!!changes.running} onclick={() => changes.cancel()}>{remaining < 0 ? 'Start over' : 'Cancel review'}</button>
  </section>
{:else if ui.snapshot}
  {@const services = ui.snapshot.report.services}
  <section class="panel">
    <div class="actions segmented">
      {#each Object.entries(choices) as [id, label]}
        <button aria-pressed={kind === id} disabled={!!changes.running} onclick={() => {
          kind = id as keyof typeof choices
          tailscale = caddy = reconcile = false
          changes.cancel()
        }}>{label}</button>
      {/each}
    </div>
    {#if kind === 'configuration'}
      <p>Compare the saved settings with this Pi. Review all proposed steps before applying changes.</p>
      <details>
        <summary>Recovery after drift or interruption</summary>
        <label><input type="checkbox" bind:checked={reconcile} /> I reviewed the existing settings and acknowledge baseline drift.</label>
      </details>
    {:else}
      {#if kind === 'adopt'}
        <p>Use observed settings as the desired configuration. Adoption only updates the local profile.</p>
        {#if options?.blocked}<p role="alert">Adoption requires a supported Pi with no environment overrides.</p>{/if}
        {#if !tsAllowed && !options?.blocked}<p>{services.tailscale.conflict ?? 'Tailscale settings unavailable.'}</p>{/if}
        {#if !caddyAllowed && !options?.blocked}<p>{services.caddy.conflict ?? 'Caddy configuration unavailable.'}</p>{/if}
      {:else}
        <p>Check official releases and review exact versions. Use LAN SSH because restarting Tailscale may interrupt access.</p>
      {/if}
      <label><input type="checkbox" disabled={!tsAllowed} checked={selection.tailscale}
        onchange={e => tailscale = e.currentTarget.checked} /> Tailscale</label>
      <label><input type="checkbox" disabled={!caddyAllowed} checked={selection.caddy}
        onchange={e => caddy = e.currentTarget.checked} /> Caddy</label>
    {/if}
    {#if ui.age > 120}<p role="alert">Observation expired. Inspect the Pi again.</p>{/if}
    <div class="actions">
      <button class="primary" disabled={busy || ui.age > 120 || (kind !== 'configuration' && !selection.tailscale && !selection.caddy)}
        onclick={prepare}>
        {changes.running === 'plan' ? 'Preparing review…' : kind === 'adopt' ? 'Review adoption' : kind === 'upgrade' ? 'Review upgrade plan' : 'Review change plan'}
      </button>
    </div>
  </section>
{/if}
