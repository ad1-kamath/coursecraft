/** VitePress's local search index: one loader for each language. */
declare module '@localSearchIndex' {
  const locales: Record<string, () => Promise<{ default: string }>>
  export default locales
}
