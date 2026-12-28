export interface Place { x: number; y: number }

const ring = (count: number, radius: number, turn: number): Place[] => Array.from({ length: count }, (_, i) => {
  const angle = (i / count + turn) * 2 * Math.PI
  return { x: radius * Math.cos(angle), y: radius * Math.sin(angle) }
})

export const SLOTS = [...ring(4, 0.42, 0.125), ...ring(8, 0.8, 0.0625)]

export function placeFor(id: string, taken: Place[]): Place | undefined {
  let seed = 2166136261
  for (const char of id) seed = Math.imul(seed ^ (char.codePointAt(0) ?? 0), 16777619) >>> 0
  const free = SLOTS.filter((slot) => !taken.includes(slot))
  return free.length ? free[seed % free.length] : undefined
}
