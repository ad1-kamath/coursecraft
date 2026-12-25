# Helping translate CourseCraft

CourseCraft's interface is available in 26 languages besides English. You do not need to be a programmer or install any tools to fix a word, improve a phrase, or finish a missing row—you can do everything right in your web browser on GitHub.

These translations were created and reviewed with AI. They are a starting point, not the final word: **corrections from native speakers always win.**

## How to find a text

1. Open the [`locales/`](../locales) folder on GitHub.
2. Open the folder for your language (using its code from the table below, such as `de`, `hi`, or `ja`).
3. Click **`coursecraft.tsv`**.
4. Use your browser's find shortcut (`Ctrl+F` on Windows/Linux, `Cmd+F` on macOS) or GitHub's search inside the file to search for the word or phrase you see on screen.

Lines starting with `#` are notes and are ignored. Blank lines are ignored too. If a phrase is missing from the file, CourseCraft simply shows the English text.

## What the three columns are

Every row in `coursecraft.tsv` has **three columns separated by a single Tab character**:

```text
context	English source text	translation
```

1. **Context** (first column): usually empty, so the row starts with a Tab.
   - Leave this column alone.
   - Words like `comment status` tell apart two different meanings of the same English word (for example, *Open* as a button vs. *Open* as a status).
   - Special markers (`@id`, `@msg`, `@plural`) tell CourseCraft how to use that row.
2. **English source text** (second column): the original English text from the app. Do not edit this column.
3. **Translation** (third column): the text CourseCraft shows in your language. **This is the only column you edit.**

Make sure you keep the exact Tab characters between the three columns, and do not replace a Tab with spaces.

## What must stay as it is

- **Placeholders in curly braces** such as `{name}`, `{n}`, `{count}`, `{id}`, or `{total}`: keep every placeholder spelled exactly the same. You can move it anywhere in the sentence that sounds natural in your language.
- **Trailing ellipsis `…`**: if the English ends with `…` (the single ellipsis character, not three dots), keep `…` at the end of your translation. If the English does not end with `…`, do not add one.
- **Escape codes**: keep `\n` (new line), `\t` (tab), and `\\` (backslash) where the English uses them.
- **Product and built-in names**: leave `CourseCraft`, `Inter`, `Atlas`, `Signal`, `Orchard`, `Harbour`, `Kite`, and `Ledger` untranslated. Keep standard acronyms such as `SCORM`, `cmi5`, `xAPI`, `LTI`, `PDF`, `MP4`, `CSV`, and `XLIFF` as they are.
- **Numbers**: CourseCraft uses Western/Latin digits (`0`–`9`) across every language.

## Style in five lines

1. Use everyday words a casual user says out loud—never stiff, literary, or dictionary-pure wording.
2. Keep common tech words familiar (in your script if that is how people usually write them).
3. Keep buttons, tabs, and menu items short so they fit cleanly on narrow screens.
4. Use the same word for the same thing everywhere in the app (for example, always use one word for *slide* or *layer*).
5. Write from the plain meaning of the English—never copy wording from another commercial tool.

## Plural rows (`@plural`)

Rows whose first column is `@plural` handle singular and plural counts.

- The English column has two forms separated by `|`: `one|other` (for example, `Imported {n} file.|Imported {n} files.`).
- The translation column lists your language's plural forms separated by `|`, in the exact count shown in the table below.
- Do not leave any form empty, and keep every `{name}` placeholder in every form that needs it.

Example (German, 2 forms):

```text
@plural	Imported {n} file.|Imported {n} files.	{n} Datei importiert.|{n} Dateien importiert.
```

Example (Russian, 3 forms):

```text
@plural	Imported {n} file.|Imported {n} files.	Импортирован {n} файл.|Импортировано {n} файла.|Импортировано {n} файлов.
```

Example (Japanese, 1 form):

```text
@plural	Imported {n} file.|Imported {n} files.	{n} 個のファイルをインポートしました。
```

## Edit on GitHub in your browser

1. Sign in to a free GitHub account.
2. Open `locales/<code>/coursecraft.tsv` on GitHub and click the **pencil icon** (Edit this file). If GitHub offers to fork the repository for you, click **Fork this repository**.
3. Change only the third column of the row(s) you want to improve. Keep the Tabs, placeholders, and trailing `…`.
4. Click **Commit changes…**, add a short plain description (for example, `Hindi: clearer word for Preview`), and choose **Propose changes**.
5. Click **Create pull request**. A maintainer will review and merge it.

## Or simply open an issue

If you prefer not to edit the file yourself, **[open a translation issue](https://github.com/ad1-kamath/coursecraft/issues/new?template=translation.yml)** and tell us:

- the **language**,
- **where** you saw it (ribbon, panel, dialog, or message),
- the **word you see** now,
- the **word you would use** instead, and
- **why** (optional).

## Languages

| Code | Language | Native name | Direction | Plural forms |
| --- | --- | --- | --- | --- |
| `de` | German | Deutsch | Left to right | 2 |
| `es` | Spanish | Español | Left to right | 2 |
| `fr` | French | Français | Left to right | 2 |
| `id` | Indonesian | Bahasa Indonesia | Left to right | 1 |
| `it` | Italian | Italiano | Left to right | 2 |
| `nl` | Dutch | Nederlands | Left to right | 2 |
| `pl` | Polish | Polski | Left to right | 3 |
| `pt-br` | Portuguese (Brazil) | Português (Brasil) | Left to right | 2 |
| `tr` | Turkish | Türkçe | Left to right | 2 |
| `ru` | Russian | Русский | Left to right | 3 |
| `bn` | Bengali | বাংলা | Left to right | 2 |
| `gu` | Gujarati | ગુજરાતી | Left to right | 2 |
| `hi` | Hindi | हिन्दी | Left to right | 2 |
| `kn` | Kannada | ಕನ್ನಡ | Left to right | 2 |
| `ml` | Malayalam | മലയാളം | Left to right | 2 |
| `mr` | Marathi | मराठी | Left to right | 2 |
| `or` | Odia | ଓଡ଼ିଆ | Left to right | 2 |
| `pa` | Punjabi | ਪੰਜਾਬੀ | Left to right | 2 |
| `ta` | Tamil | தமிழ் | Left to right | 2 |
| `te` | Telugu | తెలుగు | Left to right | 2 |
| `ja` | Japanese | 日本語 | Left to right | 1 |
| `ko` | Korean | 한국어 | Left to right | 1 |
| `zh-hans` | Simplified Chinese | 简体中文 | Left to right | 1 |
| `zh-hant` | Traditional Chinese | 繁體中文 | Left to right | 1 |
| `ar` | Arabic | العربية | Right to left | 6 |
| `ur` | Urdu | اردو | Right to left | 2 |

Want to add a language that is not listed yet? Open an issue or start a discussion in this repository.
