import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Api } from './api'

/** Rust rejects with a sentence; the page expects an `Error`. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try { return await invoke<T>(command, args) }
  catch (error) { throw new Error(String(error)) }
}

function on<T>(event: string, show: (value: T) => void): () => void {
  const stop = listen<T>(event, ({ payload }) => show(payload))
  return () => { void stop.then((off) => off()) }
}

export function tauriApi(): Api {
  return {
    session: () => call('session'),
    onSession: (show) => on('session', show),
    transfers: () => call('transfers'),
    onTransfers: (show) => on('transfers', show),
    onCloseAsked: (ask) => on('close-asked', ask),
    quit: () => call('quit'),
    pickFolder: () => call('pick_folder'),
    startHosting: () => call('start_hosting'),
    stopHosting: () => call('stop_hosting'),
    answer: (request, access) => call('answer', { request, access }),
    setAccess: (guest, access) => call('set_access', { guest, access }),
    disconnect: (guest) => call('disconnect', { guest }),
    startLooking: () => call('start_looking'),
    stopLooking: () => call('stop_looking'),
    join: (host) => call('join', { host }),
    joinAddress: (address) => call('join_address', { address }),
    cancelJoin: () => call('cancel_join'),
    leave: () => call('leave'),
    list: (path, after) => call('list', { path, after }),
    createFolder: (path) => call('create_folder', { path }),
    rename: (from, to) => call('rename', { from, to }),
    remove: (path) => call('remove', { path }),
    download: (items, open) => call('download', { items, open }),
    pickUpload: (kind, into) => call('pick_upload', { kind, into }),
    upload: (plan, choices) => call('upload', { plan, choices }),
    cancelTransfer: (id) => call('cancel_transfer', { id }),
    resumeTransfer: (id) => call('resume_transfer', { id }),
    retryTransfer: (id) => call('retry_transfer', { id }),
    clearInterrupted: () => call('clear_interrupted'),
    openDownloads: () => call('open_downloads'),
    settings: () => call('settings'),
    saveSettings: (settings) => call('save_settings', { settings }),
    pickDownloads: () => call('pick_downloads'),
    checkUpdate: () => call('check_update'),
    openReleasePage: () => call('open_release_page'),
    openNetworkSettings: () => call('open_network_settings'),
  }
}
