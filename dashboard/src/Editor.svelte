<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { message, request } from './api'
  import { canKeepDraft, newProfile, reviewProfile, type Configuration, type EditorMode } from './profiles'
  import ProfileFields from './ProfileFields.svelte'
  import ProfileReview from './ProfileReview.svelte'

  import { applyRouteDraft, type RouteProposal } from './pi-route'
  let { mode, name, close, saved, monitorRoute: addRoute }: {
    monitorRoute?: RouteProposal
    mode: EditorMode; name: string; close: () => void; saved: (name: string) => void
  } = $props()
  const titles = {
    create: 'Add a Raspberry Pi', edit: 'Edit profile', import: 'Import setup',
    export: 'Export setup', toml: 'Advanced configuration',
  }
  let config = $state.raw<Configuration>()
  let conflict = $state.raw<Configuration>()
  const keepDraft = $derived(config && conflict && canKeepDraft(mode, name, config, conflict))
  let draft = $state(newProfile())
  let profileName = $state('')
  let text = $state('')
  let reviewed = $state.raw<Awaited<ReturnType<typeof reviewProfile>>>()
  let review = $state(false)
  let error = $state('')
  let busy = $state(false)
  let ready = $state(false)
  let download = $state('')
  let title: HTMLHeadingElement
  const overrides = $derived(mode === 'edit' ? config?.overrides[name] ?? [] : [])

  onMount(() => {
    void load()
    return () => { if (download) URL.revokeObjectURL(download) }
  })

  async function load() {
    busy = true
    error = ''
    try {
      if (mode === 'export') {
        const recipe = await request<{text: string}>('recipes/export', { profile: name })
        text = recipe.text
        download = URL.createObjectURL(new Blob([text], { type: 'text/plain' }))
      } else {
        config = await request<Configuration>('configuration')
        if (mode === 'toml') text = config.text
        if (mode === 'edit') {
          if (!Object.hasOwn(config.settings.profiles, name)) {
            error = 'This profile was removed. Return to Profiles to select another Pi.'
            return
          }
          profileName = name
          draft = structuredClone(config.settings.profiles[name])
          if (addRoute) {
            if (applyRouteDraft(draft.host, draft.caddy, addRoute)) {
              reviewed = await reviewProfile(config, mode, name, $state.snapshot(draft), text)
              await showReview(true)
            } else {
              error = 'The route settings changed. Check Private web services before saving.'
            }
          }
        }
      }
      ready = true
    } catch (cause) {
      error = message(cause)
    } finally {
      busy = false
    }
  }

  async function readFile(file?: File) {
    if (!file) return
    busy = true
    error = text = ''
    try {
      if (file.size > 16384) error = 'Choose a recipe smaller than 16 KiB.'
      else text = await file.text()
    } catch {
      error = 'Could not read this file. Paste the recipe below instead.'
    } finally {
      busy = false
    }
  }

  async function showReview(value: boolean) {
    review = value
    error = ''
    await tick()
    title.focus()
    window.scrollTo(0, 0)
  }

  async function resolveConflict() {
    if (!conflict) return
    if (!keepDraft) {
      if (mode === 'toml') text = conflict.text
      else if (Object.hasOwn(conflict.settings.profiles, name)) {
        draft = structuredClone(conflict.settings.profiles[name])
      } else {
        close()
        return
      }
    }
    config = conflict
    conflict = undefined
    reviewed = undefined
    await showReview(false)
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (busy || !config || conflict) return
    busy = true
    error = ''
    try {
      if (!review) {
        if (mode !== 'toml') {
          reviewed = await reviewProfile(config, mode, profileName, $state.snapshot(draft), text)
        }
        await showReview(true)
      } else if (mode === 'toml') {
        await request('configuration', { revision: config.revision, text })
        saved(name)
      } else if (reviewed) {
        await request('profiles/save', reviewed)
        saved(reviewed.name)
      }
    } catch (cause) {
      error = cause instanceof Error && !(cause instanceof TypeError) ? cause.message : message(cause)
      if (review) {
        const latest = await request<Configuration>('configuration').catch(() => null)
        if (latest && latest.revision !== config.revision) conflict = latest
      }
    } finally {
      busy = false
    }
  }
</script>

<form class="editor panel" onsubmit={submit}>
  <h1 tabindex="-1" bind:this={title}>{review ? mode === 'toml' ? 'Review configuration' : 'Review profile' : titles[mode]}</h1>
  {#if !ready}
    {#if busy}<p role="status">Loading…</p>
    {:else}<button type="button" onclick={load}>Try again</button>{/if}
  {:else if mode === 'export'}
    <p>Saved settings for <b>{name}</b>. Recipes exclude credentials, SSH details and device identity. They can contain private addresses and domain names.</p>
    <pre>{text}</pre>
  {:else if mode === 'toml' && config}
    <p>All profiles on this controller. Keep baselines and environment-controlled fields unchanged. Changing a connection resets its baseline.</p>
    {#each Object.entries(config.overrides) as [target, fields]}
      {#if fields.length}<p>{target} · Read-only: {fields.join(', ')}</p>{/if}
    {/each}
    {#if review}
      <details><summary>Original configuration</summary><pre>{config.text}</pre></details>
      <h2>Proposed configuration</h2>
      <pre>{text}</pre>
    {:else}
      <label>Saved configuration<textarea rows="18" required spellcheck="false" bind:value={text}></textarea></label>
    {/if}
  {:else if review && reviewed}
    {#if addRoute?.kind === 'static'}
      <p>Replace the static HTTPS response on {draft.host} with the Pi monitor at {addRoute.route.upstream}. SSH stays on port {draft.port}.</p>
      <pre>Current response ({addRoute.response.status}): {addRoute.response.body}</pre>
    {/if}
    {#if addRoute}<p>Save the monitor route locally, then return to Services to review the changes on the Pi.</p>{/if}
    <ProfileReview {...reviewed} original={mode === 'edit' ? config?.settings.profiles[name] : undefined}/>
  {:else}
    <p>Save settings on this controller. Applying changes to the Pi is a separate step.</p>
    <fieldset disabled={busy}>
      {#if mode === 'import'}
        <label>Upload setup recipe<input type="file" accept=".toml,text/plain" onchange={e => readFile(e.currentTarget.files?.[0])}/></label>
        <label>Recipe TOML<textarea required rows="5" spellcheck="false" bind:value={text}></textarea></label>
        <p>Enter the replacement Pi’s connection details. Review the imported service settings before saving.</p>
      {/if}
      <ProfileFields bind:draft bind:profileName {mode} {overrides} />
    </fieldset>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="actions">
    {#if conflict}
      <button type="button" onclick={resolveConflict}>
        {keepDraft ? 'Keep draft and review again' : 'Discard draft and load latest'}
      </button>
    {:else if ready && mode === 'export'}
      <a class="button primary" href={download} download="{name}-setup.toml">Download recipe</a>
    {:else if ready}
      <button class="primary" disabled={busy || (mode === 'toml' && config?.text === text)}>
        {busy ? 'Working…' : review ? 'Save' : 'Review'} {mode === 'toml' ? 'configuration' : 'profile'}
      </button>
    {/if}
    {#if review && !conflict}<button type="button" disabled={busy} onclick={() => showReview(false)}>Back</button>{/if}
    <button type="button" disabled={busy} onclick={close}>{mode === 'export' ? 'Done' : 'Cancel'}</button>
  </div>
</form>
