<script lang="ts">
  import type { Step } from './api'
  import { stepName } from './operations'
  let { steps }: { steps: { step: Step; status?: string }[] } = $props()
</script>

<ol>
  {#each steps as { step, status }, index}
    <li>
      <span class="number">{index + 1}</span>
      <div>
        <div class="heading">
          <b>{stepName(step)}</b>
          {#if status}<span class="outcome" data-status={status}>{status}</span>{/if}
        </div>
        <p>{step.description}</p>
      </div>
    </li>
  {/each}
</ol>

<style>
  ol { margin: 1rem 0; padding: 0; list-style: none; display: grid; gap: 1rem }
  li { display: grid; grid-template-columns: auto 1fr; gap: .8rem }
  .number { background: var(--tint); color: var(--accent); font-weight: 600; border-radius: 50%; width: 24px; height: 24px; display: grid; place-items: center }
  p { max-width: 80ch; margin-top: .25rem }
</style>
