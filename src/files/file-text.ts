import type { Entry } from '../api/api'

export function sizeText(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '—'
  if (bytes < 1024) return `${bytes} B`

  const units = ['KB', 'MB', 'GB', 'TB']
  let size = bytes / 1024
  let unit = 0
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024
    unit++
  }
  return `${size.toFixed(1)} ${units[unit]}`
}

export function dateText(ms: number): string {
  const date = new Date(ms)
  if (Number.isNaN(date.getTime())) return '—'
  return date.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
}

export function kindText(entry: Entry): string {
  return entry.kind
}

export function nameError(name: string): string {
  if (!name) return 'Enter a name.'
  if (name.length > 255) return 'Use 255 characters or fewer.'
  if (/[\\/:*?"<>|\u0000-\u001f\u007f-\u009f]/u.test(name)) {
    return 'A name cannot contain \\ / : * ? " < > | or control characters.'
  }
  if (name.endsWith('.') || name.endsWith(' ')) return 'A name cannot end with a dot or space.'
  if (name.toLowerCase().endsWith('.sharefolder-part')) return 'This name is reserved for unfinished transfers.'

  const stem = name.split('.')[0].trimEnd().toUpperCase()
  if (/^(?:CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[0-9¹²³])$/u.test(stem)) {
    return 'This name is reserved by Windows.'
  }
  return ''
}
