import { shallowReadonly, shallowRef } from 'vue'
import type { Api, Session } from '../api/api'
import { useApi } from '../api/api'
import { errorText } from '../lib/format'

const session = shallowRef<Session | undefined>()
const error = shallowRef('')
let source: Api | undefined

async function start(api: Api) {
  source = api
  session.value = undefined
  error.value = ''
  let told = false
  api.onSession((next) => { told = true; session.value = next })
  try {
    const first = await api.session()
    if (!told) session.value = first
  } catch (caught) {
    if (!told) error.value = errorText(caught)
  }
}

/** One value for the whole app, `undefined` until the first answer. */
export function useSession() {
  const api = useApi()
  if (source !== api) void start(api)
  return { session: shallowReadonly(session), error: shallowReadonly(error) }
}
