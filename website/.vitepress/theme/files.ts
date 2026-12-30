import type { Content } from '../content/en'
import type { File, System } from '../releases'

export const SYSTEMS: { id: System; name: string }[] = [
  { id: 'macos', name: 'macOS' },
  { id: 'windows', name: 'Windows' },
  { id: 'linux', name: 'Linux' },
]

/** "Intel", "x64 installer", "AppImage": what tells a file from the others for the same system. */
export function fileLabel(file: File, t: Content): string {
  const { arch, kind } = t.versions.names
  // Linux files are all for one processor, so the kind says enough.
  const processor = file.arch && file.system !== 'linux' ? arch[file.system][file.arch] : ''
  return [processor, kind[file.kind]].filter(Boolean).join(' ') || '.dmg'
}

export function formatSize(bytes: number, lang: string): string {
  return new Intl.NumberFormat(lang, { style: 'unit', unit: 'megabyte', maximumFractionDigits: 0 }).format(bytes / 1e6)
}

/** In UTC, so the page built on a server and the one in the browser show the same day. */
export function formatDate(date: string, lang: string): string {
  return new Intl.DateTimeFormat(lang, { dateStyle: 'long', timeZone: 'UTC' }).format(new Date(date))
}
