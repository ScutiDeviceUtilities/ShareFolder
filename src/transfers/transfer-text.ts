import type { Transfer } from '../api/api'
import { sizeText } from '../files/file-text'

const ORDER: Record<Transfer['state'], number> = { Running: 0, Waiting: 1, Interrupted: 2, Failed: 2, Done: 3, Cancelled: 3 }

/** Waiting ones stand in the order in which they run. */
export function sorted(transfers: Transfer[]): Transfer[] {
  return transfers.slice().sort((a, b) => ORDER[a.state] - ORDER[b.state] || (a.state === 'Waiting' ? a.id - b.id : b.id - a.id))
}

export function timeLeft({ done, total, speed }: Transfer): string {
  if (!speed || done >= total) return ''
  const seconds = Math.ceil((total - done) / speed)
  if (seconds < 60) return `${seconds} s left`
  const minutes = Math.ceil(seconds / 60)
  return minutes < 60 ? `${minutes} min left` : `${Math.floor(minutes / 60)} h ${minutes % 60} min left`
}

export function stateText(transfer: Transfer): string {
  const { state, error, failures, done, total, speed } = transfer
  const amount = done < total ? `${sizeText(done)} of ${sizeText(total)}` : sizeText(total)
  switch (state) {
    case 'Waiting': return 'Waiting'
    case 'Running': return [amount, speed && `${sizeText(speed)}/s`, timeLeft(transfer)].filter(Boolean).join(' · ')
    case 'Interrupted': return `Interrupted at ${amount}`
    case 'Cancelled': return 'Cancelled'
    case 'Failed': return error || 'Failed'
    case 'Done': return failures.length ? `Done, but ${failures.length} not copied · ${amount}` : `Done · ${amount}`
  }
}
