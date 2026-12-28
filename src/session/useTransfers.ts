import { shallowReadonly, shallowRef } from 'vue'
import type { Api, Transfer } from '../api/api'
import { useApi } from '../api/api'
import { errorText } from '../lib/format'

const transfers = shallowRef<Transfer[] | undefined>()
const error = shallowRef('')
let source: Api | undefined

async function start(api: Api) {
  source = api
  transfers.value = undefined
  error.value = ''
  let told = false
  api.onTransfers((next) => { told = true; transfers.value = next })
  try {
    const first = await api.transfers()
    if (!told) transfers.value = first
  } catch (caught) {
    if (!told) error.value = errorText(caught)
  }
}

/** One value for the whole app, `undefined` until the first answer. */
export function useTransfers() {
  const api = useApi()
  if (source !== api) void start(api)
  return { transfers: shallowReadonly(transfers), error: shallowReadonly(error) }
}
