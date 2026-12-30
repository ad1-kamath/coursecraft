# CourseCraft website

The source of getcoursecraft.org: a static site built with [VitePress](https://vitepress.dev). It needs Node 20 or later and pnpm, and is not part of the Cargo workspace.

```sh
pnpm install
pnpm dev      # http://localhost:5180
pnpm build    # writes .vitepress/dist
```

## Where things are

- `.vitepress/content/`: the texts, one file per language. `en.ts` sets the shape; the others are checked against it by the editor.
- `.vitepress/theme/`: the landing page and its styles.
- `index.md`, `features.md`, `download.md` and the same files in the folder of each language: title and description of each page, used by search engines.

## The features page

- Texts: `.vitepress/content/features/`, one file per language.
- Pictures and films: `.vitepress/theme/images/features/`, always the editor in English and the light theme, on `examples/feature-tour`. A still is `<name>-900.webp` and `<name>-1800.webp` (1800 × 1092); a film is `<name>.mp4` (H.264, no sound) with `<name>-1800.webp` as its poster.
- Comparison: `compare.ts` holds the answers, by kind of tool and never by name. They come from public documentation read in December 2026. Write `unknown` when you find nothing about a feature, never `no`. When you check them again, update the date in the note of every language.

## The documentation

- Pages: Markdown files in `docs/`, in English only for now. `title` and `description` in the front matter are for search engines; the page's own title is its `#` heading.
- Menu: `.vitepress/docs.ts` sets the groups, the order and the previous and next links. A page missing from it stops the build.
- In a page: `::: tip`, `::: warning` and `::: details Title` make boxes, and `<DownloadFiles system="macos" />` lists the newest files for a system. Write `*` for the version in commands, so they don't age.
- Pictures and films: `![What it shows](images/name.webp)`, in the `images` folder beside the page. A name that ends in `.mp4` is a film without sound, with `name.webp` as its poster. The description is required. `tools/capture.py` takes both from the editor on a virtual screen, in English and at double resolution (Linux, with Xvfb, xauth, metacity, wmctrl, ffmpeg, Pillow and python-xlib); run it without arguments for its help. Build the app first with `cargo build --release -p coursecraft -p coursecraft-cli`.
- Search: VitePress builds the index from the pages, and `DocsSearch.vue` shows it. It opens with `/` or Ctrl+K.
- Check each statement in the code or in the packages before you write it, and use the names the app shows.

## The download page

`.vitepress/releases.ts` reads every release from the GitHub API during the build, so the page needs no request in the visitor's browser. If the API does not answer, the build stops and the site online stays as it is. Set `GITHUB_TOKEN` if you build often: without it GitHub allows 60 requests an hour.

## Publishing

`.github/workflows/website.yml` builds the site and commits the result to the `gh-pages` branch when `website/` changes on `main`, and again when a release is published, edited or removed. A pull request only builds it. To publish by hand, run the workflow on `main` from the Actions tab. Don't edit `gh-pages`: every run replaces its files.

An admin of the repository sets this up once, after the first run has made the branch, in Settings > Pages:

1. Source: **Deploy from a branch**, then `gh-pages` and `/ (root)`.
2. Custom domain: `getcoursecraft.org`. `public/CNAME` holds the same name, so that a new publication keeps it.

## Add a language

1. Add it to `LOCALES` in `.vitepress/site.ts`. The key is the folder, `lang` the language tag.
2. Copy `en.ts` from `.vitepress/content/` and from `.vitepress/content/features/` to files for the language, translate them, and list both in `.vitepress/content/all.ts`.
3. Add `index.md`, `features.md` and `download.md` in its folder, with a translated title and description.

The language menu, `hreflang` and the sitemap follow from these. Each page carries the texts of its own language only, added by `transformPageData` in `config.mts`.

The English pages open in the visitor's language by themselves: the one chosen in the menu, or else the first of the browser's languages that the site has (`languageRedirect` in `site.ts`). It works in a build, not in `pnpm dev`.

On the home page the visitor builds a sentence from three menus. `demo.order` sets the order of its parts, so that every combination reads well in the language.

## Texts

Don't name other companies' products: write "other authoring tools". Say only what the app does today.
