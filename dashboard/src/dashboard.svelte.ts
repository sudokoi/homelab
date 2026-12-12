import { ApiError, launch, message, request } from './api'
import type { Health, Operation, Profile, Report } from './api'

type Active = { id: string; profile: string; stop_requested: boolean }

export class Dashboard {
  profiles = $state.raw<Profile[]>([])
  selected = $state('')
  profile = $derived(this.profiles.find(p => p.name === this.selected))
  report = $state.raw<Report>()
  health = $state.raw<Health>()
  history = $state.raw<Operation[]>([])
  active = $state.raw<Active | null>(null)
  ready = $state(false)
  fatal = $state('')
  controllerError = $state('')
  inspectionError = $state('')
  historyError = $state('')
  healthError = $state('')
  needsAccess = $state(false)
  paused = $state(false)
  saved = $state(false)
  editing = $state(false)
  inspecting = $state(false)
  now = $state(Math.floor(Date.now() / 1000))
  age = $derived(this.report ? Math.max(0, this.now - this.report.observed_at) : 0)
  stale = $derived(this.age > 45 || !!this.controllerError || !!this.inspectionError)

  private generation = 0
  private syncing = false
  private due = 0
  private healthDue = 0
  private disposed = false

  start() {
    const visible = () => {
      if (!document.hidden) void this.sync()
    }
    let timer: number | undefined
    void launch().then(() => {
      if (this.disposed) return
      visible()
      timer = window.setInterval(() => {
        this.now = Math.floor(Date.now() / 1000)
        visible()
      }, 5000)
      document.addEventListener('visibilitychange', visible)
    }).catch(error => { this.fatal = message(error) })
    return () => {
      this.disposed = true
      clearInterval(timer)
      document.removeEventListener('visibilitychange', visible)
    }
  }

  select(name: string, saved = false) {
    this.generation++
    this.selected = name
    this.report = this.health = undefined
    this.saved = saved
    this.paused = false
    this.needsAccess = false
    this.inspectionError = this.healthError = ''
    this.due = this.healthDue = 0
    if (name) sessionStorage.setItem('profile', name)
    if (!saved) this.inspect()
  }

  inspect() {
    if (!this.profile || this.active || this.inspecting || this.paused || this.saved || this.editing ||
        this.needsAccess || this.fatal || this.controllerError || Date.now() < this.due) return
    const generation = this.generation
    this.inspecting = true
    this.due = Date.now() + 15000
    void request<{report: Report}>('inspect', { profile: this.selected, access: {} })
      .then(({ report }) => {
        if (generation !== this.generation) return
        this.report = report
        this.inspectionError = ''
        this.healthDue = 0
      }).catch(error => {
        if (generation !== this.generation) return
        this.inspectionError = message(error)
        this.needsAccess = error instanceof ApiError && error.kind !== 'error'
      }).finally(() => {
        this.inspecting = false
        if (generation !== this.generation && !this.disposed) this.inspect()
      })
  }

  async sync() {
    if (this.syncing || this.fatal || this.disposed) return
    this.syncing = true
    const before = this.generation
    try {
      const [profiles, active] = await Promise.all([
        request<Profile[]>('profiles'), request<Active | null>('operation'),
      ])
      if (before !== this.generation || this.disposed) return
      this.controllerError = ''
      if (this.active && !active) this.due = 0
      this.active = active
      const previous = this.profile
      this.profiles = profiles
      const name = this.selected || sessionStorage.getItem('profile')
      const next = profiles.find(p => p.name === name) ?? profiles[0]
      if (JSON.stringify(previous) !== JSON.stringify(next) || this.selected !== (next?.name ?? '')) {
        this.select(next?.name ?? '', !!next && this.saved)
      }
      this.ready = true
      this.inspect()
      const generation = this.generation
      const history = request<Operation[]>('history').then(records => {
        this.history = records
        this.historyError = ''
      }).catch(error => { this.historyError = message(error) })
      if (this.selected && Date.now() >= this.healthDue) {
        this.healthDue = Date.now() + 15000
        await request<Health>('health', { profile: this.selected, days: 1 }).then(data => {
          if (generation !== this.generation) return
          this.health = data
          this.healthError = ''
        }).catch(error => {
          if (generation === this.generation) this.healthError = message(error)
        })
      }
      await history
    } catch (error) {
      if (error instanceof ApiError && error.kind === 'session') this.fatal = error.message
      else this.controllerError = message(error)
    } finally {
      this.syncing = false
    }
  }
}
