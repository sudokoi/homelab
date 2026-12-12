import { challenge, message, request, type Access, type ApiError, type Operation, type Plan,
  type Snapshot, type Verification } from './api'
import type { Dashboard } from './dashboard.svelte'

type Selection = { tailscale: boolean; caddy: boolean }
type Proposal = { kind: 'configuration'; reconcile: boolean }
  | { kind: 'upgrade' | 'adopt'; selection: Selection }
type Review = { snapshot: Snapshot; proposal: Proposal; plan?: Plan }

function expired(snapshot: Snapshot, now: number) {
  return now > snapshot.report.observed_at + 120
}

export function adoptionOptions(snapshot: Snapshot) {
  const { services, compatible } = snapshot.report
  const blocked = !compatible || snapshot.profile.overrides.length > 0
  return {
    blocked,
    tailscale: !blocked && !!services.tailscale.desired,
    caddy: !blocked && !services.caddy.conflict && (!services.caddy.service.installed || !!services.caddy.desired),
  }
}

export class Changes {
  private ui: Dashboard
  review = $state.raw<Review>()
  running = $state<'plan' | 'apply' | 'adopt' | 'verify' | 'diagnose' | 'clear'>()
  error = $state('')
  accessError = $state.raw<ApiError>()
  notice = $state('')
  verification = $state.raw<Verification>()
  verifyError = $state('')
  verifyAccess = $state.raw<ApiError>()

  constructor(ui: Dashboard) {
    this.ui = ui
  }

  reset() {
    this.running = undefined
    this.cancel()
    this.notice = ''
    this.verifyError = ''
    this.verification = this.verifyAccess = undefined
  }

  cancel() {
    if (this.running) return
    this.review = this.accessError = undefined
    this.error = ''
  }

  private unavailable() {
    return !!(this.running || this.ui.active || this.ui.fatal || this.ui.controllerError || this.ui.editing)
  }

  async prepare(proposal: Proposal) {
    const snapshot = this.ui.snapshot
    if (!snapshot || snapshot.profile.name !== this.ui.selected || this.unavailable() || this.review) return
    this.error = this.notice = ''
    if (expired(snapshot, Math.floor(Date.now() / 1000))) {
      this.error = 'This observation expired. Inspect again before reviewing.'
      return
    }
    if (proposal.kind !== 'configuration') {
      const { tailscale, caddy } = proposal.selection
      if (!tailscale && !caddy) return
      if (proposal.kind === 'adopt') {
        const allowed = adoptionOptions(snapshot)
        if ((tailscale && !allowed.tailscale) || (caddy && !allowed.caddy)) return
        this.review = { snapshot, proposal }
        return
      }
    }
    const generation = this.ui.generation
    this.running = 'plan'
    try {
      const plan = proposal.kind === 'configuration'
        ? await request<Plan>('plan', { snapshot: snapshot.id, reconcile: proposal.reconcile })
        : await request<Plan>('upgrades/plan', { snapshot: snapshot.id, ...proposal.selection })
      if (generation !== this.ui.generation) return
      if (plan.plan.profile !== snapshot.profile.name || plan.plan.observed_at !== snapshot.report.observed_at) {
        this.error = 'The plan does not match this observation. Review again.'
        return
      }
      if (proposal.kind === 'upgrade' && !plan.plan.steps.length && !plan.plan.blockers.length) {
        this.notice = `No service upgrades needed. ${plan.plan.guidance.join(' ')}`
        return
      }
      this.review = { snapshot, proposal, plan }
    } catch (error) {
      if (generation === this.ui.generation) this.error = message(error)
    } finally {
      if (generation === this.ui.generation) this.running = undefined
    }
  }

  async confirm(access: Access, certificateToken?: string) {
    const reviewed = this.review
    if (!reviewed || this.unavailable() || this.ui.inspecting || reviewed.snapshot.profile.name !== this.ui.selected) return
    const { snapshot, plan, proposal } = reviewed
    if (expired(snapshot, Math.floor(Date.now() / 1000))) {
      this.error = 'Review expired. Start a new review.'
      return
    }
    if (plan?.plan.blockers.length) return
    const generation = this.ui.generation
    this.error = ''
    this.running = plan ? 'apply' : 'adopt'
    try {
      if (plan) {
        const record = await request<Operation>('apply', {
          plan: plan.id, access, certificate_token: certificateToken || null,
        })
        if (generation !== this.ui.generation) return
        this.ui.history = [record, ...this.ui.history.filter(r => r.id !== record.id)]
        this.notice = `${record.status}: ${record.message}`
      } else if (proposal.kind === 'adopt') {
        await request('adopt', { snapshot: snapshot.id, selection: proposal.selection, access })
        if (generation !== this.ui.generation) return
        this.notice = 'Observed settings saved to the local profile.'
      }
      this.review = this.accessError = this.verification = undefined
      this.ui.afterChange()
    } catch (error) {
      if (generation !== this.ui.generation) return
      this.accessError = challenge(error)
      this.error = message(error)
      // A lost response does not prove the operation failed. Never replay it.
      if (!this.accessError) {
        this.review = undefined
        this.error += ' Check Activity and review a new observation before retrying.'
        this.ui.afterChange()
      }
    } finally {
      if (generation === this.ui.generation) this.running = undefined
    }
  }

  async verify(access: Access = {}) {
    if (this.unavailable() || this.ui.inspecting || !this.ui.snapshot) return
    const generation = this.ui.generation
    this.running = 'verify'
    this.verifyError = ''
    this.verification = undefined
    try {
      const report = await request<Verification>('verify', { profile: this.ui.selected, access })
      if (generation !== this.ui.generation) return
      this.verification = report
      this.verifyAccess = undefined
    } catch (error) {
      if (generation !== this.ui.generation) return
      this.verifyError = message(error)
      this.verifyAccess = challenge(error)
    } finally {
      if (generation === this.ui.generation) this.running = undefined
    }
  }
}
