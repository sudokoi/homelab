import { challenge, message, request, type Access, type ApiError, type Health, type Sample } from './api'
import type { Dashboard } from './dashboard.svelte'

export class Monitor {
  private ui: Dashboard
  private serial = 0
  private seen?: Set<string>
  due = 0
  days = $state(1)
  history = $state.raw<Health>()
  error = $state('')
  notifications = $state(false)
  notificationError = $state('')
  actionError = $state('')
  accessError = $state.raw<ApiError>()
  result = $state.raw<Sample>()

  constructor(ui: Dashboard) {
    this.ui = ui
  }

  reset() {
    this.serial++
    this.seen = this.history = this.result = this.accessError = undefined
    this.actionError = this.error = ''
    this.due = 0
  }

  async load(days = this.days) {
    if (!this.ui.selected) return
    if (this.days !== days) this.history = undefined
    this.days = days
    this.due = Date.now() + 15000
    const serial = ++this.serial
    try {
      const history = await request<Health>('health', { profile: this.ui.selected, days })
      if (serial !== this.serial) return
      this.history = history
      this.error = ''
      const active = history.alerts.filter(a => a.resolved_at === null)
      if (this.notifications && this.seen && active.some(a => !this.seen?.has(a.id))) {
        try {
          new Notification(`Homelab · ${this.ui.selected}`, {
            body: 'New health alerts are available in the dashboard.', tag: `homelab-${this.ui.selected}`,
          })
        } catch {
          this.notifications = false
          this.notificationError = 'The browser could not display notifications.'
        }
      }
      this.seen = new Set(active.map(a => a.id))
    } catch (error) {
      if (serial === this.serial) this.error = message(error)
    }
  }

  async toggleNotifications() {
    this.notificationError = ''
    if (this.notifications) {
      this.notifications = false
      return
    }
    try {
      this.notifications = await Notification.requestPermission() === 'granted'
      if (!this.notifications) this.notificationError = 'Check notification permissions for this site.'
    } catch {
      this.notificationError = 'Browser notifications are unavailable.'
    }
  }

  async run(action: 'diagnose' | 'clear', access: Access = {}) {
    const ui = this.ui
    if (!ui.selected || ui.active || ui.inspecting || ui.changes.running || ui.controllerError) return
    const generation = ui.generation
    ui.changes.running = action
    this.actionError = ''
    try {
      if (action === 'diagnose') {
        const result = await request<Sample>('diagnose', { profile: ui.selected, access })
        if (generation !== ui.generation) return
        this.result = result
      } else {
        await request('health/clear', { profile: ui.selected })
        if (generation !== ui.generation) return
        this.reset()
      }
      this.accessError = undefined
      await this.load()
    } catch (error) {
      if (generation !== ui.generation) return
      this.accessError = challenge(error)
      this.actionError = message(error)
    } finally {
      if (generation === ui.generation) ui.changes.running = undefined
    }
  }
}
