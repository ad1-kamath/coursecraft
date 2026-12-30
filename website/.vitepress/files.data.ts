import { latestOf, loadReleases, type Release } from './releases'

declare const data: Release
export { data }

/** The newest version with its files, for the download links in the documentation. */
export default { load: async () => latestOf(await loadReleases()) }
