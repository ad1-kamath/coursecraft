import { latestOf, loadReleases } from './releases'

declare const data: string
export { data }

/** Only the newest version number, so the home page does not carry the whole list. */
export default { load: async () => latestOf(await loadReleases()).version }
