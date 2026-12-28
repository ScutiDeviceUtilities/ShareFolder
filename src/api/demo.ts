import type { Access, Api, Guest, JoinRequest, Person, Session, Settings, Transfer } from './api'
import { demoFiles } from './demo-files'
import { demoTransfers } from './demo-transfers'

const HOSTS: Person[] = [
  { id: 'h1', name: 'Andrea', avatar: 1 }, { id: 'h2', name: 'Living room laptop', avatar: 4 }, { id: 'h3', name: 'Sam', avatar: 6 },
]
const REQUESTS: JoinRequest[] = [
  { id: 'g1', name: 'Kim', avatar: 2, address: '192.168.1.21', code: '482 915' }, { id: 'g2', name: 'Robin', avatar: 5, address: '192.168.1.34', code: '076 331' },
]

function listeners<T>() {
  const all = new Set<(value: T) => void>()
  return {
    tell: (value: T) => all.forEach((show) => show(value)),
    add: (show: (value: T) => void) => { all.add(show); return () => { all.delete(show) } },
  }
}

/** Plays the whole app in a browser, without a second laptop. */
export function demoApi(): Api {
  const onSession = listeners<Session>()
  const onTransfers = listeners<Transfer[]>()
  const files = demoFiles()
  const transfers = demoTransfers(onTransfers.tell)
  let session: Session = { mode: 'idle' }
  let settings: Settings = { name: 'My laptop', avatar: 0, downloads: 'C:\\Users\\Me\\Downloads\\ShareFolder' }
  let picked = 'Projects'
  let plan: { into: string[]; names: string[] } = { into: [], names: [] }
  let timers: ReturnType<typeof setTimeout>[] = []

  function go(next: Session) {
    session = next
    onSession.tell(session)
  }
  function start(next: Session) {
    timers.forEach(clearTimeout)
    timers = []
    go(next)
  }
  const later = (ms: number, work: () => void) => { timers.push(setTimeout(work, ms)) }
  function hosting(change: (now: Extract<Session, { mode: 'hosting' }>) => Partial<Extract<Session, { mode: 'hosting' }>>) {
    if (session.mode === 'hosting') go({ ...session, ...change(session) })
  }
  function join(host: Person) {
    start({ mode: 'waiting', host })
    later(500, () => go({ mode: 'waiting', host, code: '482 915' }))
    later(3000, () => go({ mode: 'joined', host, folder: 'Projects', access: 'Full' }))
  }
  const guest = ({ id, name, avatar, address }: JoinRequest, access: Access): Guest => ({ id, name, avatar, address, access })

  return {
    session: async () => session,
    onSession: onSession.add,
    transfers: async () => transfers.all(),
    onTransfers: onTransfers.add,
    onCloseAsked: () => () => {},
    quit: async () => {},
    async pickFolder() { picked = 'Projects'; return { folder: 'D:\\Projects' } },
    async startHosting() {
      start({ mode: 'hosting', folder: picked, addresses: ['192.168.1.10'], requests: [], guests: [] })
      REQUESTS.forEach((request, index) => later(1500 + index * 2500, () => hosting(({ requests }) => ({ requests: [...requests, request] }))))
    },
    stopHosting: async () => start({ mode: 'idle' }),
    async answer(id, access) {
      hosting(({ requests, guests }) => {
        const request = requests.find((item) => item.id === id)
        return { requests: requests.filter((item) => item.id !== id), guests: request && access ? [...guests, guest(request, access)] : guests }
      })
    },
    setAccess: async (id, access) => hosting(({ guests }) => ({ guests: guests.map((item) => item.id === id ? { ...item, access } : item) })),
    disconnect: async (id) => hosting(({ guests }) => ({ guests: guests.filter((item) => item.id !== id) })),
    async startLooking() {
      start({ mode: 'looking', hosts: [], publicNetwork: false })
      HOSTS.forEach((host, index) => later(1000 + index * 1500, () => {
        if (session.mode === 'looking') go({ ...session, hosts: [...session.hosts, host] })
      }))
    },
    stopLooking: async () => start({ mode: 'idle' }),
    join: async (id) => join(HOSTS.find((host) => host.id === id)!),
    joinAddress: async (address) => join({ id: 'address', name: address, avatar: 0 }),
    async cancelJoin() { start({ mode: 'looking', hosts: HOSTS, publicNetwork: false }) },
    leave: async () => start({ mode: 'idle' }),
    list: async (path, after) => files.list(path, after),
    createFolder: async (path) => files.addFolder(path),
    rename: async (from, to) => files.rename(from, to),
    remove: async (path) => files.remove(path),
    async download(items) { for (const { path } of items) transfers.add('Download', path.at(-1)!, files.size(path)) },
    async pickUpload(kind, into) {
      const names = kind === 'files' ? ['Quarterly report.pdf', 'Invoice.pdf'] : ['New photos']
      plan = { into, names }
      return { id: 1, names, conflicts: names.filter((name) => files.has([...into, name])) }
    },
    async upload(_plan, choices) {
      for (const name of plan.names) {
        if (choices[name] === 'Skip') continue
        if (!files.has([...plan.into, name])) files.addFile([...plan.into, name], 60_000_000)
        transfers.add('Upload', name, 60_000_000)
      }
    },
    cancelTransfer: async (id) => transfers.cancel(id),
    resumeTransfer: async (id) => transfers.again(id, true),
    retryTransfer: async (id) => transfers.again(id, false),
    clearInterrupted: async () => transfers.clear(),
    openDownloads: async () => {},
    settings: async () => settings,
    async saveSettings(next) { settings = next },
    async pickDownloads() { settings = { ...settings, downloads: 'D:\\Shared with me' }; return settings.downloads },
    checkUpdate: async () => ({ current: '1.0.0', newest: '1.0.0', isNew: false }),
    openReleasePage: async () => {},
    openNetworkSettings: async () => {},
  }
}
