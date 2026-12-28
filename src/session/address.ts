/** Rust checks it again. */
export function addressError(text: string): string {
  const [, host, port] = /^\s*(\d{1,3}(?:\.\d{1,3}){3})(?::(\d{1,5}))?\s*$/.exec(text) ?? []
  const good = host?.split('.').every((part) => Number(part) < 256) && (port === undefined || (Number(port) > 0 && Number(port) < 65536))
  return good ? '' : 'Enter the address that the host shows, such as 192.168.1.10.'
}
