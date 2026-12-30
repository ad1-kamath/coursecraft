import { loadReleases, type Release } from './releases'

declare const data: Release[]
export { data }

export default { load: loadReleases }
