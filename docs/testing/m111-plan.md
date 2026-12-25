# M111 plan: CourseCraft in your language

The whole editor in 26 languages besides English, in words a casual user understands. Approved by the owner on 2026-12-25. Ships as the next release after 0.20.0.

## Decisions
- **Languages:** hi, kn, ta, te, ml, bn, gu, pa, mr, or, ur, it, es, pt-br, de, fr, pl, nl, tr, ru, id, ar, ja, zh-hans, zh-hant, ko.
- **Wording:** transcreated, not word for word. Everyday words, common English tech words in the local script, nothing pure or bookish. Existing craft-i18n words are used where they fit.
- **Fonts:** Inter stays for English and every character it has. One Google Sans file (OFL, about 5 MB) covers the Indian scripts, Arabic and the rest. Japanese, Chinese and Korean use a font installed on the computer. The licence and trademark notice ship with the font; its name is never used to suggest a link with its maker.
- **Catalogs live in this repository** (`locales/<locale>/coursecraft.tsv`) and are always built in, so a release can never lose them. Rows reused from craft-i18n are credited. Offering them back to craft-i18n is the owner's decision.
- **One message, one lookup.** No sentence is put together from translated pieces: word order differs between languages.
- **Right-to-left** (ar, ur): offered only when the editor mirrors its layout. If mirroring proves too large, they wait for the next release and the owner is told.
- Course content, the learner's player labels, the command line, logs and saved files do not change with the interface language.

## Part A
1. Fonts: Google Sans behind Inter for the interface; installed fonts for Japanese, Chinese and Korean; all 26 languages drawn and checked in pictures.
2. Every interface text goes through a lookup: plain literals, tooltips, dialogs, messages, command names. Pseudo-language test over every tab, panel and dialog.
3. Whole sentences: trigger summaries, counts and messages now built from pieces.
4. Catalogs in the repository, built in by default, with a check for missing rows, placeholders and plurals.
5. Language picker with each language's own name, "Automatic" from the system, and the web editor.
6. Long and tall text: ribbon, panels and dialogs in German, Tamil, Malayalam and Japanese at laptop size.
7. Right-to-left layout for Arabic and Urdu.
8. Translate the texts steps 2 and 3 added; review.
9. Docs: how a native speaker corrects a word without building the app.
10. Break-it hunt.

## Part B
Fix every hunt bug, full gate, release checks on Linux, Windows and in browsers.

## Not verified by machine
Native speakers should read each language. Italian: Luca. Hindi and Kannada: the owner.
