<script lang="ts">
  import type { Dashboard } from './dashboard.svelte'
  import AccessForm from './AccessForm.svelte'
  import PiService from './PiService.svelte'
  let { ui }: { ui: Dashboard } = $props()
  const checks = $derived(ui.changes)
</script>

<PiService {ui} />

<section class="panel">
  <h2>Private web service checks</h2>
  <p>Check DNS, certificates, HTTPS, listeners, LAN isolation and upstream applications.</p>
  {#if checks.verifyError}<p role="alert">{checks.verifyError}</p>{/if}
  <AccessForm error={checks.verifyAccess} disabled={!!(ui.active || ui.inspecting || checks.running || ui.controllerError)}
    label={checks.running === 'verify' ? 'Checking services…' : 'Run service checks'} submit={access => checks.verify(access)} />
  {#if checks.verification}
    <p>Checked {new Date(checks.verification.observed_at * 1000).toLocaleString()}</p>
    {#each checks.verification.checks as check}
      <div class="row">
        <div><b>{check.category} · {check.target}</b><p>{check.detail}</p></div>
        <span class:good={check.status === 'passed'}>{check.status}</span>
      </div>
    {:else}<p>No checks available.</p>{/each}
  {/if}
</section>
