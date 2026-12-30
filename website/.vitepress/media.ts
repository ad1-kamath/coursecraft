import { readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import type { MarkdownRenderer } from 'vitepress'

/** The size of a WebP picture in points: the documentation's pictures have two pixels for each. */
function sizeOf(file: string): [number, number] {
  const b = readFileSync(file)
  if (b.toString('latin1', 12, 16) !== 'VP8 ') throw new Error(`${file} is not a lossy WebP picture`)
  return [(b.readUInt16LE(26) & 0x3fff) / 2, (b.readUInt16LE(28) & 0x3fff) / 2]
}

/**
 * `![What it shows](images/name.webp)` is a picture, which opens larger with a click.
 * `![What it shows](images/name.mp4)` is a film without sound, with name.webp as its poster.
 */
export function media(md: MarkdownRenderer) {
  md.renderer.rules.image = (tokens, i, _options, env) => {
    const src = `./${tokens[i].attrGet('src')!.replace(/^\.\//, '')}`
    const label = md.utils.escapeHtml(tokens[i].content)
    if (!label) throw new Error(`${env.path}: ${src} has no description`)
    const still = src.replace(/\.mp4$/, '.webp')
    const [width, height] = sizeOf(resolve(dirname(env.realPath ?? env.path), still))
    if (src !== still) {
      return `<video src="${src}" poster="${still}" width="${width}" height="${height}" aria-label="${label}" controls loop muted playsinline preload="none"></video>`
    }
    return `<button type="button" class="picture" title="See it larger"><img src="${src}" width="${width}" height="${height}" alt="${label}" loading="lazy" decoding="async"></button>`
  }
}
