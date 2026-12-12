<script lang="ts">
  import { adoptionOptions } from './changes.svelte'
  import type { Dashboard } from './dashboard.svelte'
  import AccessForm from './AccessForm.svelte'
  import { CircleCheck, CircleAlert, ClipboardList, Clock3, ExternalLink, Server } from '@lucide/svelte'
  import OperationSteps from './OperationSteps.svelte'
  import { duration } from './operations'

  const admin = 'https://login.tailscale.com/admin/machines'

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
  const blocked = $derived(!!plan?.blockers.length)
  const unchanged = $derived(!!plan && !blocked && !plan.steps.length)
  const submitting = $derived(changes.running === 'apply' || changes.running === 'adopt')

  function prepare() {
    void changes.prepare(kind === 'configuration' ? { kind, reconcile } : { kind, selection })
    reconcile = false
  }
</script>

{#if changes.notice}<p class="panel" role="status">{changes.notice}</p>{/if}
{#if changes.error}<p class="panel" role="alert">{changes.error}</p>{/if}
{#if review}
  {@const services = review.snapshot.report.services}
  {@const profile = review.snapshot.profile}
  <section class="panel review">
    <div class="heading">
      <h2>{choices[review.proposal.kind]} · {profile.name}</h2>
      {#if !submitting && !blocked && remaining >= 0}
        <span class="line" class:warn={remaining <= 30}><Clock3 size={15}/>Expires in {duration(remaining)}</span>
      {/if}
    </div>
    <div class="meta">
      <span class="line"><Server size={15}/>{profile.effective.user}@{profile.effective.host}:{profile.effective.port}</span>
      <span>Observed {new Date(review.snapshot.report.observed_at * 1000).toLocaleTimeString()}</span>
    </div>
    {#if plan}
      {#if blocked}
        <div class="result blocked">
          <CircleAlert size={21}/>
          <div><b>Review blocked</b>
            {#each plan.blockers as blocker}<p role="alert">{blocker}</p>{/each}
          </div>
        </div>
      {:else if unchanged}
        <div class="result">
          <CircleCheck size={21}/>
          <div><b>No changes needed</b>
            <p>Recheck the Pi to record this result in Activity. No settings will change.</p>
          </div>
        </div>
      {/if}
      {#if plan.steps.length}
        <h3>Proposed steps ({plan.steps.length})</h3>
        <OperationSteps steps={plan.steps.map(step => ({ step }))}/>
        {#if !blocked}<p>Changes use sudo. Closing the dashboard does not stop an operation.</p>{/if}
      {/if}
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
    {#if plan?.guidance.length}
      <details open={!unchanged}>
        <summary><span class="line"><ClipboardList size={17}/>Additional guidance ({plan.guidance.length})</span></summary>
        <ul>
          {#each plan.guidance as guidance}
            <li>
              {#each guidance.split(admin) as text, index}
                {#if index}<a href={admin} target="_blank" rel="noreferrer">Tailscale admin console <ExternalLink size={13}/></a>{/if}{text}
              {/each}
            </li>
          {/each}
        </ul>
      </details>
    {/if}
    <div class="review-footer">
      {#if submitting}
        <p role="status">{changes.running === 'adopt' || unchanged ? 'Rechecking settings…' : 'Applying reviewed plan…'}</p>
      {:else if remaining < 0 || blocked}
        {#if remaining < 0}<p role="alert">Review expired. Start a new review with a recent observation.</p>{/if}
        <button disabled={!!changes.running} onclick={() => changes.cancel()}>{remaining < 0 ? 'Start over' : 'Cancel review'}</button>
      {:else}
        <AccessForm error={changes.accessError} disabled={busy || ui.inspecting}
          certificate={plan?.steps.some(step => step.kind === 'store_certificate_credential')}
          sudo={!!plan?.steps.length} label={unchanged ? 'Recheck and record' : plan ? 'Confirm and apply' : 'Confirm adoption'}
          cancel={() => changes.cancel()} submit={(access, token) => changes.confirm(access, token)} />
      {/if}
    </div>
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

<style>
  .review { display: grid; gap: 1.2rem }
  .review h3, .review p { margin: 0 }
  .meta { display: flex; gap: .4rem 1.6rem; flex-wrap: wrap; color: var(--muted); font-size: .94rem; margin-top: -.65rem }
  .result { display: flex; align-items: flex-start; gap: .8rem; border-radius: 9px; padding: 1.1rem; color: var(--positive); background: color-mix(in srgb, currentColor 8%, transparent) }
  .blocked, .line.warn { color: var(--warning) }
  .result :global(svg) { flex-shrink: 0 }
  .result p { margin-top: .3rem; max-width: 78ch }
  details { padding: 0; border: 0 }
  summary .line { color: var(--ink); vertical-align: middle; min-height: 32px }
  ul { padding-left: 1.5rem; max-width: 85ch; color: var(--muted) }
  li { margin-top: .7rem }
  .review-footer { border-top: 1px solid var(--line); padding-top: 1.2rem }
  .review-footer p + button { margin-top: .75rem }
</style>
