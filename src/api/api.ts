import { inject } from 'vue'
import type { InjectionKey } from 'vue'

export type Access = 'ViewOnly' | 'Full'
export interface Person { id: string; name: string; avatar: number }
export interface JoinRequest extends Person { address: string; code: string }
export interface Guest extends Person { address: string; access: Access }
export type Session =
  | { mode: 'idle'; reason?: string }
  | { mode: 'hosting'; folder: string; addresses: string[]; requests: JoinRequest[]; guests: Guest[] }
  | { mode: 'looking'; hosts: Person[]; publicNetwork: boolean; reason?: string }
  | { mode: 'waiting'; host: Person; code?: string }
  | { mode: 'joined'; host: Person; folder: string; access: Access }
export interface Entry { name: string; kind: 'File' | 'Folder' | 'Link' | 'Unavailable'; size: number; modified: number }
export interface Page { entries: Entry[]; next: string | null }
export interface Transfer { id: number; direction: 'Download' | 'Upload'; name: string; guest?: string
  state: 'Waiting' | 'Running' | 'Done' | 'Interrupted' | 'Cancelled' | 'Failed'
  error?: string; done: number; total: number; speed: number; failures: { path: string; error: string }[] }
export interface Settings { name: string; avatar: number; downloads: string }
export interface Picked { folder: string; warning?: string }
export interface UploadPlan { id: number; names: string[]; conflicts: string[] }
export type Conflict = 'Replace' | 'KeepBoth' | 'Skip'

export interface Api {
  session(): Promise<Session>
  onSession(show: (session: Session) => void): () => void
  transfers(): Promise<Transfer[]>
  onTransfers(show: (transfers: Transfer[]) => void): () => void
  onCloseAsked(ask: () => void): () => void
  quit(): Promise<void>
  pickFolder(): Promise<Picked | null>
  startHosting(): Promise<void>            // the folder picked last; Rust keeps the path
  stopHosting(): Promise<void>
  answer(request: string, access: Access | null): Promise<void>
  setAccess(guest: string, access: Access): Promise<void>
  disconnect(guest: string): Promise<void>
  startLooking(): Promise<void>
  stopLooking(): Promise<void>
  join(host: string): Promise<void>
  joinAddress(address: string): Promise<void>
  cancelJoin(): Promise<void>
  leave(): Promise<void>
  list(path: string[], after?: string): Promise<Page>
  createFolder(path: string[]): Promise<void>
  rename(from: string[], to: string[]): Promise<void>
  remove(path: string[]): Promise<void>
  download(items: { path: string[]; kind: Entry['kind'] }[], open?: boolean): Promise<void>
  pickUpload(kind: 'files' | 'folder', into: string[]): Promise<UploadPlan | null>
  upload(plan: number, choices: Record<string, Conflict>): Promise<void>
  cancelTransfer(id: number): Promise<void>
  resumeTransfer(id: number): Promise<void>
  retryTransfer(id: number): Promise<void>
  clearInterrupted(): Promise<void>
  openDownloads(): Promise<void>
  settings(): Promise<Settings>
  saveSettings(settings: Settings): Promise<void>
  pickDownloads(): Promise<string | null>
  checkUpdate(): Promise<{ current: string; newest: string; isNew: boolean }>
  openReleasePage(): Promise<void>
  openNetworkSettings(): Promise<void>
}

export const apiKey: InjectionKey<Api> = Symbol('api')

export function useApi(): Api {
  const api = inject(apiKey)
  if (!api) throw new Error('No api was provided.')
  return api
}
