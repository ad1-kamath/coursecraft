/** The published versions of CourseCraft, read from the GitHub API while the site is built. */

export type System = 'macos' | 'windows' | 'linux'
export type Kind = 'dmg' | 'setup' | 'portable' | 'exe' | 'appimage' | 'tar'

export interface File {
  name: string
  url: string
  size: number
  system: System
  /** Absent on early files, whose names did not say it. */
  arch?: 'arm64' | 'x64'
  kind: Kind
}

export interface Release {
  version: string
  date: string
  preview: boolean
  page: string
  checksums?: string
  files: File[]
}

interface ApiRelease {
  tag_name: string
  draft: boolean
  prerelease: boolean
  published_at: string
  html_url: string
  assets: { name: string; size: number; state: string; browser_download_url: string }[]
}

const API = 'https://api.github.com/repos/ad1-kamath/coursecraft/releases'
const ORDER: Kind[] = ['dmg', 'setup', 'portable', 'exe', 'appimage', 'tar']

const KINDS: [RegExp, System, Kind][] = [
  [/\.dmg$/, 'macos', 'dmg'],
  [/-setup\.exe$/, 'windows', 'setup'],
  [/-portable\.(zip|exe)$/, 'windows', 'portable'],
  [/\.exe$/, 'windows', 'exe'],
  [/\.appimage$/, 'linux', 'appimage'],
  [/linux.*\.tar\.gz$/, 'linux', 'tar'],
]

function describe(asset: ApiRelease['assets'][number]): File | undefined {
  const name = asset.name.toLowerCase()
  const match = KINDS.find(([pattern]) => pattern.test(name))
  if (!match) {
    console.warn(`releases: "${asset.name}" is not a kind of file the download page knows; it is left out`)
    return
  }
  const arch = /arm64|aarch64/.test(name) ? 'arm64' : /x86_64|x64/.test(name) ? 'x64' : undefined
  return { name: asset.name, url: asset.browser_download_url, size: asset.size, system: match[1], arch, kind: match[2] }
}

function newestFirst(a: Release, b: Release) {
  return b.version.localeCompare(a.version, 'en', { numeric: true })
}

async function read(): Promise<Release[]> {
  const headers: Record<string, string> = { accept: 'application/vnd.github+json' }
  if (process.env.GITHUB_TOKEN) headers.authorization = `Bearer ${process.env.GITHUB_TOKEN}`

  const all: ApiRelease[] = []
  for (let page = 1; ; page++) {
    const answer = await fetch(`${API}?per_page=100&page=${page}`, { headers })
    // Stop the build: a site without its downloads must not replace the one online.
    if (!answer.ok) throw new Error(`The GitHub API answered ${answer.status} for the list of releases`)
    const batch = (await answer.json()) as ApiRelease[]
    all.push(...batch)
    if (batch.length < 100) break
  }

  const releases = all
    .filter((r) => !r.draft)
    .map((r): Release => {
      const uploaded = r.assets.filter((a) => a.state === 'uploaded')
      const checksums = uploaded.find((a) => a.name === 'SHA256SUMS.txt')
      return {
        version: r.tag_name.replace(/^v/, ''),
        date: r.published_at,
        preview: r.prerelease,
        page: r.html_url,
        checksums: checksums?.browser_download_url,
        files: uploaded
          .filter((a) => a !== checksums)
          .map(describe)
          .filter((f) => f !== undefined)
          .sort((a, b) => (a.arch ?? '').localeCompare(b.arch ?? '') * (a.system === 'macos' ? 1 : -1) || ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind)),
      }
    })
    .filter((r) => r.files.length > 0)
    .sort(newestFirst)
  if (!releases.some((r) => !r.preview)) throw new Error('The GitHub API returned no finished release')
  return releases
}

let cached: Promise<Release[]> | undefined
export const loadReleases = () => (cached ??= read())

/** The newest version that is not a preview. */
export const latestOf = (releases: Release[]) => releases.find((r) => !r.preview) ?? releases[0]
