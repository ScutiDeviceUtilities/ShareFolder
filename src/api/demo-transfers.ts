import type { Transfer } from './api'

const TICK = 250
const SPEED = 24_000_000

/** Plays downloads and uploads one after the other. */
export function demoTransfers(changed: (transfers: Transfer[]) => void) {
  let transfers: Transfer[] = [
    { id: 1, direction: 'Download', name: 'Holiday.mp4', state: 'Interrupted', done: 310_000_000, total: 900_000_000, speed: 0, failures: [] },
    { id: 2, direction: 'Download', name: 'Music', state: 'Failed', error: 'The disk is full.', done: 80_000_000, total: 200_000_000, speed: 0, failures: [{ path: 'Album/Track 04.flac', error: 'The disk is full.' }] },
  ]
  let next = 3
  let timer: ReturnType<typeof setInterval> | undefined
  const show = () => changed(transfers)
  const set = (id: number, change: Partial<Transfer>) => { transfers = transfers.map((item) => item.id === id ? { ...item, ...change } : item) }

  function tick() {
    const item = transfers.find(({ state }) => state === 'Running') ?? transfers.find(({ state }) => state === 'Waiting')
    if (!item) {
      clearInterval(timer)
      timer = undefined
      return
    }
    const done = Math.min(item.total, item.done + SPEED * TICK / 1000)
    set(item.id, done < item.total ? { state: 'Running', done, speed: SPEED } : { state: 'Done', done, speed: 0 })
    show()
  }
  function run() {
    timer ??= setInterval(tick, TICK)
    show()
  }

  return {
    all: () => transfers,
    add(direction: Transfer['direction'], name: string, total: number) {
      transfers = [...transfers, { id: next++, direction, name, state: 'Waiting', done: 0, total, speed: 0, failures: [] }]
      run()
    },
    cancel(id: number) { set(id, { state: 'Cancelled', speed: 0 }); show() },
    again(id: number, keep: boolean) { set(id, { state: 'Waiting', error: undefined, failures: [], ...keep ? {} : { done: 0 } }); run() },
    clear() { transfers = transfers.filter(({ state }) => state !== 'Interrupted'); show() },
  }
}
