import { ApiError, challenge, launch, message, request } from './api'
import type { Access, Operation, Profile, Snapshot } from './api'
import { Changes } from './changes.svelte'
import { Monitor } from './monitor.svelte'

type Active = { id: string; profile: string; stop_requested: boolean }

export class Dashboard {
  profiles = $state.raw<Profile[]>([])
  selected = $state('')
  profile = $derived(this.profiles.find(p => p.name === this.selected))
  snapshot = $state.raw<Snapshot>()
  report = $derived(this.snapshot?.report)
  readings = $state.raw<{ at: number; cpu: number | null; memory: number | null }[]>([])
  changes = new Changes(this)
  monitor = new Monitor(this)
  history = $state.raw<Operation[]>([])
  active = $state.raw<Active | null>(null)
  ready = $state(false)
  fatal = $state('')
  controllerError = $state('')
  inspectionError = $state('')
  historyError = $state('')
  accessError = $state.raw<ApiError>()
  needsAccess = $derived(!!this.accessError)
  paused = $state(false)
  saved = $state(false)
  editing = $state(false)
  inspecting = $state(false)
  now = $state(Math.floor(Date.now() / 1000))
  age = $derived(this.report ? Math.max(0, this.now - this.report.observed_at) : 0)
  stale = $derived(this.age > 45 || !!this.controllerError || !!this.inspectionError)

  generation = $state(0)
  private syncing = false
  private pending = false
  private stream?: EventSource
  private due = 0
  private disposed = false

  start() {
    const visible = () => {
      if (document.hidden) {
        if (!this.monitor.notifications) this.disconnect()
        return
      }
      if (!this.stream && typeof EventSource !== 'undefined' && !this.fatal) {
        this.stream = new EventSource('/api/events')
        const update = () => {
          if (document.hidden) {
            if (this.monitor.notifications) void this.monitor.load()
          } else this.invalidate()
        }
        this.stream.onmessage = update
        this.stream.onopen = update
      }
      void this.sync()
    }
    let timer: number | undefined
    void launch().then(() => {
      if (this.disposed) return
      visible()
      timer = window.setInterval(() => {
        this.now = Math.floor(Date.now() / 1000)
        if (!document.hidden) void this.sync()
      }, 5000)
      document.addEventListener('visibilitychange', visible)
    }).catch(error => { this.fatal = message(error) })
    return () => {
      this.disposed = true
      this.disconnect()
      clearInterval(timer)
      document.removeEventListener('visibilitychange', visible)
    }
  }

  private disconnect() {
    this.stream?.close()
    this.stream = undefined
  }

  private invalidate() {
    this.monitor.due = 0
    if (this.syncing) this.pending = true
    else void this.sync()
  }

  select(name: string, saved = false, paused = false) {
    this.generation++
    this.readings = []
    this.selected = name
    this.snapshot = undefined
    this.monitor.reset()
    this.changes.reset()
    this.saved = saved
    this.paused = paused
    this.accessError = undefined
    this.inspectionError = ''
    this.due = 0
    if (name) sessionStorage.setItem('profile', name)
    if (!saved) this.inspect()
  }

  inspect(access?: Access) {
    if (!this.profile || this.active || this.inspecting || this.changes.running || this.saved || this.editing ||
        this.fatal || this.controllerError || (!access && (this.paused || this.needsAccess || Date.now() < this.due))) return
    const generation = this.generation
    if (access?.password || access?.key_passphrase) this.paused = true
    this.inspecting = true
    this.due = Date.now() + 15000
    const read = access
      ? request<Snapshot>('inspect', { profile: this.selected, access })
      : request<Snapshot>('observe', { profile: this.selected })
    void read
      .then(snapshot => {
        if (generation !== this.generation) return
        this.snapshot = snapshot
        const { observed_at: at, cpu_percent: cpu, memory } = snapshot.report
        this.readings = [
          ...this.readings.filter(point => point.at >= at - 300 && point.at < at),
          { at, cpu, memory: memory?.total_bytes ? 100 * (1 - memory.available_bytes / memory.total_bytes) : null },
        ]
        this.accessError = undefined
        this.inspectionError = ''
        this.monitor.due = 0
      }).catch(error => {
        if (generation !== this.generation) return
        this.inspectionError = message(error)
        this.accessError = challenge(error)
      }).finally(() => {
        this.inspecting = false
        if (generation !== this.generation && !this.disposed) this.inspect()
      })
  }

  afterChange() {
    this.snapshot = undefined
    this.due = 0
    this.invalidate()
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
      if (active && active.id !== this.active?.id && !this.changes.running && !this.changes.accessError) {
        this.changes.cancel()
      }
      this.active = active
      const previous = this.profile
      this.profiles = profiles
      const name = this.selected || sessionStorage.getItem('profile')
      const next = profiles.find(p => p.name === name) ?? profiles[0]
      if (JSON.stringify(previous) !== JSON.stringify(next) || this.selected !== (next?.name ?? '')) {
        const paused = this.paused && next?.name === this.selected
        const notice = next?.name === this.selected ? this.changes.notice : ''
        this.select(next?.name ?? '', !!next && this.saved, paused)
        this.changes.notice = notice
      }
      this.ready = true
      this.inspect()
      const history = request<Operation[]>('history').then(records => {
        this.history = records
        this.historyError = ''
      }).catch(error => { this.historyError = message(error) })
      if (Date.now() >= this.monitor.due) await this.monitor.load()
      await history
    } catch (error) {
      if (error instanceof ApiError && error.kind === 'session') {
        this.fatal = error.message
        this.disconnect()
      } else this.controllerError = message(error)
    } finally {
      this.syncing = false
      if (this.pending) {
        this.pending = false
        this.invalidate()
      }
    }
  }
}
