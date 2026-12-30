# Changelog

What changed in each release, newest first. Versions follow [semantic versioning](https://semver.org): until 1.0, a minor version (0.x) may change things, but a project saved by an older CourseCraft always opens in a newer one.

## Unreleased

- **The interface in every language:** the texts that 0.24.0 added, and the notes of the accessibility check, **Test course** and **Why?**, are now translated in all 26 languages, and so is everything new in this version. Before, 25 of them showed these 266 texts in English.
- **Fix buttons in the accessibility check:** many findings in **Check course** now have a button that repairs them, and **Fix all** does the safe ones in one go. Where a person has to decide, the button opens the right field or window. **This is fine** takes a finding off the list; it comes back if you change what it is about. These answers are kept in your project file, but an older CourseCraft that saves the file drops them.
- **Many questions at once:** select several question slides, and the Question panel sets points, points off, attempts, shuffle and the time limit for all of them. Only what you change is changed.
- **One after another:** select objects, choose Animations › One after another… (or right-click a row of the timeline), set the time between them, and they start in turn. It can also give a fade to those without an entrance.
- **Phone view beside the slide:** open it from the View tab and see how the slide reads on a phone while you edit. Move blocks up and down there, or hide them on phones.
- **Guided lessons:** Help › Tutorials has four short lessons: your first slide, your first quiz, a button that opens a layer, and publishing. Each opens a practice course and points at the real buttons.
- **The player in 14 more languages:** the buttons, messages and hints learners read (Next, Submit, Menu, quiz messages) now also come in Arabic, Bengali, Chinese (Traditional), Gujarati, Hindi, Kannada, Malayalam, Marathi, Odia, Punjabi, Russian, Tamil, Telugu and Urdu. They follow the language of the course. With English that makes 29. Before, a course in these languages showed English buttons; publish it again to change that. Words you typed yourself stay.
- **Right to left:** the names on the tabs of the player's panel are in the middle of their button in Arabic and Urdu too.
- **Fixed:** a question you remove while still typing in it stays removed. Before, it came back with the text you had typed.
- **Fixed:** in a narrow window, the note in Preview that only some slides are shown no longer runs into the buttons beside it.

## 0.24.0

Many fixes to what 0.23.0 brought, and some work made shorter: finding a picture among hundreds, timing a motion path, formatting a table, updating CourseCraft on Windows. Most of this release is the work of Luca. Thanks to Luca!

- **Media Library:** it opens at once, also with hundreds of large photos. Filter by kind, choose the order, see the files as a grid or a list, and find beside the chosen file its preview, its size and links to the slides that use it. The whole window works from the keyboard. A file you import there stays in the course when you save, used or not.
- **Motion paths keep time with their object:** when you move an object's bar on the timeline, a path that starts by itself moves with it. **Starts** can count from the slide's timeline instead, and **Path position** says whether the path moves with the object or stays fixed on the slide. A course with a path that follows the slide's timeline saves as format version 2 and does not open in CourseCraft 0.23.0 or earlier.
- **What learners type is kept:** a text or number typed in a field is saved, and the triggers that watch it run, before the click that follows does its work. Before, a click on Next or Submit could come first and use the old value.
- **The Windows installer closes CourseCraft itself:** also the copy without a window that an AI assistant starts, which used to stop the installation. An open editor is asked to close first, so you can save your work. The editor's process now ends within seconds after its window closes.
- **Main language of a course:** change it in Slides › Translations › Languages with **Change…**, or in File › Course Info…, from a list you can search. It translates nothing. Lists of languages put a language before its regional forms.
- **Fixed scale on the timeline:** a second is as wide on every slide. The button is beside Duration; Alt+0 shows the whole slide and Alt+1 goes back to the normal fixed scale. Moving the bar of a paragraph pushes the next ones instead of passing over them.
- **Select and resize:** a selection box drawn upwards takes only the objects entirely inside it, one drawn downwards everything it touches. Ctrl with the arrow keys resizes the selected objects by one pixel, with Shift by ten.
- **Tables:** with several cells selected, font, size, colour and alignment change in all of them. Typing on a highlighted cell replaces its text, and quick typing around Tab goes to the right cells.
- **Less clicking for text:** type into a shape right after drawing it, use Ctrl+B, Ctrl+I and Ctrl+U on a whole selected text box, and make or update a text style from the look of the selected box. Symbols and references replace the selected words.
- **Move scenes:** right-click the name of a scene for Move Scene Up and Move Scene Down, or drag the name in the Slides panel.
- **A message for each answer:** with feedback by choice, a line says which answers share a text, and **Separate text for** gives one its own.
- **Ready-made interactions:** they start below the slide's title, their panels are solid, and their text is readable on every theme.
- **Questions from a spreadsheet:** the columns can be separated by commas, semicolons or tabs.
- **Questions and results:** a question slide with a Submit button of its own no longer shows a second one on the player bar. The bar's button comes back when a trigger hides that button or its time on the timeline ends. The Print button of a new certificate is inside its border. Text lines of a question slide in an imported outline are kept.
- **Check course:** accessibility findings are grouped by slide. The status bar counts problems, and accessibility errors and warnings, together, and leaves out notes and advice on unfinished work. Media that are in the course are no longer reported as missing.
- **Preview › Why?:** conditions are written in words, and **Open trigger** goes to the trigger it explains.
- **Publishing:** Package size includes the player, about 5 to 6 MB. The warning that an LMS would get no result shows only when you publish for an LMS.
- **Translating:** the translation box on the slide opens with the cursor in it. Exported files leave out the player's words that CourseCraft already knows in that language.
- **Voice and captions:** Record narration shows the slide's notes while you record. Transcription follows the course's main language with the models that know it. Only one of the sound and caption windows opens at a time.
- **Times in seconds:** Properties, triggers and review documents write 1.5 s, no longer 1500 ms. Version History and comments use your computer's own time.
- **The player:** a dropped object is drawn above its target, the label of an outlined button stays readable when the button fills with colour, keyboard focus reaches a layer whose objects appear late, long tab names go on a second row, and text in Arabic script no longer changes the height of its line.
- **Easier to find and read:** the Keyboard shortcuts window lists all of them, Command Search opens while you type and finds Course Info, and the accent colours of the themes Lagoon, Meadow, Ember and Ink have more contrast in new courses.
- **Autosave keeps what you are typing in a panel:** text in Properties, notes, the question form, the states list or a translation box reaches the autosave while you are still in the field. Before, a crash lost it.
- **Chart translations and colours stay with their row:** in the chart data window, a row or series you move, add or delete keeps its own translation, also when two are identical, and its own colour when the course changes meanwhile. Scripts can say where each row came from with `categories_from` and `series_from` in `chart.set_data`.
- **Works offline, renamed courses:** when a learner's browser has no room for a course in an LMS, the copy kept under the course's old title is deleted to make room.
- **Player menus for screen readers:** the languages on the player bar are read out one by one, each in its own language, and can be picked by touch as well as by keyboard. In the caption size menu, a pick no longer throws the screen reader out of the menu, and Escape closes it again.
- **New texts of the editor:** the texts added in this version are in English and Italian for now. In the other languages they show in English.

## 0.23.0

One course can now hold several languages, and learners choose theirs. Published courses can keep working without a connection, slides can turn into a readable column on phones, and packages published from Rise open as courses you can edit. Motion paths, quizzes, triggers, components, charts and the player all gained a lot too. Most of this release is the work of Luca. Thanks to Luca!

- **Course format version 2:** a course that uses only options CourseCraft 0.22.1 understands keeps saving as format version 1 and still opens there unchanged; a course that uses any new option saves as format version 2 so older builds show an update message instead of a parser error. This build reads both 1 and 2. Exported player presets write version 2, and import reads versions 1 and 2.
- **Finished SCORM courses stay finished:** a learner who completed a course and opens it again keeps the result, also on an LMS that starts a new attempt after a normal exit. In SCORM 1.2 and SCORM 2004 a finished course is now always closed with "suspend", where earlier versions closed it as ended, so the LMS keeps the place and the answers.
- **Bend motion paths:** drag the dot on any segment of a motion path to curve it, and the small squares to fine-tune the curve.
- **Motion path shapes:** Add Motion Path has a menu with Arc, Turn, Circle, Square, Triangle, Star, Figure eight, Wave and Spiral, and **Draw Path** to draw your own on the slide.
- **Motion path timing:** a path can **Repeat** up to 1000 times, run at a **Speed** in pixels per second instead of a duration, and, when started again, **Move on from there** instead of starting over. PowerPoint motion paths keep their repeats.
- **Spotlight:** hovering a Reveal or Hide tile loops the effect on the slide, both galleries have a **None** tile, and the hole of a mirrored shape turns the right way when its group turns.
- **Import from Rise:** a SCORM package published from Rise opens as an editable course: text, lists, pictures, media, questions, and tabs and accordions as layers, with a report of what changed.
- **LTI: pick a course inside the LMS.** `coursecraft-lti` can serve several courses (`courses` in `lti.json`), and an instructor picks one when adding the tool. Configuration files with one course work unchanged.
- **LTI: class list.** An instructor can see who has not started, who finished and the score, when the LMS shares its class list: through a link of its own from the picker, or first on every course link with `class_list_first` in `lti.json`.
- **LTI: grades survive an outage.** A score the LMS cannot take is kept in a folder beside `lti.json` and sent again, also after a restart. A better score replaces the one that waits, and a grade that could not be delivered is marked in the class list.
- **Common Cartridge:** Publish › LMS can write an `.imscc` file, which an LMS turns into its own modules, pages and quizzes. The Publish window lists what a cartridge cannot hold before you publish.
- **Works offline:** a new choice in Publish for Web and LMS packages, off by default. The learner's browser downloads and keeps the whole package, so a dropped connection no longer stops the course. A Web course can also be opened without a connection; a course in an LMS cannot. A course you publish again is never shown from an old copy.
- **SCORM and a dropped connection:** progress the LMS missed is kept and sent again, in order, when the connection is back. The learner is told that it is not saved yet, and when it is.
- **Several languages in one course:** Slides › Translations (also File › Translations…) adds a language in seconds: choose what is translated (slide texts, pictures and media, player, captions), see how much is done, and find AI translation, export and import in the same window. Publish one package where learners choose, or one per language. A globe at the bottom right changes the language the slides are shown in.
- **Player labels in the course's language:** Next, Submit, results, menus and screen-reader labels in 14 languages. Your own labels still win.
- **Translation files:** export and import XLIFF 2.0 and CSV besides XLIFF 1.2, and spelling is checked in the course's language with the dictionaries of your computer.
- **Components:** save a group of objects once and use it on many slides. Change the original and every copy follows, while each copy can keep its own text, picture, colour or visibility.
- **Phones:** on a phone held upright a slide can become one column that scrolls, with text of a readable size, for the course or slide by slide.
- **Your own player:** a menu in your own order with headings and links, side menu, top bar or no bar, up to 8 buttons of your own, colours from the theme, a picture around the slide, and settings for the learner (text size, high contrast, less motion).
- **Triggers:** right-click, focus, slider, layer and media events; open a file, go to a time on the timeline, stop all media, set focus, reset states; more ways to calculate, compare and show variables; 44 built-in variables. **All triggers** of the course are in one list, to search and change together.
- **Quizzes:** several quizzes in one course, each with its own results slide, passing score, attempts and time limit; points off for a wrong answer, bank questions always or never drawn, answers placed on the slide as objects, and printed results.
- **Next and resume:** hold Next on a slide until any condition you write is met, and ask learners whether to resume.
- **Look of objects:** blend modes and backdrop blur, inner shadows and several shadows on one object, line ends, gradient lines, stacked text, text that scrolls, several slide backgrounds and text by list level on masters.
- **Charts that take their colours from the theme:** the bars, lines and slices of a new chart stand out from the background, differ from each other also for colour-blind learners, and follow a change of theme. A colour you choose stays, and **Auto** beside it in Properties gives it back to the theme. Charts you already have keep their colours. A course that uses automatic chart colours saves as format version 2 and does not open in CourseCraft 0.22.1 or earlier.
- **Chart labels and text:** the slices of a pie or doughnut say their value, their percentage, both or nothing, and all the text of a chart can be bold or italic. Numbers in charts follow the language of the slides, `1.234,5` instead of `1,234.5` where a comma is the decimal sign: on the slide, for screen readers, in the data window and in exported pages. This also changes how charts you already have look in those languages. A course that uses the new label, bold or italic options saves as format version 2 and does not open in CourseCraft 0.22.1 or earlier.
- **Bigger charts:** a chart holds up to 100 categories instead of 64. A legend with many names gets smaller text and, at the side, up to three columns before it leaves any out, and a warning says when it has no room. Agents and scripts can paste cells from a spreadsheet into a chart with `chart.paste`, read just as the data window reads them. A course with a chart of more than 64 categories saves as format version 2 and does not open in CourseCraft 0.22.1 or earlier.
- **Media:** captions in several languages for one clip, background sound that goes down under a voice, playback speed and fades, screenshots, and narration made again when its text has changed.
- **Hard-to-read colours:** one window lists every text that is hard to read, with the nearest readable shade, and fixes them in one step.
- **Imports:** a report by area leads to each slide and object that changed. PowerPoint and Storyline projects keep more of their look, variables, triggers and player settings.
- **Review documents and video:** PDF and Word can list triggers, answers, alternative text and narration; a video can carry its captions as a file or in the picture.
- **For scripts and agents:** `check-package` says whether a published zip is ready for an LMS, `render.contact_sheet` draws the whole course on one picture, and slides can be rendered at the phone size.
- **Buttons that unlock:** in a published course, a button that starts disabled and is enabled later can now be used with the keyboard and by screen readers. It stayed plain text for them.
- **Command line:** `snapshot-editor --language hi` takes a picture of the editor in another interface language. `scripts/readme_media.py` remakes the README pictures and the tour with it.

## 0.22.1

Every question type, checked from end to end: in the editor, in Preview and in the published course. The question text can now be placed freely on all 14 types, Review shows the right answer everywhere, and dozens of smaller faults in answering, retrying and reporting are fixed.

- **Move the question text on every question type:** it can now be selected, moved and resized on Fill In, Word Bank, Matching, Drag and Drop and all the others, as on Multiple Choice. The answers of the types that draw them as one block can be moved and resized too, and **Reset layout** puts everything back. Thanks to nexariusol.
- **Slide designs on Drag and Drop and Hotspot questions:** the question text takes the title place, a "Drop here" label stays with its target, and the items and targets, or the hotspot picture with its regions, move into the design's content area together. Thanks to nexariusol.
- **Word Bank:** short words no longer break onto two lines, and sentences in right-to-left languages run from the right.
- **Survey questions and essays** no longer tell the learner "Correct!": new ones say "Thank you! Your answer has been saved."
- **Hotspot markers** no longer show through the feedback box.
- **Submit stays clickable:** answers no longer cover the Submit button in slide designs with a low content area, and a question added to a bank no longer gets a second Submit button.
- **Readable answers:** what the learner types or picks, text inside the light answer boxes, and Word Bank sentences on dark slides, stay readable whatever the theme.
- **Changing the question type** clears what the new type cannot use, such as per-answer feedback, a Try Again layer on a survey, or triggers that wait for a deleted answer. Changing to Hotspot adds a placeholder picture instead of failing.
- **Edit questions with the keyboard:** arrow keys move the picked question text, answers or hotspot region, Escape lets go of it and Delete removes a hotspot region. Double-clicking the question text opens the Question panel instead of editing what lies behind it.
- **Right controls for each type:** Shuffle and Score in the ribbon offer only what the question type can do.
- **Try Again, resume and review:** a Fill In linked to a text box can be answered again, an answer is no longer graded against a question that was changed in an update, and Review shows the learner's own pick on every type.
- **Copies and resizing:** a copied Fill In keeps its own text box, and changing the slide size scales the question's text too.
- **Find and replace, review documents and spreadsheet import** now include the Word Bank sentence, and an imported Word Bank slide's title no longer gives the answers away.
- **Keyboard and screen readers:** Freeform options can be reached and picked with the keyboard, the learner's answer is read after a question is locked and in review, and a sequence's rows are read in review.
- **Review shows the right answer** for Sequence, Word Bank and Drag and Drop too, on a light plate that reads on any slide. Answers can no longer be changed by clicking or typing during review.
- **The review bar** no longer covers the top of the slide, survey questions are no longer called correct there, and the marks no longer hide an answer.
- **Typed answers** match however an accent was entered, so `café` is never marked wrong because of the keyboard it was typed on.
- **Try Again** puts every picked Freeform option back, and a drag item goes back to the state it started in.
- **LMS reports:** the learner's and the right answer always use the same names, lines of an essay no longer run together, long lists end on a whole item, and a question whose text is a text box on the slide is reported with that text.
- **Preview:** Escape while dragging an item, or with a Word Bank word picked up, puts it back instead of closing Preview.

## 0.22.0

Show your numbers in charts you can edit, or bring them in from PowerPoint, and decide exactly when a course counts as complete: any or all of slides viewed, a quiz result and a variable. Next can wait until the videos on a slide have been watched. A deliberate attempt to break it all found 22 bugs before release, and all of them are handled.

- **Combined completion rules:** require either any or all enabled rules to complete a course — all slides, a count or percentage of slides viewed, a quiz result, and a course variable condition. Under "all", a quiz result waits until the remaining rules are met, every learning platform package respects it without finishing early, and progress survives closing and reopening.
- **Lock Next until videos are watched:** hold the Next button until every video on the slide has been played through. Skipping ahead does not unlock it, broken or unreachable videos never trap a learner, and learners see a clear tooltip and screen-reader hint while Next is locked.
- **Preview rule checklist:** the Preview LMS panel now lists each completion rule and its current status, and the Preview explanation panel says when Next is waiting on videos.
- **Editable data charts:** Insert › Chart adds column, stacked column, bar, stacked bar, line, pie and doughnut charts, with a Chart Tools tab, chart settings in Properties, and a data grid that takes a paste from a spreadsheet (decimal commas, currency signs and percentages included) and lets you add, delete and reorder rows and columns. Format Painter copies a chart's look to another chart.
- **Consistent charts and screen-reader tables:** charts draw the same in the editor, Preview, published courses, thumbnails, PDF, Word and video exports, with optional bar patterns, value labels, custom prefixes and suffixes, readable contrast, and a real data table for screen readers.
- **PowerPoint chart import:** imports column, stacked column, bar, stacked bar, line, pie and doughnut charts from the values saved inside a presentation, keeping missing points as gaps and listing unsupported or combined charts by name.
- **Screen readers in published courses:** table rows and cells are marked at their real place on the slide, and the slide position, volume and video position sliders have names. Before, a screen reader could highlight the wrong spot and called every slider just "slider".
- **In your language:** all new menus, settings and messages are translated into the 26 interface languages.
- **Command line and agents:** scripts and AI agents can configure completion rules, the video watch lock, and charts using the same commands as the editor.

## 0.21.0

CourseCraft now speaks your language, 26 besides English, and the whole editor has a calmer, redesigned interface: what authors use every day is in view, the rest is one clear step away, and every setting has one place. Thanks to Luca for the redesign.

### Languages

- **26 interface languages:** CourseCraft's editor now speaks German, Spanish, French, Indonesian, Italian, Dutch, Polish, Portuguese (Brazil), Turkish, Russian, Bengali, Gujarati, Hindi, Kannada, Malayalam, Marathi, Odia, Punjabi, Tamil, Telugu, Japanese, Korean, Simplified Chinese, Traditional Chinese, Arabic and Urdu besides English. Menus, dialogs, messages and whole trigger sentences are translated. Your courses, the learner's player and the command line stay as they are. The translations were made and reviewed with AI: if a word is wrong, [docs/translating.md](docs/translating.md) and the **Improve a translation** issue form show how to fix it right on GitHub.
- **Pick your language** by its own name, or leave it on **Automatic (system)**, in Preferences › Language or with the globe button on the start screen. It changes at once, without a restart. Japanese, Chinese and Korean use the fonts of your computer and tell you if none is installed.
- **Right-to-left layout:** in Arabic and Urdu the ribbon, panels, menus and dialogs are mirrored. The timeline, the slide and media controls stay left to right.
- **Small windows:** dialogs stay inside the window with their buttons in reach, and ribbon tabs that do not fit move into a **More tabs** menu.
- **Easier to see:** empty check boxes, unselected radio buttons and text fields have a clear outline in the light and dark theme, labels in the Timeline and Question panels no longer touch the edge, and dialogs have thinner scrollbars.
- **Theme packs:** a new colour variant starts with the plain name `Variant 1` in every language.

### A calmer editor
- **The right column** has the full height for Properties, Triggers (with their number) and Question, with Slide Layers below. Selecting an object no longer takes you out of Triggers. The timeline has the whole width and folds to one line. A saved panel layout is reset once.
- **Ribbon:** tabs no longer jump while you type or insert, Preview and Publish are always at the top right, the Font and Paragraph groups are in a clear order, and Shape Fill, Shape Outline, Button Fill and Button Border open a palette. Table asks for rows and columns. Controls whose feature is not built are hidden instead of grey.
- **Triggers** read on separate lines, never cut: the action, when it happens, and its condition. A new trigger never picks an object for you. Right-click an object to add one.
- **AI tab:** Transcribe, Captions from Transcript, Sync to Narration and Speech Models are now here; before, they were only in the timeline's right-click menu, Properties and Preferences. AI Settings links to the speech models too.
- **Command search** finds every kind of question, and adds it.
- **Names:** objects are called by your name for them, else by their text, else "Button 1", not by an internal id.
- **Course Map** uses the whole window, and shows the jumps of the slide you select or point at; Show all lines shows the rest.
- **Start page** without a course shows only what you can do there.

### Dialogs
- Every dialog has the same frame, with squarer corners, wider forms and its buttons at the bottom right. Dialogs with many settings list their categories at the left.
- **Player window:** all player settings beside a live preview of the real player. OK applies them in one undo step.
- The Course tab of Properties is gone: its settings are in the Player window, Course Info, Design and Publish. `--inspector course` is gone from the command line.
- **Publish** chooses SCORM 1.2 unless you say otherwise, and warns when nothing in the course can mark it complete.

### Fixes
- The first-run tour waits while a dialog is open, instead of covering it.
- A question from the ribbon or New Slide gets a slide of its own instead of covering the slide you were on.
- Menu arrows and the subscript button no longer show as boxes.
- "Appear" no longer shows a duration.
- Spelling underlines sit under the words in centred, right-aligned and justified text, and a new course in another language is no longer marked as misspelt English.

## 0.20.0

Cut any part out of a video or sound right on the timeline, and give a whole course a finished look: twenty slide designs that keep your content when you switch, themes that recolour everything in one step, and six theme packs, with your own to save and share. A deliberate attempt to break it all found about 50 more bugs before release; all of them are fixed. Built in M109 and M110.

### Cut video and audio on the timeline
- Take any part out of a clip on the timeline: split it at the playhead and click a part, or drag a range with Alt, then Remove. Click a join to restore the part, or drag either edge to move the cut. Trim start and Trim end have grips on the clip's bar too. Everything works from the keyboard. Thanks to yudark for the idea.
- Your course keeps the whole file, so every cut can be changed later. Publishing makes a new clip without the removed parts, so it plays smoothly and learners never get what you cut out. Cue points and captions move with the cuts.
- Properties lists a clip's removed parts with their times, Restore for each and Restore all. The same cuts can be made from the command line and by agents.

### Slide designs and themes
- **Slide designs:** Design › Slide designs has twenty designs for titles, sections, content, columns, pictures, quotes, numbers, steps and closing slides, drawn in your theme. Point at one to see your slide in it, click to apply it to every selected slide. Your words, pictures, triggers and timing stay, one Undo puts it back, and a design with no room for your content says why. New Slide, Insert Slide and command search have them too.
- **Themes change the whole course:** picking a theme or a font pair recolours everything drawn in the old theme's colours and fonts, in one undo step. Your own colours, fonts and pictures stay, and text that would become hard to read switches to a readable theme colour.
- **Theme packs:** six are built in (Atlas, Signal, Orchard, Harbour, Kite and Ledger), each with its own look for all twenty designs, four sets of colours and its own fonts. Save your course's look as a `.cctheme` file to use again or share. A pack says what will happen before you apply it. In the browser editor, packs show in the standard font, because their fonts come with the desktop app.
- Applying a layout now moves the slide's title, text, pictures and videos into the layout's places without losing or stretching anything.
- Slides pasted into another course, and slide templates from your library, bring their layout with them.
- Published courses leave out slide masters and designs that no slide uses, so they are smaller.
- For scripts and agents: `designs`, `set-design`, `packs`, `apply-pack` and `save-pack`, the same over `run`, `batch` and MCP, theme pack files in `validate` (now with `--json`), and a sample course, `examples/slide-designs`. A guide for authors is in `docs/slide-designs.md`.

### Fixes
- Text in Arabic, Hindi, Japanese, Thai and other scripts no longer draws blank or garbled when a slide mixes two fonts that both need a stand-in for that script (since 0.18.0). Timeline labels in these scripts no longer show as boxes.
- Published courses with a custom theme or heading font no longer lose characters used in question prompts and choices, buttons, checkboxes, radio options, entry placeholders, timers, numbered lists, captions, path text, state styles, or text boxes using an empty or legacy default font name; fonts that draw learner-typed input or text variables in controls or questions now ship whole.
- Switching a slide whose name follows its title box onto a layout without a title placeholder now stops following instead of leaving a stale warning.
- The accessibility check now measures text contrast against the shapes and pictures a slide master draws behind it, not only the slide colour.
- A cue point at the very end of a video now fires when the clip ends: the last second of the clip is checked against the last position the player knows when the host reports the end without reporting that final position, so a cue in that last stretch (or, for a clip started past its end, every cue) is no longer lost.
- A video or audio file whose sound starts late in the file (for example a second of silence before the sound begins) now keeps that silence in the editor, the audio editor, the desktop player, waveforms, speech-to-text timings, exports and published files, instead of the sound starting at once; ordinary files decode exactly as before. The publish cache encodes sound and video once more after the update, so files it kept from earlier versions are not reused.
- A portrait phone video now shows upright in the editor, the desktop player and exports instead of sideways, and a clip rendered from it at publish holds the picture upright in its pixels; existing courses keep their object sizes.
- Shortcuts such as Delete and Undo no longer act on the slide behind an open report, AI writing or quiz window, "apply to existing questions" or "delete unused masters".
- Starting a preview while the pointer had a theme previewing on the slide no longer leaves that preview on the editing slide.
- In a very small window the Insert Slide dialog now scrolls, so Insert and Cancel stay on screen.

## 0.19.1

A stability release with no new features. A deliberate attempt to break 0.19.0 found 47 bugs, and all of them are fixed, along with others found on the way: tables and typed values in the Properties panel, questions in the player, publishing into folders, and `.story` import. PDF, Word and video exports now draw text in every language with the fonts the editor uses, and Trim is back in plain view. Built in M108.

### Fixes
- Trim start and Trim end are back in plain view in Properties › Object for video and audio, instead of behind More…. Thanks to yudark.
- The MCP server now runs on a full-sized stack like the command line, so it no longer runs out of stack on Windows in an unoptimised build.
- Publishing into a folder from an older version no longer deletes your own files that merely start with the player name; only a recognised pair of old player files is removed.
- Publishing to a folder now works for media files with very long names, which previously failed with "File name too long".
- In a review copy, streamed audio and video whose file name contains a percent sign (such as `a%20b.wav`) now play instead of showing as missing.
- A clip trimmed to start a fraction of a second in now starts at the trim point in the web player instead of playing the trimmed lead-in.
- Retrying a quiz now clears a freeform question's pick, so a retried question is not already answered before anything is picked.
- A locked freeform question's feedback layer now reappears when its slide is revisited or the course is resumed, even when the slide resets its states on revisit.
- The player bar's Submit now grades the question when a conditional Submit trigger is skipped by its condition, instead of doing nothing.
- Resuming a course no longer paints a drag item in its drop state when its drop was not saved; the item starts from its start state.
- Validation now follows a question-bank draw slide's Show submit setting, so bank questions are neither flagged nor missed incorrectly.
- Test course no longer reports freeform, drag-and-drop and similar questions as stuck when the player bar's Submit is on: its learners now answer those questions the way a learner could, including leaving a drag item correctly placed when a wrong drop would go straight home.
- Properties fields no longer lose a typed value when you click another object or another Properties tab before confirming it, and confirming a field you did not change no longer writes the first selected object's value to every selected object (or detaches a slide or state from what it inherits).
- Table controls in Properties now act on the whole selected cell range (insert, delete, merge and cell fill), cell text and fill no longer show the previous table's values after switching tables or undoing, and deleting rows or columns can no longer leave a cell selection pointing past the end of the table.
- Borders › No Border on a styled table now also hides the edges the table style draws, in the editor, the player and exports; a single merged cell no longer offers inside border edges it cannot draw, and the border diagram now reports style edges it draws.
- Table cells can no longer be edited on the canvas while editing a custom state, and a merged cell's screen-reader rectangle now covers its whole span.
- Bold text in scripts the chosen font lacks (such as Russian and Greek) now falls back to a bold face of a matching installed font instead of a thin regular one, in the editor, the player, published packages and exports.
- MP4, PDF and Word exports and Save Picture now draw text in the fonts installed on your machine, matching the editor, instead of falling back to the bundled font.
- PDF review documents now show and carry every script (Arabic, Hebrew, Chinese, Polish and the rest) instead of turning characters outside Western European letters into question marks; right-to-left lines sit at the right margin, and the text stays searchable.
- A stretched picture inside a designer frame now fills the frame opening squeezed, instead of being cropped.
- The editor timeline now shows the same poses as the player when a trigger and a timed path start together, a path starting at the slide's end no longer moves its object, and an entrance that starts after the slide ends no longer starts chained paths.
- The text contrast check no longer passes faded text boxes whose fill is drawn translucent, and the font picker previews a substituted font the way the canvas draws it.
- Importing a `.story` file no longer loses an oval speech bubble that holds text: it now comes in as an oval callout with its text.
- Imported rectangular and rounded callouts now keep where their tail points, instead of always pointing at the default spot.
- An object state that removes its fill or its outline now shows that way after import, instead of keeping the Normal fill and outline.
- A state whose label was cleared now shows no label in that state, instead of the Normal label.
- Multiple-choice and form choices whose label was cleared no longer show the old label after import.
- If a master, layout or theme part of a `.story` file cannot be read, the import report now says its objects, colours and fonts were left out.
- If a slide part is missing from a `.story` package, the import report now says that slide was left out instead of silently importing one slide fewer.
- A freeform drawing with very many points now imports thinned to the point limit, keeping its shape and both ends, instead of being dropped.
- A trigger on one feedback layer that names an object from the layout both layers share now acts on that layer's copy, instead of the other layer's.
- A by-paragraph entrance set on a layout placeholder now keeps its sequence and paragraph starts on slide text that inherits it, instead of fading in all at once.
- Title and body placeholders set not to wrap now stay on one line after import, instead of wrapping onto several lines.
- Triggers on the check boxes of a multiple-response question now come in as choice triggers, instead of being lost.
- A video or sound that ends in the same moment the player is paused now finishes properly on resume — its end triggers fire once — instead of starting again from the beginning with its cue pop-ups reopening.
- Text in a script no available font covers (for example Hindi on a machine without a Hindi font) now draws as visible boxes in every weight, in slides, the players and PDF exports, instead of disappearing.

## 0.19.0

Review and comments: Publish › For review makes one `review.html` that reviewers open from their own disk to pin comments on slides and send back as a CSV file, which the editor merges into a new Comments panel. The offline speech models are up to 3× faster and lighter (transcription, word timing and the Kokoro voice), the editor has a new Properties panel by Luca, and published videos resume correctly after a pop-up. Built in M105 and M107, with every bug from a deliberate attempt to break them fixed.

### New
- A new Properties panel with Object, Animations, Slide and Course tabs replaces the four inspectors and the separate settings panels, in a new default layout with Triggers below it. Thanks to Luca.
- Tables: select a range of cells on the canvas, click borders on a border diagram, dashed pen styles, better Borders and Shading menus, and a plain header option. Thanks to Luca.
- Text boxes can have a fill, pictures and videos can stretch to their frame, and new Float, Grow and Wheel animation options. Thanks to Luca.
- Publish › For review now writes one `review.html` reviewers can open from their own disk with no server and nothing to install: the course (with earlier comments), its pictures and sounds, and the player all live inside the one file, with a short note for the reviewer beside it and any media too large to fit kept in a `media` folder next to it. The same copy comes from the command line as `publish --standard review`. It is never part of a learning-platform package.
- Reviewers can now comment right inside a review copy: open `review.html`, add your name once, pin comments on slides, reply to earlier comments, and export everything as a CSV file to send back. Comments are kept in the browser on that device and come back when the page is reopened, and media too large to fit inside the file can be picked from the course folder the review copy was sent with.
- Review comments can be exchanged as a spreadsheet-friendly CSV file (the format behind Publish › For review, coming in this milestone): CourseCraft can write and read it, including files Excel re-saves with semicolons.
- Review comments now live in the course itself (pinned on slides, with replies and a status) and can be added, edited and answered in the editor, imported back from reviewers' CSV files without duplicating, and exported again as CSV; comments whose slide was deleted are kept and flagged instead of dropped. Only For review copies include comments. Learner packages omit them.
- On a review copy, commenting works without a mouse: Add comment, then move the pin with the arrow keys (Shift for bigger steps), Enter to place it and Escape to cancel. Pins are labelled for screen readers ("Comment 3 by Dana: …"), the Comments button shows the drawer is open, saved and exported comments are announced, the drawer mirrors in right-to-left courses and becomes a bottom sheet on narrow screens, pins stay easy to tap at any zoom, and hundreds of pins on one slide cluster into a counted pin instead of covering the slide.
- Reviewers' feedback comes back into the editor: File › Import › Import feedback… (or dropping the exported CSV files on the window) merges one or more files into the course comments in a single undo step, warns first when comments come from another course, and then shows what merged — new, changed, replies, duplicates skipped, comments on deleted slides, and any rejected rows with their reasons, ready to copy.
- The imported comments have a home in the editor: View › Comments opens a panel listing them grouped by slide (deleted slides last) with filters for status, reviewer and round and a search box. Clicking a comment jumps to its slide, layer and moment in the timeline; from there you can set its status, reply as yourself, or delete it, and export the whole set back to a CSV file. The name replies carry is set in Preferences › Your name.
- Imported comments now show where they belong in the editor: a numbered pin on the slide for each positioned comment (coloured by its status, hover to read it, click to open it in the Comments panel) and a matching mark on the timeline ruler at its moment. View › Show comments hides both together, pins stay on their layer and follow the slide when its size changes, and none of them ever reaches a published course.
- Review rounds work from the command line and from an AI agent too: `comments list` (with a status filter and JSON output), `comments export` to a CSV file, and `import-feedback` to merge reviewers' CSV files back with a printed summary (exit 1 when rows were rejected), plus matching `comments_list`, `comments_export` and `import_feedback` agent tools and a step-by-step review-round recipe.
- Review copies are now checked in real browsers: CI publishes a course for review and opens `review.html` from disk in headless Chrome and Firefox and in Edge, adding a comment and exporting it each time (Safari, which cannot run headless, has a by-hand check in the review-round recipe). The command-line docs now say how large a review copy gets and what happens to media over the 50 MB in-page limit, and `examples/review-round/` holds a complete sample round — a course, two reviewers' CSV files and the expected merge summary.
- `bench-speech` command measures the downloaded speech models (Whisper, Parakeet, Cohere, the word-timing helper and Kokoro): load time, run time, real-time factor, peak memory, and word accuracy and word-timing error on the sample narrations, with an optional JSON report.
- Transcription and audio importing are faster: the mel spectrogram step (30 seconds of audio) now takes about 15–17 ms instead of 97–125 ms, and resampling 60 seconds of 48 kHz stereo audio to 16 kHz took about 66 ms instead of 107 ms through decode. The sounds heard and transcribed are unchanged.
- Speech-to-text models load faster: the weight loader reuses one read buffer and loads each tensor straight onto the chosen device, so whisper-small-en loads in about 280 ms instead of about 360 ms and cohere-nano in about 410 ms instead of about 490 ms on this Mac (CPU). The words and word timings are unchanged. An option to store linear weights compressed to 8-bit while they load is ready for a later step to switch on per model.
- Whisper transcription is faster because the decoder no longer redoes finished work: it remembers each token's attention results and only sends the newest token through the large word-choice step. On this Mac, whisper-small-en transcribed the 36-second sample narration in about 6.9 seconds instead of about 11.0 seconds on the CPU, and in about 1.2 seconds instead of about 3.0 seconds on Metal (where Whisper also now uses half-precision weights); whisper-base-en took about 2.1 seconds instead of about 3.3 seconds on the CPU. The words and word timings are unchanged. Windows and Linux get the CPU gain only.
- On Macs, the offline speech models now run on the graphics processor (Metal) when it works, in the editor and in the `transcribe` command, and fall back to the CPU for that model if loading or the first run fails. Parakeet, Cohere and the word-timing helper no longer stop with a Metal error: the word-timing helper runs a 36-second narration in about 2.3 seconds on Metal instead of about 6.1 seconds on the CPU, with the same words and word timings. (Parakeet and Cohere on Metal are still slower than on the CPU in this build; later steps in this milestone speed up their convolutions on Metal.) A new "Use CPU for speech models" checkbox in Preferences › Transcription forces the CPU. The Kokoro voice stays on the CPU for now because its Metal output is not yet close enough to the CPU output. Windows and Linux are unchanged.
- Transcription on the CPU now stores the large linear weights in a compact 8-bit form as they load: Whisper Small, Parakeet, Cohere Nano and the word-timing helper switch to it, while Whisper Tiny, Whisper Base and Cohere Full stay full-size, and Macs using the graphics processor are unchanged. On this Mac the 36-second test narration took about 3.0 seconds with Parakeet instead of about 4.7 seconds and about 2.1 seconds with Cohere Nano instead of about 4.5 seconds, and peak memory fell by roughly 900 MiB for Parakeet and 500 MiB for Cohere Nano. The transcribed words on the test narrations are unchanged.
- Cohere Transcribe models now process multiple audio channels together on Mac graphics (Metal). Nano also keeps its downloaded 16-bit weights and transcribed the 36-second test narration in about 0.9 seconds instead of about 5.3 seconds on this Mac. Full uses 32-bit precision to preserve word timing.
- Parakeet is much faster on Mac graphics (Metal): on this Mac the 36-second test narration took about 1.0 seconds instead of about 7.8 seconds with the previous Metal path (about 2.2 seconds on the CPU in the same conditions), because its convolutions no longer launch one tiny kernel per channel, its weights stay in half precision on the graphics processor, and the decoder reuses the prediction projection across blank frames and skips intermediate reads that checked for invalid numbers. The CPU still reads the final scores at every decoding step. On the CPU the convolutions stay direct, with batch norm folded into them at load time, so Windows and Linux keep the CPU path. The words are unchanged and the word timings stay within a few hundredths of a second of before.
- The word-timing helper is faster and lighter on Mac graphics (Metal): on this Mac the 36-second test narration took about 0.9 seconds instead of about 1.7 seconds, and peak memory fell from about 3.6 GiB to about 1.9 GiB, with the same word timings. On machines with 8 GB or less of memory — on Mac, Windows and Linux — the helper now works in 20-second pieces instead of 60, cutting its peak memory by about a third; Windows and Linux stay on the CPU path.
- The Kokoro offline voice is lighter and a little faster on every computer: its sound-making stage no longer builds very large temporary working buffers, so making the 35-second test narration peaked at about 1.5 GiB of memory instead of about 2.6 GiB on this Mac, and took about 14 seconds instead of about 15.5 seconds. The voice itself is unchanged (the output matches the previous version sample for sample within the usual rounding). On Macs the voice still uses the CPU, because its graphics-processor output is still not close enough to the CPU output.
- The Kokoro offline voice now starts speaking sooner and reads words in context: the Narration from Text preview begins playing after the first chunk is made (on the 35-second test narration, first audio at about 7.5 seconds instead of waiting for the full 18.5 seconds), each following chunk plays while the next is made, and a Stop preview button stops it; the generated file is unchanged. Sentences are now read as whole sentences, so a word such as "read" gets the pronunciation its context calls for ("You read yesterday" keeps the past-tense sound), with the word timings still on the right words. Single short sentences with no context-sensitive words sound exactly as before.
- Long recordings transcribe with a shorter overlap between chunks (2 seconds instead of 5), which on the 36-second test narration removed the duplicate words that used to appear where chunks joined — Whisper Tiny's word error rate halved and Cohere Full's word error rate improved, while the other models kept the same word error rate. On computers with 8 GB or less of memory, a speech model (transcription, word-timing helper or Kokoro voice) is now unloaded as soon as its job ends instead of being kept warm for five minutes, freeing its memory for the editor; bigger computers keep the five-minute rule.
- The player bar can show a Submit button on question slides, in place of Previous and Next until the question is answered. It grades the question and runs the triggers set to when the learner submits. Turn it on in Course settings › Player, or per slide in Properties › Slide › Player on this slide. Storyline projects keep the Submit button their slides show.
- Drag-and-drop questions can have items that belong nowhere: choose No target (distractor) for the item.

### Fixes
- Windows: playing or recording sound could crash when the part of the program that first used sound had finished; the sound service now stays loaded.
- The course loading screen no longer replaces its first, specific failure message with a generic timeout message: a browser without WebGL is now named plainly as the reason the player cannot start, and the loading wait is longer.
- Editor: Space plays paths started by triggers, formatting sticks on a multi-text selection, font size accepts typed numbers, preview plays the slide transition, and dragging one timeline bar moves the whole selection; thinner anti-aliasing edges, video decoded at its on-screen size, and fallback fonts that keep the same spacing. Many `.story` import fixes so imported slides match the published course. Thanks to Luca.
- A published video that pauses at a cue point now resumes from where it stopped when a pop-up layer is closed and Play Media runs, instead of restarting from the beginning. On web servers and learning platforms that do not support seeking within a file (HTTP byte ranges), any jump in a video or sound, such as a trim start, a cue that holds the video or a seek bar, used to send it back to the start; the player now skips jumps that would not move it and otherwise loads the file whole (up to 512 MB) so it can jump. Preview was not affected. Thanks to yudark.
- Publishing can no longer write over the course it publishes from: every standard (and the video, Word and PDF exports) refuses an output folder that is the course folder or holds the source `course.json`, and the editor's Publish window shows the same refusal. Publishing into a folder now records the files it wrote in its marker and removes only those on a later publish there, so your own files in that folder are never deleted; publishing into the project's media folder is refused (found in the M105 break-it hunt).
- Publishing a package into a folder that holds an older review copy now removes that copy — `review.html`, its note and its recorded media — so review comments can never ride along in an uploaded package; a review publish into an old package folder removes the package (found in the M105 break-it hunt).
- Publishing into a folder no longer writes through a symbolic link or hard link inside that folder: a linked destination or folder is refused, and every file is written beside its destination and renamed into place, so the linked-to file (including the course being published) is never overwritten.
- Commands that write a file now compare file identity, not just paths, when refusing to overwrite their input course, so a hard link to `course.json` cannot be used as the output (found in the M105 break-it hunt).
- The command line now says what a publish actually wrote: a folder publish no longer claims "0 bytes zip", and review media is described as beside `review.html` only when it was written to a folder (found in the M105 break-it hunt).
- On a review copy, pinning or picking a comment pin can no longer change the course: the click (and Enter or Space on a pin) goes only to the review layer, so quiz choices, hotspots, sliders, links, word banks and drags under the pin stay untouched, while the course's own Run JavaScript triggers and Open URL actions now run in the review copy exactly as in a web package (found in the M105 break-it hunt).
- On a review copy, a comment being written is never thrown away silently: starting a new pin, reply or edit (or cancelling) over unsaved text asks first whether to keep editing or discard, Add comment is unavailable while a comment box is open, Escape closes the comment box and the name prompt, and after placing a pin with the keyboard the focus lands in the comment box so typing goes straight in (found in the M105 break-it hunt).
- On a review copy, the first-run name prompt is now a proper modal dialog above the start screen: it takes focus on open, Enter saves the name instead of starting the course, its Save and Cancel are distinct from a comment box's for screen readers, and Whole slide and the This slide / All slides choices announce whether they are checked (found in the M105 break-it hunt).
- On a review copy, comment pins now sit under the name prompt, the comment box and the other review windows instead of painting over their text (found in the M105 break-it hunt).
- On a review copy, the toolbar now wraps onto a second line on narrow screens, so Cancel, Add comment on whole slide and Export comments (CSV) stay reachable at phone widths, and Cancel is a full touch-sized button (Escape still cancels placing) (found in the M105 break-it hunt).
- Web objects (pages and folders) now actually appear in a review copy: their content is set into the frame once it has been found in the course, instead of a placeholder that used to win and stay (found in the M105 break-it hunt).
- Sound and video whose names carry a `?` or `#` after the extension, trailing spaces, or capitals (such as `tone.wav?draft`) now play in a review copy with the right type, and media with an unrecognised name extension plays when the browser can tell what it is from its bytes (found in the M105 break-it hunt).
- A review comment saved with a browser clock set before 1970 now gets the right date instead of one a second out (found in the M105 break-it hunt).
- Importing a long chain of replies no longer slows down quadratically: checking 100,000 linked comments for reply cycles now takes well under a second instead of hanging (found in the M105 break-it hunt).
- Exporting comments to CSV and importing the file straight back now changes nothing, even when a date or course field had surrounding spaces; those fields are trimmed the same way in both directions (found in the M105 break-it hunt).
- A comment on a slide or layer that was later deleted can still be edited, have its status set and be replied to; only moving it to a new slide or layer checks that the new home exists (found in the M105 break-it hunt).
- Comment text now follows one character rule everywhere: characters such as U+FFFE that comments accept also export and re-import, C1 control characters are refused on input and export alike, a delimiter tie reads as a comma again, and an empty comment status is refused instead of quietly meaning "open" (found in the M105 break-it hunt).
- The Comments panel stays responsive with thousands of comments: groups, filters and the reviewer list are built once per change instead of every frame, and only the rows near where you are scrolling are drawn, so 10,000 comments no longer freeze the editor. The first View › Comments click now shows the panel (it used to close its hidden tab), jumping to a comment on a master slide opens Master View, a comment pinned far outside the slide still gets its pin at the slide's edge, and the "Slide N:" headings in the panel translate like the rest of the interface (found in the M105 break-it hunt).
- In the Publish window, choosing For review and then Web now publishes a Web package instead of snapping back to LMS (and the other way round), and re-importing feedback from another course no longer warns about another course when every row is already here unchanged (found in the M105 break-it hunt).
- Transcribing a long recording no longer repeats the word where two chunks join, when the chunks write it differently ("9." and "9", "To" and "to") or their timings only touch instead of overlapping, and words whose timings could not be sharpened now stay in the order spoken instead of being shuffled by their rough times; a genuinely repeated word such as "very very" is still kept. On the 36-second test narration this removed the repeated "9" for Whisper Small and Cohere Nano, whose word error rates improved, while the other models kept the same word error rate and word timings. Found in the M107 break-it hunt.
- A clip with no real speech — a single non-zero sample, a click, or under 100 ms of audible signal — now returns no words for every transcription model instead of inventing a few (Cohere Nano used to return five words for a one-sample click). Found in the M107 break-it hunt.
- Aligning a script to a recording longer than 15 minutes now places each word where it is spoken in the recording instead of squeezing the script into the last part: a short script spoken at the start of a 901-second recording used to time its only word at about 877 seconds. Found in the M107 break-it hunt.
- Long recordings now use a chunk overlap measured per model: Parakeet uses 3 seconds because at the 2-second overlap its word times on the 36-second test narration drifted to a 56 ms median onset error (58 ms on Mac graphics) from the 44 ms baseline, past the 5 ms tolerance — at 3 seconds the median is 42 ms (44 ms on Mac graphics) — while the other models keep the 2-second overlap that holds their tolerances. Whisper Tiny's median on that narration is 361 ms at 2, 3 and 5 seconds alike, 39 ms past its baseline at every overlap measured, and is recorded as an exception. Found in the M107 break-it hunt.
- The word-timing helper now reads numbers with leading zeros digit by digit ("007" as "zero zero seven", "000123" as "zero zero zero one two three") instead of as a quantity ("one hundred twenty-three"), so scripts containing codes, ZIP codes or phone extensions align to the spoken digits. Found in the M107 break-it hunt.
- Cancelling the Kokoro offline voice now stops the sentence already being spoken (within 400 ms in the regression test, instead of after the whole chunk), and a new narration cannot start until the cancelled one has stopped, instead of the two running side by side. Found in the M107 break-it hunt.
- Inline pronunciation markup such as `[read](/ɹɛd/)` now keeps its sentence context for the words around it and, for markup holding several words (`[hello world](/hɛloʊ wɜrld/)`), is spoken as written with its given sounds and timed as one word, instead of switching the whole text to word-by-word reading and garbling the marked words. Found in the M107 break-it hunt.
- The Kokoro voice no longer ends a sentence at titles and shortenings in the middle of one (`Dr.`, `Mr.`, `U.S.`, `e.g.`, `etc.`), so no pause lands after them and the sentence keeps its reading context; and a very long word split across chunks now gets one word timing covering all its pieces instead of ending after the first piece. Found in the M107 break-it hunt.
- Reading text aloud no longer stalls for seconds on long runs of brackets or other punctuation (4,000 bracket characters used to take several seconds before the first chance to cancel; they now take well under a second, and Cancel is checked while the text is being prepared). Found in the M107 break-it hunt.
- `bench-speech` now checks its output paths before running anything: `--json` or `--wav-out` naming a folder, the same file twice, or any input the run reads (the reference WAV, a sample file or a model file, including through a linked path) is refused at once instead of overwriting the input or failing after the whole benchmark. The `--reference` WAV must be mono at 24,000 Hz and non-empty, an incomplete sample folder is an error naming the missing file instead of a silent skip, and `--repeats` is capped at 100. Found in the M107 break-it hunt.
- The memory readings behind the small-machine speech settings now reject negative, zero and malformed figures instead of reading their digits as a positive size (`-1 MB` used to read as 1 MiB), and decimal figures read correctly (`8.5 GB` is 8.5 GiB, not 85). Found in the M107 break-it hunt.
- `transcribe` now takes `--device cpu|metal|auto` (default `auto`) and honours the saved "Use CPU for speech models" preference when auto, so the CLI can be kept on the CPU like the app. Found in the M107 break-it hunt.
- A Storyline drag-and-drop question with extra words that match no target is imported instead of being left out.
- A passage with drop targets over its blanks stays in place when an item is dropped on one of them; only a target's own label moves aside.
- A Storyline line motion path that ends where the object sits now brings it back there instead of moving it away by the same distance.
- A Storyline layer set not to hide other slide layers keeps them shown when it opens.
- Storyline feedback titles and texts the author moved or resized keep their own place on the feedback layer, and a title on two lines no longer gains an empty line between them.
- Duplicating a slide with per-choice feedback now points each choice at the copy's own feedback layer instead of the original slide's moved layer.
- Test course no longer reports a drag-and-drop question as stuck for the Fail learner: that learner now drops an item on a wrong target, so the question is graded instead of left unanswered.
- A panel now opens even when the panel it usually sits beside is closed (for example AI or Grid and Guides after Properties is closed), instead of the menu doing nothing.
- While the Reset theme confirmation is on screen, editor shortcuts such as Delete and Undo no longer change the slide behind it.
- The Publish window's Quality link now scrolls Course settings to Output quality even when Properties › Course › General is open behind it.
- Focusing a transition, animation or video cue field without changing it no longer adds an empty undo step, and choosing an effect for several objects including a spotlight now applies it to the objects that can play it instead of failing for all of them.
- Dragging in a colour picker's colour wheel now keeps the dragged colour when the pointer is released, instead of falling back to the colour the field started with.
- A locked object's text, button label and path points can no longer be edited in Properties, matching what the Lock tooltip promises; its timing and animations stay editable.
- Properties labels that stayed in English in translated builds now translate like the rest of the interface.
- The web editor and its media preview build for the browser again, as they did before this version: the playback code now asks for the browser timer it uses, so building them for the web no longer fails.

## 0.18.0

Initial support for course text in other languages and scripts: Arabic, Hebrew, Persian and Urdu (right to left), Hindi and other Indic scripts, Chinese, Japanese, Korean and Thai, in the editor, the published player, translation files and PowerPoint import. This is a first version: some text, fonts or editing in these scripts may still look or behave wrong, so check your course in Preview and in the published package, and please report anything that breaks. The shape gallery also had every shape checked and 73 drawing bugs fixed. Built in M104 and M106, with every bug from a deliberate attempt to break it fixed.

### New
- Course text now lays out knowing the course language, so the editor, preview and published player handle Arabic, Hebrew, Hindi, Japanese, Chinese, Korean and Thai text with the right language rules, and a published course page declares its language and reading direction (right to left where it applies) from the first moment it loads.
- Each paragraph can now read left to right or right to left (Home › Paragraph › Reading direction, or the Text inspector): Auto follows the paragraph's own script, and bullets, indents and alignment mirror on the right for right-to-left text such as Arabic and Hebrew.
- Course text now wraps at the right places in every script: Thai breaks between words even where there are no spaces, Japanese and Chinese punctuation stays off the start of a line, Korean breaks at spaces, and a word too wide for its box breaks between whole characters. English and other left-to-right text wraps exactly as before.
- In the desktop editor, text in a script the course font cannot draw (such as Arabic, Hindi, Chinese, Japanese, Korean or Thai) now automatically uses an installed font that has those characters, with the new glyphs sitting on the same baseline as the rest of the text, instead of showing empty boxes.
- Publishing now carries those fallback fonts into the package too, subset to just the characters the course uses while keeping their spacing, ligature and joining data, so published Arabic, Hindi, Japanese and other text is spaced and joined exactly as in the editor without relying on fonts installed on the learner's computer; publish and validate both warn about any character no installed font can draw, and stay fast for courses with thousands of different characters.
- Editing text on the canvas now works in every script: in right-to-left and mixed-direction text the caret and selection follow what is on screen, word jumps and double-click select whole words in Thai, Lao, Khmer and Burmese, Japanese, Chinese and Korean input shows its candidate window by the caret, and pasting or typing past the text limit never splits a character, an emoji or a joined-up cluster (the too-long warning now counts characters).
- Courses in Arabic, Hebrew, Hindi, Japanese, Chinese, Korean, Thai and other scripts no longer draw a validation warning just for using those scripts; translation files (XLIFF) carry those languages losslessly, and importing a PowerPoint deck keeps right-to-left paragraphs right to left and suggests the deck's language for the course.
- In a right-to-left course (Arabic, Hebrew, Persian, Urdu and similar), the published player now mirrors itself for the learner: the menu opens from the right, Previous and Next swap sides with flipped arrows, the seek bar fills from the right, and drawer, transcript and notice text aligns to the right. Left-to-right courses look exactly as before, and the arrow keys keep their meaning either way.
- Three new sample courses (`examples/languages-arabic`, `examples/languages-hindi` and `examples/languages-japanese`) show safety-training text in Arabic, Hindi (Devanagari) and Japanese, with right-to-left paragraphs and bullets, a numbered list, wrapped Japanese punctuation and text-entry and multiple-choice questions; each validates and plays through to a pass with its `pass.inputs.json`.
- Published Arabic text now joins up properly when the only matching font on the author's computer keeps its joining in Apple's AAT tables, and a run of text in one script (such as Japanese) now uses one well-known installed font at a normal weight instead of mixing several fonts and weights; the `render`, `snapshot-player` and `snapshot-editor` commands show the same installed-font fallback as the desktop editor.

### Fixes
- A line shape with zero height (or a vertical line with zero width) now draws, line callout tails dragged inside their box no longer cut a hole in it, a pie's text sits inside its wedge, and rounded and snipped shapes keep their text off the cut corners. XLIFF export no longer writes control characters its own import refuses, and names any text unit too large to import back.
- The cloud callout keeps its trailing circles round instead of cutting off the smallest one at the bottom, like the thought bubble fix in 0.17.0 (#61). Thanks to nexariusol.
- Every shape in the gallery was checked by drawing all 189 at several sizes, adjustments and outline widths, and the 73 that drew wrongly are fixed:
  - Basic shapes: the hexagon draws as a hexagon again instead of a square; braces and brackets draw cleanly with flat arms; the folded corner, teardrop, trapezoid, can and bevel keep their shape at every size and adjustment; the pie, chord, arc and block arc stay visible and uncrossed at every angle.
  - Arrows and callouts: the six arrow callouts draw as one silhouette with the arrow joined to its box; line callouts have a thin leader line; double arrows no longer show fins or notches where the shaft meets the heads; the striped arrow's stripes stay apart under a thick outline.
  - Banners and icons: the ribbons, trophy, thumbs up, medal, lock, lightbulb, graduation cap, sound and movie buttons, location pin and several flowchart symbols (direct access, stored data, collate, sort, terminator, delay, display) now draw as clean, recognisable shapes.
  - Text in shapes: text sits on the solid part of each shape and is wide enough for whole words (arrows, bubbles, triangles, stars, icons, flowchart symbols).
  - Thick outlines on sharp points (stars, explosions, triangles) no longer throw long spikes past the frame.

## 0.17.1

A fix release. Every bug from a deliberate attempt to break 0.17.0 (4 high, 20 medium, 4 low) is fixed, each with a regression test. Built in one milestone (M103).

### Fixes
- A model download now refuses a symbolic link planted in its staging folder instead of writing through it to a file outside the models folder.
- Cohere and Parakeet models now stop loading when their weights exceed that model's own expected size, instead of using far more memory than the model needs.
- Transcribing with `--vtt` now writes captions for a very long word instead of refusing it, and the transcript is saved even if writing the captions file fails.
- Preview this scene keeps drawn questions within the selected scene, including on replay and quiz retry.
- Preview this scene starts and replays on the scene's designated start slide when one is set.
- With the Sync to narration window open, Delete and the other editor shortcuts no longer change objects behind it.
- With the Transcribe window, the model download prompt, or the remove-model confirmation open, Delete and the other editor shortcuts no longer change objects behind them; and a transcription that finishes after its clip was deleted no longer saves a transcript sidecar for the deleted clip.
- Typing a name that starts with C into a Timeline object rename during playback now puts the C in the name instead of adding a cue point at the playhead.
- Pressing C during playback near the end of a short layer now adds the cue at the layer's end, and pressing C on a slide with no length adds no cue and shows no error.
- Dragging a numbered ruler cue badge or a video cue marker from near its edge now moves the cue by exactly how far the pointer travels, with no jump at the start of the drag.
- The vertical snap guide now shows only when a dragged object or cue actually lands on the cue or word it snapped to, not when the slide edge stopped it short.
- Numbered cue badges at the very start and end of the ruler now sit fully inside the ruler with their numbers readable, and still respond to clicks and drags where they are drawn.
- Right-clicking a transcript word no longer moves a locked object: Start here, End here and Start this bullet here are disabled for locked objects with a reason, Sync to narration shows locked rows unchecked and leaves them out on Apply, and the sync command itself skips locked objects.
- Sync to narration now moves a group's emphasis animation with the group, so it plays at the right time after the group is retimed.
- Captions from transcript now shortens or omits captions at the 100-hour limit and shows a note in the editor.
- In Question Form View, very long feedback text now scrolls inside its field instead of stretching the form thousands of pixels tall.
- Feedback text longer than 4096 bytes now shows a note in Question Form View and saves within the limit instead of being refused and lost.
- At the minimum 1024×600 window (and narrower), the Question Form View columns now shrink or stack instead of clipping off the right edge.
- Paragraph commands such as Bullets, Numbering and alignment now include an empty paragraph at the end of the selection.
- Pressing Escape to cancel an IME candidate in a new text box no longer saves the unfinished composition as the box's text.
- A new text box left blank is now discarded even when it only received paragraph formatting such as an empty bullet, and its formatting steps go away with it.
- A new blank text box open while another command runs (such as New Slide) is now discarded instead of being left behind on the old slide.
- Renaming a slide or scene in the Course Map now ends when the rename field scrolls out of view, so Escape, F2 and the arrow keys work again.
- Pasted line breaks in a Course Map slide title become spaces.
- Picture Styles' Frame colour, Accent colour and Thickness are now enabled when any selected picture has a frame, not only the first selected one.
- Cancelling or closing the Publish dialog now discards an edited course title even after pressing Enter. The title is saved only when you publish.
- The Publish dialog's Title field now turns pasted line breaks and tabs into spaces and removes other control characters, and a title made only of such characters is refused as empty.
- A course title longer than 4096 bytes now shows an error beside the Title field in the Publish dialog and disables Publish until the title is shortened.

## 0.17.0

### Added
- Word-timed narration, offline on desktop: download a transcription model once (Whisper Tiny through Large v3 Turbo, Parakeet TDT 0.6B v2, Cohere Transcribe 2 and Nano, plus the wav2vec2 word-timing helper) and transcribe a clip to a word-timed transcript saved beside it. The Timeline shows a word strip under transcribed clips with snapping; right-clicking a word starts or ends objects, bullets and cues there; Sync to narration matches slide text to the spoken words; and Captions from transcript fills the Captions Editor. Kokoro narration now keeps its own exact word times, attaching them automatically when the audio is added to a slide.

### Fixes
- Dragging a picture's crop handles now shows a live `W × H` size pill that updates as you drag and disappears when you let go; and the Publish dialog's course title is now editable there (it saves on Enter, on leaving the field, or when you publish, in one undo step, and an empty title is refused with a message instead of publishing).
- While the Timeline is playing, pressing C now adds a cue point at the playhead even when the Timeline panel is not focused (it still does nothing while you are typing in a text field); ruler cues now show sequential numbers, and dragging onto a cue point or a transcript word shows a vertical snap guide across the tracks until you hold Shift or let go.
- Placing a sound or video longer than a slide layer now lengthens that layer to fit it in the same undo step, leaving the base slide's length unchanged; and a new text box left blank when you click away (or press Escape) is discarded with no undo step.
- In Course Map, double-clicking a slide's title now renames it in place (as does pressing F2 with the slide selected) without leaving the map, while double-clicking the thumbnail still opens the slide; the Preview menu also gains **Preview this scene**, which previews only the current slide's scene.
- Picture Styles, Brightness, Contrast, Recolour, Picture Shape, Picture Border, Picture Effects and Zoom Picture now work on every selected picture at once when two or more pictures are selected, in one undo step; Crop and Reset Picture still act on one picture at a time.
- Selected text stays selected when you open the font list or another ribbon or panel control, so font, weight, colour, highlight, case, spacing, bullets and numbering change only the selected text or lines, in one undo step (#56). Thanks to nexariusol.
- In the question form view, choice, feedback, alt text and answer fields use the available width, and **Add ▾** and other buttons no longer wrap (#57). Thanks to nexariusol.
- Fonts such as Aptos Display and Aptos Narrow now appear under their own names, with all their weights, in every font list, Theme Fonts and published courses, next to plain Aptos (#58). Thanks to nexariusol.
- Font boxes in the ribbon, the Format and Text panels and Theme Fonts show the weight with the name, such as Inter SemiBold. Long names are shortened, with the full name on hover (#59). Thanks to nexariusol.
- The thought balloon caption shape keeps its trailing circles round instead of cutting off the smallest one at the bottom (#60). Thanks to nexariusol.

## 0.16.0

### Features
- **Run JavaScript** triggers now work in the desktop player too. Scripts run in a separate sandbox with time and memory limits and can use `CourseCraft.getVar`, `CourseCraft.setVar` and `CourseCraft.jump`, but not browser features such as `window` or `document`.
- Answer rows now use the course theme to show hover, keyboard focus, presses, selections and locked answers across question types. Dots, checkmarks and bars distinguish selections without relying on colour alone (#55). Thanks to nexariusol.
- New questions show feedback in an editable dialog with a themed panel, icon, heading, wrapped message and Continue or Try again button. Use Apply to Existing Questions to update older feedback, including feedback by choice (#55). Thanks to nexariusol.
- Remove an unused placeholder from one slide and bring it back with Restore placeholders or Reset slide (#55). Thanks to nexariusol.
- Questions can use the layout’s title and content boxes for the prompt and answers. Slide names can follow the prompt, and screen readers announce a matching title once (#55). Thanks to nexariusol.
- Right-click context menus now include **Save as Picture** (`1×`, `2×`, or `4×` PNG for objects, groups, or whole slides), **Replace with Picture…** on shapes, icons and text boxes, **Insert Picture…** at the right-clicked canvas point, **Edit Text**, **Change Shape**, and **Set as Default Shape** / **Reset Default Shape** for newly drawn shapes; `Shift+F10` opens the canvas or slide list context menu by keyboard. Thanks to Noe and yudark.
- Use the work area around the slide to park drafts and spare objects: off-slide objects draw and edit on the canvas but stay hidden from learners, Preview, thumbnails, print and video export. **View › Show objects off the slide** hides them for a clean view and stays on by default. Validation and the Accessibility check list objects that cannot be reached onto the slide once per slide, with a jump to each; these are notes and never block publishing. Thanks to Noe and yudark.
- Set each bullet's entrance time in the Animate inspector or expand the object on the Timeline to drag its starts, nudge them with arrow keys or align them to cues. Reset to even spacing restores automatic timing. Preview and video export follow the same timings, and text edits keep the timing of retained paragraphs (#50). Thanks to nexariusol.
- Set marker card width and position in the Format inspector, preview the card on the canvas, and edit multiple markers together (#53). Thanks to nexariusol.
- Choose separate heading and body font weights in CourseCraft theme settings. Published courses include those weights (#51). Thanks to nexariusol.
- Expand a font family in the CourseCraft font picker or search for a face such as Montserrat ExtraBold. Picking a weight changes the font and weight together in one undo step (#51). Thanks to nexariusol.
- Themes have named colours for secondary text and backgrounds, six accents, links, and visited links. Changing a colour can recolour matching objects in one step. The contrast check includes the new colours, and opened links can change colour for the learner's current session (#52). Thanks to nexariusol.
- Editing the title box on a slide automatically updates the slide's title in Course Map, the slide list, Slide Properties and the player menu in one undo step, while hand-typed slide names stay untouched and **Use the title on the slide** in Slide Properties lets you switch syncing on or off (#54). Thanks to nexariusol.

### Fixes
- Lottie animations now clip to exact mask shapes (including `Add`, `Subtract`, `Intersect`, `None`, `inverted`, mask `opacity`, and animated paths), support Alpha / Inverted Alpha track mattes, and draw embedded `data:` URI raster images under decode limits while refusing external image paths and URLs with a warning.
- SVG pictures now keep their own fonts instead of always drawing text in bundled Inter: embedded `@font-face` `data:` fonts, course fonts, and installed system fonts are resolved in order, and publishing embeds used SVG fonts (with missing-font and licence warnings) so learners see the same picture.
- Published web objects (`<iframe>` and disk-mode video cards/thumbnails) and inline HTML `<video>` elements now follow object rotation, flips, scale/rotation animations, rotated groups, lightbox, zoom, and letterboxing, with overlay and slide/scroll-panel cut-outs computed in local transformed space while keeping `"Open PDF"` links, DOM captions, and per-video controls upright.
- Timeline-started motion paths, delayed question timing/entrances, and watched clock built-in triggers now wake on time even on slides without a seek bar, and reduced motion no longer spins on suppressed emphasis animations.
- Player controls, popups, tooltips, notices, captions, close buttons, and focus rings stay visible and clickable above web videos and web objects.
- Slide objects, layers, markers, question rows, drag items, and dialog or feedback cards drawn in front of web videos and web objects now appear and receive clicks above them with a still frame underneath.
- Missing desktop or preview videos with cue points now end right away instead of hanging on a simulated clock, and undecodable fallback videos end at their trim end or known duration; retrying a failed or blocked trimmed or seeked clip restores its start or seeked position; and switching from audio or video to a Lottie object with the same id stops the previous slide's sound.
- A late media end can no longer finish a new clip or close the course after a slide change. Opening a lightbox with a matching media id also preserves the original clip’s position.
- Published courses keep audio, narration and video at the selected playback speed when learners change slides or reload media.
- Question prompts now use the theme's heading font and weight, question choices, inputs, and buttons use the theme's body font and weight (and publish embeds them even when only a question uses them), long prompts wrap and measure with the real font so choices never overlap them, and clicking Submit with nothing chosen shows a visible `answerRequired` notice near Submit without covering choices or costing an attempt (#55). Thanks to nexariusol.
- Large circles and curved shapes stay smooth across sizes and zoom levels. Thanks to Noe and yudark.
- Slide and layer cue edits keep the editor timeline and its audio playing. Press C at successive playhead positions to add several cues in one pass (#49). Thanks to nexariusol.
- CourseCraft recognizes distinct installed font weights such as Thin and ExtraLight when their files share an unusual weight value. Import and publishing use the resolved weight too (#51). Thanks to nexariusol.
- Rotated pictures now have smooth edges instead of jagged ones, on the canvas, in Preview and in published courses (#48). Thanks to nexariusol.

## 0.15.1

A fix release. Every bug from a deliberate attempt to break 0.15.0 (2 high, 22 medium, 16 low) is fixed, each with a regression test, plus two reported issues. Built in one milestone (M98).

### Fixes
- **Slide size:** typing a width or height in Design › Slide size keeps the number you type; with the aspect ratio locked, the other side follows once you press Enter or leave the field. Before, each keystroke was clamped, so typing 1920 ended at 7680 (#47). Thanks to nexariusol.
- **Slide masters:** changing the font, size, colour or style of an empty text box now sticks, so title and text placeholders on slide master layouts can be restyled (#46). Thanks to nexariusol.
- **Click outside:**
  - Closing a dialog layer or `prevent_base_clicks` layer no longer fires `click_outside` on base-layer objects underneath.
  - Clicking checkboxes, sliders, dials, radio groups, sequence/matching/word-bank controls now counts as clicking outside other objects on the slide.
  - Clicking one member of an interactive group no longer fires `click_outside` on sibling members of the same group.
- **Hover restore:**
  - Nested or overlapping hover-restore triggers targeting the same object now restore all the way back to its original pre-hover state.
  - Pending hover restores still run if the hovered object becomes disabled, blocked, or covered by a zoom, video window, or dialog modal (including under keyboard focus).
- **Double-click:**
  - A double-click no longer leaks onto the destination slide when its first click action jumps to another slide, changes lightbox, or exits.
  - Clicking a marker, text link, input, or question control breaks any in-progress double-click pair, and the 500 ms window is measured without whole-millisecond rounding.
- **Layer copy and paste:**
  - Duplicating or pasting a layer keeps external drag-and-drop targets (flagging missing targets on cross-slide paste) while remapping internal references, and validation reports a warning when a course file contains a connector glued to a missing object.
  - Pasting a layer still rejects invalid payloads (such as unsafe URLs, oversized scripts, or bad colours) even if the course already has validation errors, and only genuine missing slide-local references count toward `missing_triggers`.
  - Pasting a layer onto a different slide clears `hidden_base_objects` so base-slide objects on the target slide are not hidden by accident, and same-slide paste deduplicates the list; validation also enforces the 500-entry and 4096-byte caps.
- **Hidden base objects and layer settings:**
  - Drag-and-drop questions no longer accept drops onto base-slide targets hidden by a visible layer, and keyboard drag cycling skips hidden targets.
  - `Player::base_object_hidden` now returns `true` only for actual base-slide objects rather than layer objects or unknown IDs.
  - Multi-layer Layer Settings now reports "Pause the base timeline" and "Block clicks on the base layer" as mixed when a Dialog layer and a Standard layer are selected together.
- **Triggers panel:**
  - The inline state picker for `ChangeState` and `StateIs` now lists only states defined on the target object (plus `normal` and `hidden`), and switching objects resets an undefined state to `normal`.
  - Double-click and Click outside triggers now have an inline-editable object token in the Triggers list.
  - Multi-select Move Up and Move Down now reorder relative to visible neighbours in filtered and Group-by-event views.
  - Pasting triggers onto selected objects skips targets that do not fit the event (such as non-draggable shapes for `DroppedOn` or non-markers for `MarkerOpened`/`MarkerClosed`), and course validation warns on unfit event targets.
  - Single-trigger validation makes pasting triggers onto many selected objects linear instead of quadratic.
  - `Ctrl+V` now pastes copied triggers while editing in Master View.
- **Editor and properties:**
  - Resizing an object below 1 px and back no longer inflates its state frames.
  - `Ctrl+T` and `Ctrl+J` are now blocked while Find, Check Spelling, History, Validation, Error History, or Interaction Gallery windows are open, and `Ctrl+Shift+T`/`Ctrl+Shift+J` (or Alt variants) no longer trigger `Ctrl+T`/`Ctrl+J`.
  - Typing a valid hex colour into a Colour or Outline field and clicking another object on the canvas now commits the colour change.
  - Typing a hex colour into an empty shape's text Colour field now updates its default text colour, and `Ctrl+T` in Edit-State Mode starts typing in the newly added extra text.
- **Desktop window:**
  - Window placement now saves physical pixel coordinates so reopening across mixed-DPI monitors restores on the same display regardless of monitor order.
  - Zoomed/maximized window state on macOS is now read directly from the OS window so zoomed and unzoomed transitions save and restore accurately.
- **Runtime and focus:**
  - Freeform drag-and-drop now hit-tests targets using their visible state-scaled bounds, clamps state-scaled draggables inside the slide, and snaps to the target's resting centre after `drag_over` clears.
  - Learner-paused ticks with an open dialog layer no longer advance `TimeSpentMs` or start held base-layer autostart timers.
  - Jumping from a lightbox to its own base slide now resets keyboard focus to the first item instead of restoring the pre-lightbox focus target.
- **Validation:**
  - Slide masters now run draggable-object validation so self-targeting or missing drop targets on a master produce the expected diagnostics.
  - Look-alike state-name warnings are now suppressed only by enabled `change_state` triggers on the same slide, its layers, or its master (including question-bank slides), while invisible-only state names always warn.

## 0.15.0

A release about triggers and layers, plus a large round of fixes. Copying, reordering and editing triggers is quicker, layers can move between slides, and every bug from a deliberate attempt to break 0.14.0 is fixed. Built in two milestones (M94 and M95) from the beginner-tutorial gaps, plus the fixes.

**Triggers**
- **Select several triggers** in the Triggers panel (click, Shift+click, Ctrl/Cmd+click, arrow keys), copy them together, or delete them with Delete in one undo step.
- **Reorder triggers** by dragging one or several within the same slide, layer or master, or with Move Up / Move Down.
- **Edit in place:** click a trigger's object, state, layer, slide, variable or value right in the Triggers list to change it without opening the Trigger Editor.
- **Group by event:** view the Triggers list grouped by event (view only, remembered for the session).
- **Paste triggers onto selected objects:** with objects selected on the canvas, pasting triggers (Ctrl+V) gives each object its own copy, pointed at that object, in one undo step.
- **Restore when the mouse leaves:** "User hovers over" state-change triggers can return objects to their earlier state when the pointer (or keyboard focus) leaves, unless something else changed them meanwhile.
- **New events:** double-click an object, and click outside an object (including clicking a dialog's dimmed backdrop). A double-click-only object gets a keyboard-accessibility warning.

**Layers**
- **Copy and paste layers** between slides. Trigger Problems flags references to objects that aren't on the new slide.
- **Change several layers at once:** select them to edit the Layer settings they share in one undo step.
- **Hide base-slide objects while a layer shows:** toggle it per object in the Timeline while editing the layer. It shows live on the canvas, in Preview and in the web player.

**Editor**
- **Insert shortcuts:** **Ctrl+T** (**Cmd+T** on macOS) inserts a text box at the pointer and starts typing; **Ctrl+J** (**Cmd+J**) inserts a picture. No existing shortcut changed.
- CourseCraft opens with the window size and position it had when you closed it, or maximized (#44).
- The States panel disables its add buttons at 32 states, and a failed add keeps you in Edit-State Mode with the reason in the status bar.
- On desktop, **Add states from pictures…** reads only as many files as there are free state slots and says how many it skipped.

**Fixes**
- **States:**
  - Hover and other states stay with their object when you move, resize, duplicate or paste it, or change the slide size.
  - Editing a state's text on the canvas places and wraps the text box at that state's own position and size.
  - Hover effects that move or shrink an object no longer flicker.
- **Dialogs:**
  - A dialog opened while the learner has paused the course runs its own timeline (timed objects and automatic closing work); the slide stays paused.
  - Dragging inside a dialog no longer highlights or drops onto targets behind it.
  - Keyboard focus stays inside an open dialog even when a notice is showing.
  - Closing a dialog returns focus to the right place after a lightbox, and after a dialog opened by a timer.
  - Opening a dialog closes marker labels behind it, so the first Esc closes the dialog.
- **Drag and drop:**
  - A refused drop clears the target's Drag over highlight.
  - A target that grows in Drag over accepts drops across the larger area.
  - Snap to centre stays centred when the drop state changes the item's size or position.
  - Dragging an object with a hover or pressed position no longer shifts it on each drop.
  - A draggable ignores itself in its own list of targets, and validation warns about it.
- **Sliders:** a large handle stays inside the slider and no longer takes clicks from nearby objects. Pressing the handle no longer makes the value jump; clicking the track sets the value where you click.
- **Buttons:** a label that wraps onto several lines is centred line by line again (#45).
- **Colours:** you can type or paste a hex code into a shape's text Colour field and a text box's Outline field again (#43).
- **Opening courses:**
  - Oversized state frames and slider handle sizes stop at their limits instead of resetting, and validation says so.
  - Courses open when some layer settings are written as null.
  - Validation warns about state names that look like an automatic state (such as `DRAG_OVER`) but won't react, and about control characters in state names.
- Joining a button set through an object update adds the Selected state, as the States panel does.
- An unnamed dialog's screen-reader name can be translated with the course's player text.

Thanks to nexariusol for the reports (#43, #44, #45) and the tutorial feedback behind this release.

## 0.14.0

A release about object states, groups and dialogs. Buttons now come with their states ready to go, editing a state is easier, and a slide layer can open as a real dialog. Built in three milestones (M93, M96 and M97). Most of it came from following beginner tutorials step by step and fixing what got in the way.

**States**
- **Buttons start ready.** A new button already has Hover, Down, Visited and Disabled states in your theme's colours, added in one undo step.
  - Joining a button set adds a Selected state to any member that lacks one.
- **Editing a state is simpler.**
  - One **Edit state** / **Done** button at the top of the States panel.
  - Edit state works on Normal too.
  - While you edit, click another state card or add a new state to switch to it straight away.
  - A **Dim other objects** switch in the editing banner (on by default). The eyedropper always picks the real, undimmed colours.
- **A state can move and resize its object.** Drag or resize it on the canvas, nudge it with the arrow keys, or type values in the Size and Position panel. **Reset size and position** is in each state's `⋯` menu.
- **Hover a state card** to preview that state on the slide, without selecting anything or adding to undo.
- **Add states from pictures:** on a picture, pick several picture files and each becomes a state in one step. A file named like a built-in state (for example `hover.png`) becomes that state.
- **Drag over**, a new automatic state for drop targets, shows while something is dragged over them, with the mouse or the keyboard. Add it with the **+ Drag over** chip.
- Automatic states (Hover, Down, Visited, Selected, Disabled, Drop correct, Drop incorrect, Drag over) carry an **Auto** badge. Renaming one asks first, because a custom name stops it from switching on by itself.
- Thanks to nexariusol.

**Groups**
- **Regroup** (Arrange › Regroup, or right-click) puts ungrouped objects back into their group in one step, even if you select only one of them.

**Dialog layers**
- Any slide layer can open as a **dialog**: in Layer settings, choose **Show as › Dialog**, with an optional title and description.
  - The rest of the slide dims and can't be clicked, the player's buttons pause, and the slide's timeline waits.
  - Keyboard focus stays inside the dialog, and Esc closes it.
  - In the web player, screen readers announce it as a dialog with its title and description.
  - While you edit a dialog layer, the canvas outside it is dimmed.

**Sliders**
- **Handle size:** set the size of a slider's handle (8–96 px, default 20 px). A bigger handle is easier to grab on touch screens; the track and stops keep their layout.

**Fixes**
- Changing a state's wording keeps its formatting (bold, italic, underline, colour, font and size), including in older courses.

**Size:** the web player is about the same size as in 0.13.0 (10.68 MiB). Editor speed tests are unchanged.

## 0.13.0

A feature release that fills the everyday gaps left in the editor. You can now draw clickable hotspots anywhere on a slide. Audio and video can fade in and out, and audio can loop. Every settings panel works, nothing in them is greyed out any more, and text has new formatting options. Built in two milestones (M91 and M92).

**New on the slide**
- **Hotspots:** draw an invisible clickable area anywhere, as a rectangle, an oval or a freeform shape (Insert › Interactive › Hotspot), and give it triggers like a button.
  - Clicks only count inside the real shape.
  - Learners see it only as a focus ring when they reach it with the keyboard.
  - Screen readers read its name.
- **Player controls on a video:** choose None, On hover or Always.
  - The bar has play/pause, a seek bar with elapsed and total time, and mute.
  - It works in the preview, the desktop player and the web player, and it can be used with the keyboard and screen readers.

**Audio and video**
- **Fades and loop:** fade in and fade out on audio and video, and Loop on audio. They sound the same in the preview, the desktop player and the web player.
- **Volume buttons on the ribbon** (Video Tools › Volume, Audio Tools › Audio Volume). Click to mute or unmute; the menu has 0–100% and a shortcut to the Media panel.

**Settings panels**
- **Media:** Picture, Video and Audio in one panel.
  - Picture has scale, reset size, crop and, new, **compression per picture**.
  - Video and Audio have volume, fades, loop, trim, autoplay, captions and compression.
- **Table:** style, banded rows, and new **Total row, First column, Last column and Banded columns** in every table style.
  - Also row and column sizes, cell margins, merge and split, and borders.
  - PowerPoint import keeps all of these.
- **Accessibility:** alt text, accessible name, decorative, focus order, and a live WCAG AA contrast check.
- **Slide Properties, Theme, and Course and Player** as dockable panels. Also Shape Style for buttons and pictures, and quick ↘ launchers for Triggers, Variables, Question and States.

**Text**
- All caps and Small caps. The text itself is unchanged, so Find, translation and screen readers still see it as typed.
- Six underline styles with an optional underline colour.
- Tab stops (left, centre, right, decimal), and the Tab key types a tab.
- One to three columns.
- PowerPoint import keeps all of these.

**Motion paths that don't drift**
- A motion path started again no longer creeps further each time. This happened mid-trip or after it ended, for example on every hover.
  - A path now always starts from its own starting spot, and stays where it ends.
  - The new **Start over** option replays the whole path each time instead.
  - Thanks to yudark.
- New trigger action **Move back to start**: glides an object back to where it started, with a duration and easing you can set.
  - For example, "hover ends → Move back to start".

**Fixes**
- Scrolling the slide list is smooth again. The scroll bar no longer changes size, the list no longer jumps, and a trackpad scroll to the end no longer bounces back.

**Smaller things**
- The Variables table fits narrow panels. Long names are cut short and shown in full on hover. When the panel gets narrow, the row actions move into a "⋯" menu.

**Size:** the web player is about 1% bigger than in 0.12.2 (10.69 MiB). Editor speed tests are unchanged.

## 0.12.2

A fix release: user feedback on captions and a hidden AI panel button, a check of every dialog and panel on laptop-size screens (1280×720, 1366×768, 1536×864), and GitHub issues #37–#39.

**Editor**
- Pictures, audio, video and animations you insert or drop go straight onto the slide, selected, instead of waiting for a click to place them: in the middle of the slide, or where you drop the file (#39). Thanks to apomultimedia70.
- Fixes: the AI panel's Send button could sit below the panel's edge in a short window, out of reach; the message box and Send now always stay at the bottom of the panel and the chat history takes the space left. Thanks to BlueRain.
- Fixes: the canvas zoom control (Fit, zoom in and out) was drawn on top of dialogs such as Check course; it now stays under every window.
- Fixes: in a narrow Variables panel the Actions column (copy reference, delete) sat past the edge; the table now scrolls sideways.
- Scroll bars show a faint handle while idle, so a panel or dialog with more below the fold (the Publish dialog, the Animate tab, the File menu) shows that it scrolls.
- Captions are smaller by default: 3.8 % of the slide height instead of 5 %, the size the old default showed as Small. Courses that set their own caption size keep it, and learners can still pick Small, Large or Extra Large. Thanks to Yudark.
- Fixes: a text placeholder's "Click to add title" or "Click to add text" prompt sits where the text you type will go, following the placeholder's alignment and padding, instead of always in the middle of the box (#37). Thanks to nexariusol.
- Fixes: text in some fonts, such as the "Lato Web" build of Lato, no longer sits high in its box or spills over the top of a shape. These fonts carry a second set of line measurements with a large line gap; text now sits where PowerPoint on Windows puts it (#38). Thanks to nexariusol.
- Fixes: slide pictures made without the editor window (the command line's `render`, thumbnails in exports) draw "Open Sans" with the course's own Open Sans faces, as the editor does since 0.12.1.

## 0.12.1

A fix release: five issues reported on GitHub, all by nexariusol (thank you for such careful testing), and 41 bugs found by a bug hunt on states, layers, gradients, text, groups, quizzes and course files.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing. On a Windows PC with an Arm processor, use `-windows-arm64-setup.exe` or `-windows-arm64-portable.zip` instead: they run natively.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

**Editor**
- Fixes: text in a shape set to Middle or Bottom stays where it belongs while you type in it, instead of jumping to the top of the shape until you finish (#32). With a custom state showing in the States panel, double-clicking the object edits that state's text and leaves Normal as it was (#33). Typing a state's text in the States panel keeps its font, size and style (#33). Thanks to nexariusol.
- Fixes: clicking a placeholder such as "Click to add title" on a new slide no longer fills it with the slide's name or blanks it: it starts typing in an empty box, and clicking away without typing puts the prompt back (#34). Thanks to nexariusol.
- Fixes: trying one installed font after another no longer fills the course's font list and stops with "a course may register at most 40 font faces". Picking an installed font first removes other installed fonts no text uses (they stay on your computer, so picking one again brings it back); fonts you added from a file, and fonts used anywhere in the course (headings, named text styles, question banks, states), are kept. A course can now hold 100 font faces instead of 40. Picking the installed Open Sans now draws text in Open Sans: the name was also CourseCraft's old default and was always drawn with Inter, and now it means the real font whenever the course holds Open Sans faces, in text boxes and shapes alike, and the font list shows Open Sans as chosen (#35, #36). Thanks to nexariusol.
- Fixes from a bug hunt on states, layers, gradients and text:
  - **States:** typing a state's text in the States panel or the Format panel and clicking away keeps its font, size and style, and so does retyping a button's label in a state. A new state no longer hides the object's gradient, picture fill or later changes to Normal's fill. Choosing a solid fill for a state replaces its gradient. Line spacing, bullets and indents set while editing a state stay.
  - **Gradients:** you can type a colour into a gradient stop's hex box. A shape with a gradient and a transparent solid colour shows its gradient controls. Use theme appears for a slide with a gradient background. Closed freeform shapes take gradients. Sharp colour steps at the very edge of a gradient no longer bleed into the shape.
  - **Text editing:** bold or another format you switch on while typing survives a ribbon format button and clicking away, even when the words end up the same. Pasting more than about 4,000 characters keeps the editor open with a message instead of throwing the edit away.
  - **Locking:** the "Lock position and size" box in Size & Position is now called Lock, since it locks more than position and size. The ribbon's Delete leaves a locked object alone, like the Delete key. Size & Position doesn't move, resize, rotate or flip a locked object, and a locked object can't be text-edited until it's unlocked. Resizing a tall object with Lock aspect ratio shrinks both sides to fit instead of silently doing nothing.
  - **Groups:** cutting and pasting an interactive group keeps it interactive, with its triggers. Duplicating or pasting one member of a group gives a plain object instead of a group of one. Deleting a whole interactive group works when its starting state is on one member. Deleting the text a question uses as its prompt or answer box clears the link.

**Player**
- Fixes: disabled objects no longer react to hover, and a layer that blocks clicks on the base layer blocks hover too. Showing a layer again with Resume picks its playing media back up. A layer with a zero-length timeline set to hide when the timeline ends now hides. A wrong answer on a graded question worth 0 points no longer scores 100% and passes; such a quiz is scored by the share of questions answered correctly. Retry Quiz clears the previous answer from fill-in-the-blank boxes.

**Course files**
- Checks: font sizes must be between 1 and 400, text insets must not be negative, objects need a size above 0 (lines may be 0 in one direction), positions stay within ±100,000 px, and shape text and text variables are limited to 32 KiB (about 4,000 characters when typed in the editor). Layer and state names can't be empty, and a state can't be named a variant of Normal or Hidden. Timing and cue points stay within the longest timeline. Older files load as before: an empty layer name becomes "Layer N" and a visual object with no width or height gets 1 px, so the stricter checks don't stop old courses from playing. An empty scene is reported as a warning.

## 0.12.0

Faster and finished: MP4 export about 2.6 times faster, intersection triggers that no longer slow a busy slide, a web player that streams its video and audio instead of downloading them first, and a lighter editor while Preview is open. The everyday controls left over from earlier milestones are in: a full Trigger dialog, one Insert Slide dialog for slides and questions, redesigned Publish and Player Properties dialogs, tooltips on every ribbon control, a complete status bar, more right-click menus, collapsible panels and a Quick Access Toolbar you can customise. Property fields now update the slide live while you drag them, and slide masters and layouts carry their changes to the slides that use them. Videos, sounds and pictures up to 512 MiB import, `.mov` and `.m4v` included.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing. On a Windows PC with an Arm processor, use `-windows-arm64-setup.exe` or `-windows-arm64-portable.zip` instead: they run natively.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

**Editor and player**
- Speed: MP4 export reuses the open video decoder and one renderer for the whole export and skips converting frames it never shows (a video slide exports in 362 ms instead of 941 ms in our benchmark). Intersection triggers check only the object pairs a trigger watches (50 objects: 3 ms instead of 4.3 s per benchmark run). The web player streams video and audio from their files instead of downloading them whole first, stops redrawing 60 times a second while it downloads, wakes only when a caption, video frame or animation changes, and preloads `course.json`; the player file is optimised with `wasm-opt`. The editor no longer draws itself behind an open Preview (a frame takes 0.09 ms instead of 0.59 ms), spinners redraw at about 12 frames a second, checking the course after an edit looks only at the changed slide (edits on a 200-slide course are about a third faster), saving copies media less, and the offline voice model stays loaded for five minutes between uses. `cargo xtask bench` runs the four benchmarks; numbers are in `docs/performance.md`.
- Live drag values: dragging a number field (font size, spacing, position, size, rotation, opacity, outline, shadow, glow, reflection, 3-D, picture adjustments, table borders, input settings and the rest) updates the slide while you drag, is one undo step on release, and Escape puts the old value back. Thanks to Aurelie.
- Trigger dialog: a full form with a live sentence describing the trigger, Action, Target, When, Object and Conditions sections and a timeline target picker.
- Insert Slide dialog: one dialog for layouts, templates, interactions, graded, survey and custom questions, Results and Certificate slides, with type and "In use" filters, search, sort and a preview; pick several to insert them in one undo step.
- Publish and Player Properties: the Publish dialog lists Web, Video, Word, PDF and LMS on the left with their settings on the right, and can publish the entire course, one scene or one slide. Player Properties is its own dialog with seven tabs (Features, Menu, Resources, Glossary, Colours and effects, Text labels, Other) and a live preview of the player.
- Shell: every ribbon control has a tooltip with its name, shortcut and one sentence of help. The status bar shows Slide n of m, the slide size, the theme and the zoom (click to reset, with a slider and Fit), and has Preview slide (`F12`) and Preview course (`Shift+F12`) buttons. Thanks to Aurelie. Right-click menus gain Paste Special, Replace and Export Picture, Show in Media Library, Move to Scene and Preview, and slides can be renamed on the Course Map. The bottom panel and the side panels collapse to a slim bar and stay that way next time. Right-click a ribbon control to pin it to the Quick Access Toolbar; Customize ▾ resets it.
- Masters and layouts: editing a placeholder on a slide master or layout (position, size, text or picture formatting) now updates the slides that use it, when you return to Normal view and when you apply the layout again, keeping each slide's own content and changes. Placeholder prompts such as "Click to add title" draw at the placeholder's text size in a muted colour, inside its box. New courses start with a master and nine standard layouts, and Apply Layout offers Add standard layouts for masters without any (`master.add_standard_layouts`). Thanks to Prism.
- Captions: the player bar now has the `Aa` (caption text size) button before `CC`, in focus order too, with their own tooltips and names; opening the `Aa` menu on a video slide no longer hides the video or blacks out the slide; published video captions sit in a box that fits the text (up to 80% of the video width, as in Preview) instead of a dark band across the video. Thanks to yudark.
- Media: videos, sounds and pictures up to 512 MiB import (the limit was 200 MiB). A project could hold bigger files, but published eLearning should stay small. Insert › Video, the media library and drag and drop also take `.mov` and `.m4v` videos; they are stored as `.mp4` so the published course and Preview play them. The video inside must still be H.264, HEVC, VP9 or AV1; for the widest browser support use H.264.
- Fixes: the Slide size dialog no longer shrinks from the bottom up and cuts off its controls (the Import report dialog had the same fault). Thanks to Aurelie.

## 0.11.0

Slide layouts inside masters, PowerPoint masters and layouts on import, reflection, soft edges and 3-D effects, button borders and selection groups, and captions you can read: a course-wide caption style plus a size menu in the player. Also File › Close, a scene picker and slide-flow arrows in the Scenes panel, and a round of reliability fixes from an outside review: learner tracking that never turns off silently, media that fails to load no longer counts as finished, autosave that keeps the text you are typing, safer settings and imports, and tighter limits on what automation can write.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing. On a Windows PC with an Arm processor, use `-windows-arm64-setup.exe` or `-windows-arm64-portable.zip` instead: they run natively.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

**Editor and player**
- M89 review fixes: a damaged `prefs.json` is rewritten at once with the settings that still read (API keys included) and automation off, so quitting without changing a setting no longer loses them; the progress document written when a tab is hidden now counts, so the final save is not refused by an LRS; a SCORM LMS that refuses `Initialize` shows the "not being recorded" notice; a failed media prompt goes away when the media is paused and a media retry that cannot be scheduled ends as Retry instead of hanging; deleting unused masters, a question bank or a template no longer lets their ids be reused; cancelling typed text no longer leaves it in the autosave, and an autosave while typing no longer opens a document tab; a project given by a bare file name keeps its folder as an automation write root; the "reload to record" notice and the loading-failure screen now show up without a click.
- Security and limits: in the running app, the automation channel (`file.save`, `render.slide`) can write only into the open project's folder, CourseCraft's settings folder and the temporary folder; the app's current working folder is no longer allowed. Claude Code and Codex chat requests start with the author's MCP servers switched off (`--strict-mcp-config` with an empty config; `--ignore-user-config` for Codex), and fall back to the plain command if an installed agent does not know the flag. The player stops a runaway trigger loop after 4096 actions per input, not only after 1024 events (a slide with many triggers on one event could run tens of thousands), and Check Course warns about `variable_changes` triggers that keep each other running. The local preview server refuses any request whose `Host` is not `127.0.0.1:<port>` or `localhost:<port>`. The LRS warning in the Publish dialog now asks for a scoped, write-only key. The Windows `control.json` access list is documented (it inherits the settings folder's).
- Author data safety: deleting a slide, scene, object or layer now removes every trigger and link that names it even when the course already had an unrelated error (it used to leave them behind, found by matching validation message text; it now walks the triggers). A deleted slide's or scene's id is remembered in the course (`editor.retired_ids`, omitted when empty) and never handed to a new slide or scene. Autosave now includes text you are still typing and counts it as an unsaved change (it used to save the course without it, and not at all during long typing). A damaged `prefs.json` is no longer silently replaced by defaults: it is kept as `prefs.json.corrupt-<time>`, the settings that still read are kept, automation stays off, and you are told once; the file is created readable by you only from the start. `coursecraft-cli import-scorm`, `import-story` write through the same atomic writers as every other command and treat `.CCRAFT` like `.ccraft`. Saved versions made in the same second are ordered by number, not text, so the newest is really kept (version 10 was treated as older than 9).
- Learner tracking reliability: a SCORM 1.2 manifest no longer declares a mastery score when the status mode is Completed/Incomplete or Completed/Failed. Published packages state their standard in the launch page, so a failed `coursecraft-package.json` fetch can no longer silently switch tracking to SCORM 1.2 (the fetch is kept as a fallback, retried once). A package published for an LMS that finds no LMS shows a dismissible "Progress is not being recorded" notice. The session now ends only when the page is really leaving: closing, hiding the tab or the back/forward cache just save progress, and a restored page asks for a reload. In the web player a media file that fails to load shows an error with Retry, blocked autoplay shows a tap-to-play button, and neither counts as the media having ended; fetches are retried with backoff. The web player shows a message and a Reload button instead of a spinner or blank page when loading stalls, a script error happens or the player panics. New player strings: `trackingOff`, `reloadToRecord`, `playerError`, `reloadPage`, `mediaBlocked`, `mediaTapToPlay`, `mediaLoadFailed`, `mediaRetry`.
- Button borders, button states check and selection groups: a button can now have a border. Button Tools › Format › Button Border ▾ sets its colour, weight and dashes (or No Border) for the selected buttons, the Format inspector has the Outline rows (colour, width, dash), and while you edit a button state (hover, down, selected, visited, disabled) the border you pick belongs to that state, so a button can show a different border for each look. The published player, the desktop player and Preview all draw it. All six built-in button states are now checked end to end by tests (fill, border, text, opacity, switching and reset on a slide revisit). Button Tools › Selection Group ▾ and the right-click menu's Selection group make mutually exclusive button groups: Create (type a name), Add to an existing group on the layer, or Remove from group, each one undo step; choosing one member then deselects the others. New commands `button.set_outline` and `object.set_button_set`.
- 3-D effects for pictures, shapes and buttons: Picture Effects ▾ and Shape Effects ▾ have 3-D Rotation (nine presets such as Corner Left and Table Top), Bevel (four profiles) and Depth, and the Format inspector has the exact tilt, turn, perspective, depth, bevel and a Reset 3-D button. The picture or fill is tilted with perspective, with extruded sides and a shaded edge; Reset Picture clears it, Lite performance mode draws it flat, and PowerPoint's 3-D camera, extrusion and bevel on pictures and shapes are imported best effort
- Reflection and soft edges on shapes and buttons: Drawing Tools and Button Tools › Shape Effects ▾ now has Reflection (five presets) and Soft Edges (five widths) next to Shadow and Glow, and the Format inspector's Effects section has the exact values (size, opacity, gap, blur, soft edge width). They feather and mirror the fill, for solid, gradient, pattern and picture fills alike; PowerPoint import keeps `a:reflection` and `a:softEdge` on shapes. New command `object.set_effects`.
- Captions you can read: captions are now sized as a share of the slide as it is shown (5% by default, up from small fixed text), so they grow on a big display. Course settings › Player › Captions sets the font, size, text colour, box colour and opacity, and top or bottom for the whole course. In the player, a new Aa button beside CC opens a menu where learners pick Small, Medium, Large or Extra large and a box of Course default, Solid or None; the choice is kept in the browser for that course and works by keyboard. The same look applies to video and audio captions, in Preview, the desktop player and the web player. Agents use `course.set_player {caption_style}`.
- Close project: File › Close (and Ctrl+W on desktop) asks to save unsaved changes, then returns to the start page with no course open. The Scenes panel gets a scene combo at the top (with two or more scenes): choose a scene to jump to it, or turn the mouse wheel over it to step through the scenes. Slide-flow arrows in the Scenes panel gutter show where jumps and slide links lead inside a scene, with a link icon for another scene or a web address; View › Flow arrows turns them off.
- Slide layouts inside masters: a master can now hold layouts (a master whose own `master` names a top-level parent). A slide using a layout draws the parent master's objects, then the layout's, then its own, takes its background from the slide, else the layout, else the parent, plays objects and triggers from both, and can hide the parent's graphics with the layout's own Hide background graphics flag. Placeholders fill and Reset slide to master work through the layout and then the parent. Agents and scripts use `master.add_layout`, `master.duplicate_layout` and `master.update {hide_master_graphics}`; deleting a master deletes its layouts. The masters panel now lists each master's layouts indented under it, and Slide Master › Insert Layout, Duplicate Layout, Rename, Delete, Preserve and Hide Background Graphics work on layouts. New Slide ▾, the slide right-click menu and Apply Layout ▾ (Home and Course Map) offer every master and its layouts; a new slide on a layout starts with its title filled. Placeholder hints on the canvas now show the layout's and its master's placeholders. PowerPoint import keeps each slide master and used slide layout as a master and a layout instead of copying their shapes onto every slide.
- Layout fixes: duplicating a layout or a slide no longer reuses object ids from its parent master, a layout's placeholder no longer hides a parent object with the same id at play time, filling a placeholder or resetting a slide ignores a parent hidden by its layout, New Slide on a layout works after a slide whose master has a late video cue, the web player keeps a parent master's pictures loaded, the timeline scrub animates parent and layout objects separately, deleting a master used only by question bank slides asks first, the mouse wheel over the scene combo is ignored while a dialog or menu is open, long non-Latin Selection Group names are cut to fit, and PowerPoint import keeps the master's own colours and unique group ids.
- Effects and captions fixes: a tiny 3-D perspective value no longer breaks the drawing, a reflection no longer paints over an extruded side, 3-D on a fitted picture follows the picture and a tilted shape is no longer clipped by its margin, Shape Effect is unavailable while you edit a state, Reset to Master and the Format Painter now carry reflection, soft edges, 3-D and a button's border, a flat 3-D look loads as none, the caption font is embedded when you publish, the Aa caption menu no longer sits under a web video and keeps Left, Right and M from turning slides under it (a screen reader hears the highlighted row), the desktop player remembers a learner's caption choice, caption colour fields reject bad hex, and PowerPoint import keeps a theme-coloured extrusion and caps huge 3-D numbers.

## 0.10.0

Course structure, masters and questions: start sections, reset slide to master, placeholders and hidden background graphics, feedback layouts, swipe navigation, custom mouse cursors, numeric and word bank questions, a question form view with scoring by choice, pictures and media in questions, and converting any slide into a graded question. Also deeper animation and timeline tools, preview device sizes and AI authoring tools, and YouTube and Vimeo embeds playing again. Thanks to yudark for the video embed and object state reports.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing. On a Windows PC with an Arm processor, use `-windows-arm64-setup.exe` or `-windows-arm64-portable.zip` instead: they run natively.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

**Editor and player**
- Media in questions: in the question form, give any answer a picture (**Add picture…** in the new Picture column; multiple choice, multiple response, true/false and likert) that the player draws beside the answer text — or on its own for a picture-only answer — with its alt text read by screen readers together with the answer; **Insert › Media ▾** (Picture, Video) and **Audio ▾** add pictures, videos and audio clips to the question slide at a free spot, and each feedback row has a **Media** cell to add a picture or an audio clip (it plays when the feedback shows) to that layer. All of it is listed in the form with Remove, one undo step each; answer pictures are saved, listed in the media panel and published like any other picture. Agents and scripts use `question.set_choice_picture {slide, choice, src|null, alt}`.
- Question form view: **Form View | Slide View** in the Question panel and Question Tools › Design shows a question slide as one full-canvas form instead of the slide — the question text, a choices grid (Correct, Choice text, Feedback layer when feedback is by choice, Points when scoring is by choice) with add, reorder and remove, a Feedback and branching grid (Correct, Incorrect, Try again; the feedback text, a Go to that jumps after the feedback has finished, and the points) and the Display and Scoring settings. Sequence, matching, fill-in, numeric and word bank show their usual rows; hotspot, drag and drop and freeform say their answers are edited on the slide. Every field is the same edit as in the Question panel and one undo step; the choice of view is kept for the session only.
- Scoring by choice: give each answer its own points, negative ones too (multiple choice, multiple response and true/false). Choosing **By choice** now prices the correct answers for you so the question is not worth 0, and the results slide, course score and LMS use the picked answers' points; a question still worth 0, or whose right answer scores less than another, gets a warning.
- Question Tools › Design: Feedback (By question, By choice, None), Results Slide (insert or go to one), Score (By question, By choice, Partial credit) and Attempts are now wired to the ribbon.
- Convert to Custom Question (Insert › Slide): turn a slide you built from your own objects into a graded question without moving or restyling anything. Choose Pick one or Pick many (tick the text or button objects that are the answers and mark the correct ones), Drag and drop (each drag item and the target it belongs on), Hotspot (a picture on the slide), Text entry (the accepted answers for a text entry on the slide, graded like fill-in — trimmed, its case rule, a blank asks instead of using an attempt — and reported to the LMS as fill-in with the typed text) or Custom (a condition you edit in the Question panel). An object that already asks the question can be kept as the prompt, Correct and Incorrect feedback layers follow your feedback layouts, and the whole conversion is one undo step.
- Feedback layouts: design the Correct, Incorrect and Try Again feedback once for the whole course (Slides, View or Question Tools › Feedback Layouts). New questions copy the layout instead of the built-in default; Reset Layout restores the default (and brings back a deleted layout) and Apply to Existing Questions replaces the feedback layers of every question (asks first, one undo step). Editing a layout never changes existing slides on its own.
- Numeric questions: a graded question where the learner types a number and each accepted answer is a condition (equal to, between, greater than, greater than or equal to, less than, less than or equal to, or not equal to). Slides ▸ Question ▸ Numeric, or switch a question's kind to Numeric; the player draws a number field (Enter submits it), attempts and feedback work as for fill-in, and answers are reported to the LMS as `numeric` interactions (SCORM 1.2, SCORM 2004 and xAPI, with patterns such as `10[:]20`). CSV question import accepts a `numeric` type, and `.story` import maps numeric questions' equal-to and between answers.
- Word Bank questions: the last graded question kind — a sentence with blanks (each blank's correct word written in braces in the new Sentence editor, with an Insert blank button) and a bank of words shuffled each attempt; learners drag a word onto a blank, click a word and then a blank, or fill every blank from the keyboard alone (blanks are announced as "Blank 1, empty" / "Blank 1, contains …"). A used word leaves the bank unless "Words can be reused" is ticked, and clicking a filled blank returns its word. Slides ▸ Question ▸ Word Bank, or switch a question's kind; attempts, feedback and partial scoring work as for matching, and answers are reported to the LMS as `fill-in` interactions (SCORM 1.2, SCORM 2004 and xAPI, words in blank order). CSV question import accepts a `word_bank` type, `.story` import maps word bank questions to a one-blank word bank, and the sentence and extra bank words travel through XLIFF translation.
- Swipe gestures in the player: swipe left for Next and right for Previous on touch screens (web and native), with a course-wide "Swipe to navigate" switch in Course settings and per-slide Swipe Previous / Swipe Next settings in the Slide inspector. A swipe obeys the same rules as the buttons — the navigation availability, the Next-unlocks rule, lightboxes and review included — and never starts on a drag item, slider, text field, scrolling panel, web object or other control.
- Timeline Stop button: ends Play and returns the playhead to where Play started.
- Timing dialog (right-click an object in the timeline, or double-click its bar): start, duration and Until end of slide, Always or Custom for every selected object, clamped to the slide or making it longer, in one undo step.
- Timeline right-click menus: Align to Playhead, Align to Cue Point, Reset Timing, Show Until End and Show Always on objects; Fit to Longest, Add Cue Point at Playhead and Remove All Cue Points on the empty track.
- Animations › Path Options: Relative, Orient to Path, Reverse and Play Back to Start for the selected object's motion path, from the ribbon.
- Course Map: zoom (buttons, Ctrl/⌘ + wheel, pinch), Fit, collapsible scene cards with Collapse All and Expand All, and lines between scenes where a jump or Next leaves one.
- Animation and Transition settings panels: the ↘ on the Animations groups and on Transitions › Timing opens them, docked or floating, and View › Panels lists them.
- Reset slide to master: Course Map › Reset and the navigator's **Reset slide** put a slide back to its master — objects sharing a master object's id get their master frame and formatting back (their own text and content stay), the slide's background override is cleared and its hidden master graphics are shown again, in one undo step. Disabled with a reason when the slide has no master.
- Master Preserve, Title and placeholders: the Slide Master ribbon's **Preserve** toggle keeps a master when the masters panel's **Delete unused masters** runs (it asks first, with the count; preserved masters carry a lock mark there); **Insert Placeholder** ▸ Text, Picture, Media and Content adds a dashed placeholder to the master, and **Title** adds or removes its title placeholder. On a slide using the master, each placeholder it has not filled shows as a dashed hint ("Click to add text", and so on — Content offers text or picture); clicking fills it with a normal object at the placeholder's frame and id (a title is prefilled with the slide's title), in one undo step, so Reset slide to master works on filled placeholders. Placeholders themselves never draw or play for learners. Agents and scripts use `master.update {preserve}`, `master.delete_unused`, `master.add_placeholder`, `master.set_title_placeholder` and `slide.fill_placeholder`.
- Start Section: mark any slide as its scene's start slide (Course Map › **Start Section**, or **Set as start slide** in the slide menus in the navigator and Course Map). The player lands on it when the scene is entered from outside — jumping to the scene, pressing Next across the boundary, or starting the course when no course start slide is set (Previous always goes to the adjacent slide, even across a boundary, and a slide-menu row always opens the slide it names) — and a small flag marks it, and the course start slide, in the navigator and Course Map. Slides before it in the scene still play when reached in order within the scene or by a jump to them. Agents and scripts use `scene.update {start_slide}` (`null` clears it).
- Hide background graphics: a slide can leave its master's objects off it while the master's background still shows — Design › **Hide Background Graphics** or the Slide inspector's **Hide background graphics** checkbox (`slide.update {hide_master_graphics}`). Master triggers that use the hidden objects leave with them; slide-level master triggers still play. Disabled with a reason on a slide with no master. PowerPoint import maps `showMasterSp="0"` to hiding.
- Custom mouse cursor per slide: Insert › **Mouse** (or Slide Properties › Mouse cursor) picks a built-in cursor (pointer, hand, crosshair, text, help, wait, not-allowed or hidden) or a picture from the course media — import one and click it to place the hotspot. The native player and Preview draw the picture at the pointer (at most 64×64), the published web player uses it as its CSS cursor, and over clickable objects the hand still shows so learners can spot what to press (unless the cursor is Hidden). Agents and scripts use `slide.update {cursor}` (`null` clears it).
- Fixes: numeric `between` answers stay ordered while their bounds are edited and Enter submits from a clicked numeric field; picture cursors keep their natural size on retina screens and in the web player; SCORM reporting writes spec-true numeric patterns (`42[:]42`, one pattern in SCORM 2004) and caps word bank fill-in items at the standard's maximum.
- Fixes: a touch swipe no longer also clicks a wide button it starts and ends on, drags a word bank word away, or fires from a pinch or a finger left down across a slide change; a filled word bank blank can be dragged (onto a blank to move its word, off every blank to return it) and a locked word bank takes no drags; word bank answers keep repeated, multi-word and non-ASCII words in LMS reports, and Enter goes back to the focused button after tabbing away from a clicked numeric field.
- Fixes: question form edits are kept when switching views or slides, switching feedback off and back on reconnects the same layers in one undo step, with feedback by choice a wrong answer with attempts left shows Try again first, and answer picture alt text is translated with the course and checked by the accessibility audit.

**Preview and player customisation**
- Preview device sizes and orientations: switch between Desktop, Tablet (landscape/portrait), and Phone (landscape/portrait) with Rotate (remembered in preferences); responsive player layout falls back to Classic on phones.
- Preview Replay ▾ (`Slide`, `Scene`, `Course` keeping the current subset) and **Edit Slide** to jump directly to the slide being previewed.
- Player text labels: edit any player chrome string in Course settings › **Text labels** (`course.set_strings`) with search, Reset, live sample preview, and validation warnings if a `{name}` placeholder is dropped.
- Save and import player presets: **Save Player…** and **Import Player…** (`.ccplayer.json`) in Course settings and the CLI (`coursecraft-cli player export` / `import`), reporting any skipped media or variables and applying in one undo step.
- External LRS reporting alongside LMS: optionally send xAPI statements (launched, progressed, answered, completed/passed/failed, terminated) to an external LRS alongside SCORM 1.2, SCORM 2004, or Web packages with non-blocking delivery and backoff.

**AI authoring tools**
- AI › Write: **Insert Text**, **Edit Text** (preserving paragraph styles), and **Summary** slide generation using your configured AI endpoint or desktop CLI agent.
- AI › Assess: **Quiz** (generates a quiz scene with a wired Results slide) and **Question** (inserts one question slide after the current slide).
- Dockable **AI** panel (`AI › Agents › AI Panel` and `View › Panels`) for read-only chat with your connected AI source, with session-capped history, optional slide/selection context, **Copy**, and **Insert as Text Box** in one undo step; the web editor draws CLI agent sources disabled with a desktop-only reason.

**Video embeds and object states**
- YouTube and Vimeo web objects play again in the published player: the player now sends the page's origin to those video sites, which YouTube requires (it showed "Error 153 Video player configuration error"). Other web objects still send no referrer. Opened straight from disk (a `file://` page), a course cannot play these embeds, so the web object shows the video's thumbnail with a "Watch on YouTube" or "Watch on Vimeo" link and a short note, all editable in Course settings › Text labels. Thanks to yudark.
- Scale in object states: the States tab has a Scale field (10 to 500 %, with Reset) for each state. The object and its state items grow or shrink about their centre, text follows, and clicks use the scaled frame. An object that shrinks on hover keeps its hover while the pointer is anywhere inside its original box. Thanks to yudark.
- Smooth state changes: the States tab (while editing a state) has a Transition choice (Instant, 0.1 s, 0.2 s, 0.3 s, 0.5 s) that eases an object's scale, rotation, opacity and flat fill colour when its state, hover or press changes. Leaving early carries on from the current look instead of jumping, and reduced motion makes it instant. New command `object.set_state_transition`. Thanks to yudark.

## 0.9.2

Audio and video editing, per-clip compression, a closed captions editor, videos that open in their own window, and webcam recording. Thanks to AAPhysics for the media toggle import report.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing. On a Windows PC with an Arm processor, use `-windows-arm64-setup.exe` or `-windows-arm64-portable.zip` instead: they run natively.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

**Editor and player**
- Audio Editor: Audio Tools › Audio Editor (or Edit audio… in the Format panel) shows the waveform, lets you select a stretch and delete it, keep only it, insert silence, fade in or out and change the volume, with its own undo, and saves the result as a new clip in one undo step. The original clip stays in the project, so undo brings it back exactly.
- Video Editor (desktop): Video Tools › Video Editor trims, cuts and crops a video (free, 16:9, 4:3 or 1:1), changes its volume and fades its sound, with a thumbnail strip to scrub and select, and exports in the background with progress and Cancel. Disabled on web.
- Compression per clip: Audio Tools and Video Tools › Compression sets one audio or video clip to Original, High, Standard or Light quality at publish, overriding the course setting; the size estimate follows it.
- Closed captions editor: Add Captions opens a cue table (start, end, text) with preview playback; Export Captions saves WebVTT or SRT, and Delete Captions removes them, each in one undo step.
- Video in a new window: Video Tools › Show Video › In new window makes a video show as a poster with a play badge on the slide; clicking it opens the video in a window over a dimmed slide that pauses the slide's media and closes with its × button, Escape or a click outside. Works in preview and the published player, with keyboard focus kept inside the window and screen readers told it is a dialog.
- Record Webcam (desktop): Insert › Video › Record Webcam… lets you pick a camera and microphone, preview live, record after a 3-2-1 countdown into an H.264 + AAC MP4, review the take, and insert it onto the current slide in one undo step. It uses ffmpeg installed on your computer to read the camera, and says so when ffmpeg is missing. Disabled on web.

**Import**
- SCORM: a Storyline-published "toggle media" action now becomes Play/pause media (`toggle_media`) instead of being left out. Thanks to AAPhysics.

## 0.9.1

Picture styles with 18 designer frames, picture adjustments and effects, full bullets and numbering, zoomable pictures, button icons and button sets, PowerPoint picture import, and rebuilding slides from packages published from Storyline. Thanks to Luca for the published-package import and the animation fixes.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing. On a Windows PC with an Arm processor, use `-windows-arm64-setup.exe` or `-windows-arm64-portable.zip` instead: they run natively.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

**Import**
- PowerPoint: picture import now preserves brightness and contrast (`a:lum`), greyscale and duotone recolour (`a:grayscl`, `a:duotone`), soft edges, reflections, shadows, glows, picture shapes and border outlines, and reports 3D picture effects (`a:scene3d`, `a:sp3d`) as left out.
- SCORM: packages published from Storyline are rebuilt into real slides when the `.story` project is lost: scenes, slides, layers, shapes, pictures, text, audio with captions, video, states, animations, triggers, variables, questions, question banks and random draws. The player, slide masters, motion paths and tables are left out, and the import report lists what was. A package whose course data cannot be read still imports its media, as before. Thanks to Luca.

**Editor and player**
- Pictures: Picture Tools › Format now has working Brightness, Contrast and Recolour (greyscale, sepia, faded, one-colour looks), each with preview tiles and exact values in the Format panel, and working Picture Shape, Picture Border and Picture Effects (shadow and glow) menus. Reset Picture also clears the adjustments. Picture Effects now also has Reflection and Soft Edges (presets, and exact size, opacity, gap, blur and feather width in the Format panel), and Shape Format › Change Shape swaps a shape's geometry while keeping its fill, outline, effects and text. Agents and the command line can use `image.set_style`.
- Bullets and numbering: a Bullets ▾ gallery, a Bullets and Numbering window (size, colour, text and marker indents, live preview), symbol-font and icon bullets, 16 number formats, and bullets that stay visible while you edit text. PowerPoint bullet fonts, sizes and indents now import. Wingdings, Webdings and Symbol bullets map to Unicode characters drawn from a bundled open-licence symbol font. Files that use the new bullet fields do not open in older CourseCraft versions. On macOS, shortcut hints now show the command sign, because the new symbol font draws it.
- Zoom Picture: turn it on for a picture and the learner can click it, or press Enter or Space, to see it enlarged over the slide. A close button, a click outside the picture or Escape puts it back; keyboard focus moves into the enlarged view and returns, and screen readers hear a dialog named by the picture's alt text.
- Button icons: put an icon in a button, left or right of the label, above it, or alone, from Button Tools > Icons. The icon follows the label's colour unless you colour it, and the label stays the button's name for screen readers. Align Icon, Icon Colour and Remove Icon work too.
- Button sets: give buttons the same set name and choosing one deselects the others, like radio buttons. Choosing the selected button again keeps it chosen. Set it in the Format inspector, under Button set, by typing a name or picking one already in use.
- Picture Styles: a gallery with 18 designer frames (instant photo, gallery mat, taped corners, photo stack, offset block, gradient ring, sticker, blob, browser window, laptop, phone, film strip, postage stamp, corner brackets, double line, neon, torn paper and soft card) that take your theme colours, plus a Classic row built from outline, shape, shadow, glow, reflection and soft edge. Frame colour, accent colour and thickness can be changed, and Remove style or Reset Picture clears it. Soft edges no longer show jagged steps on rounded pictures.
- Animations: ▶ Preview and picked effects play on the canvas even when the playhead is past the start. A motion path can start on its own on the object's timeline (On timeline and Start in the Animate card), shows as a violet strip on the timeline bar, and a path that follows another starts where the one before ends. The playhead is a thin line across every layer row. Thanks to Luca.
- `.story` import: audio that a trigger starts late in the slide now plays to its own end instead of being cut at the end of its timeline bar. Thanks to Luca.

## 0.9.0

Import SCORM packages, slide masters with working buttons, free placement of question text and answers, offline voices (your computer's own voices, or the Kokoro voice as an optional download), a native build for Windows on Arm, and many fixes. Thanks to Luca for SCORM import, interactive slide masters, the new Storyline question types and the open-licence stand-in fonts.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing. On a Windows PC with an Arm processor, use `-windows-arm64-setup.exe` or `-windows-arm64-portable.zip` instead: they run natively.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

**Import**
- SCORM: safer limits for big packages (1 GiB in all, 256 MiB per file), a size check before a `.zip` is read, links with `%20` and similar in file names now work, and the desktop app imports in the background so the editor doesn't freeze.
- `.story`: gradient fills keep every stop and the angle, gradient slide and master backgrounds, picture crops and mirroring, oval hotspots, curved, turning and circle motion paths (with orient to the path, reverse and play back to start), the restart-course action, and caption files linked to audio, text-to-speech and video.
- `.story` form questions (experimental): word bank, matching drag-and-drop, matching drop-down, sequence drag-and-drop, sequence drop-down, fill-in-the-blank, numeric, short answer, how many, hotspot, freeform text entry, and survey questions (pick one, pick many, Likert, ranking). Each imported experimental question adds a reminder to the import report to check its correct answer.
- PowerPoint: curved motion paths and gradient slide backgrounds.
- Open-licence fonts (desktop app and command line): fonts a `.story` or `.pptx` names but the computer lacks get an open stand-in under the same name (Calibri as Carlito, Century Gothic as Montserrat, Segoe UI as Source Sans 3, …). The import report lists which fonts stood in and which have none.

**Editor and player**
- More of the editor now follows the language you choose: form labels in dialogs, the Slide Layers panel, the question settings, the export dialogs, the save prompts and the course map legend. Counts such as "1 file" and "3 files" now use the language's own plural forms.
- View › Panels › More panels lists every panel by kind, with a check on the open ones, so a closed panel can be brought back by name.
- Help › Copy System Info copies the CourseCraft version, your system, graphics card, graphics backend and driver as text, for bug reports.
- Preferences › Graphics (and `--renderer auto|dx12|vulkan|metal|gl`, or the `COURSECRAFT_RENDERER` variable) chooses the graphics backend used the next time CourseCraft starts. Try OpenGL if the window flickers. If the chosen backend cannot start, CourseCraft starts with Automatic and says so in the status bar.
- Narration from Text can use the voices already on your computer, with no account or internet. Each voice source now says whether commercial use is allowed.
- Narration from Text can download the free Kokoro voice (about 330 MB, once) and make natural-sounding narration offline. Commercial use allowed.
- The question text and each answer can be dragged and resized on the slide, or use your own text boxes. Reset layout puts them back.
- Insert › Web object can use a single HTML file with any name. It copies the file's folder, or only the file and the local files it uses when the folder is too big. A folder no longer needs an `index.html`: one HTML file is used as the start page, and with several you pick one. The dialog and the placeholder card say the page plays only in the published course. Thanks to AAPhysics.
- Web objects accept pasted `<iframe>` embed code and normal YouTube, Vimeo and Google Drive, Docs, Sheets and Slides links, and turn them into the embed address. The placeholder card shows the site or file name. Thanks to yudark.
- Insert › Web object › Choose PDF file… puts a PDF on the slide, shown with the browser's own PDF viewer.
- New trigger action Play/pause media (`toggle_media`): it pauses a playing video or audio and plays a paused one. The trigger editor now says when a click trigger on a video turns off its built-in click-to-pause. Thanks to AAPhysics.
- The video Cues section has two buttons: Add pause point (the video stops there) and Add cue (for triggers, no pause). Thanks to AAPhysics.
- Preview's full-screen button now fills the whole screen on the desktop, and the window goes back to normal when you leave full screen or close Preview. Thanks to AAPhysics.
- Switching a question to Drag and drop no longer turns the Submit button (or any other clickable object) into the thing you drag, which stopped Submit from working. It now picks other objects, and adds a "Drag me" and a "Drop target" if the slide has no suitable pair. Thanks to PhilOB.
- The Drag and drop form lets you choose which object each row drags, "+ Add item" lets you choose the object to add, and the last row can be switched to another object instead of being stuck. The disabled "+ Add item" button now says the real reason.
- New option "Show right/wrong states only after Submit" on the Drag and drop form, and switching a question away from Drag and drop clears it.
- A drag item you have dropped now stays on top of the question text and any open layer, so you can always pick it up again. A hidden or disabled drag item can no longer be dropped or reached with Tab.
- The check now warns when two drag items share one target while "One per target" is on, and when a drop target is in an interactive group (drops on it were never counted). The Drag and drop form shows the same warnings.
- A new Drag and drop question's drop target now has a name for screen readers, so the accessibility check no longer flags it.
- Embedded YouTube and Vimeo players can go full screen, autoplay and use picture-in-picture. Thanks to yudark.
- An embedded PDF shows in Chrome, Edge, Firefox and Safari, with an "Open PDF" link under it (Safari on iPhone and iPad shows only the first page inside a course).
- Slide masters: buttons and objects with states on a slide master are now live on every slide that uses it (clickable, keyboard Tab stop, and saved in progress), and master triggers run on each slide using the master. Static objects on a master stay decorative.
- Motion paths can be curves, face along the path, run backwards and play back to the start.
- New trigger action Restart course.
- A slide or master background can be a gradient or a picture fill.
- Captions: SRT files are accepted and stored as WebVTT.

**Fixes**
- A question drawn from a bank at the start of a scene now counts in that scene (Scene.Number, scene progress and time).
- A marker whose "closes" trigger jumps to another slide no longer carries on with the click or opens the next marker on the new slide.
- Text, sequence, matching, hotspot and drag and drop answers are ignored until the question appears, as choices already were.
- A hidden hotspot image no longer takes clicks.
- In answer review, a hotspot image is no longer a second Tab stop.
- A choice with an empty or invalid id is now an error in the check.
- Two separate links with the same address (for example "Link, some text, link") now each get their own Tab stop and focus ring.
- Audio and video that start while you have paused, or while the slide timeline is held, begin at their trim start when they resume.
- After a long jump forward, audio and video without a trim start at the right place.
- Drag items no longer keep a green or red "dropped" look after Retry.
- A drag item with only one of the two dropped looks goes back to normal when dropped on the other kind of target.
- Opening a lightbox ends the learner's pause.
- The seek bar does nothing while reviewing answers.
- An embedded PDF is shown without the locked-down frame only when its folder holds nothing but that PDF. With other files beside it the PDF stays locked down (and may not show in Chrome or Edge); the Publish window now says so.
- The check now reports a Next rule on a question bank slide that names a missing variable, a video cue id with spaces or symbols, a state name with a leading or trailing space, and (as a warning) two slides that share one stored identity.

**Attribution**
- Credited Midline (MPL-2.0) for `.story` form question import facts, the LMS conformance testing idea, and `docs/formats/story/writing.md` (ideas and format facts, no code copied).

## 0.8.8

Spotlights, random numbers and Emphasize triggers, plus two Storyline import fixes. Thanks to Luca for Spotlight, random numbers and Emphasize, and to Nathan for the import fixes and the notes on writing `.story` files.

**Editor**
- New Spotlight object (Insert › Spotlight): it dims the slide and leaves holes over the objects or groups you link to it. The holes follow their objects as they move, grow or fade. A Spotlight Tools tab sets the veil colour, opacity, padding and hole shape, and spotlights have their own Reveal and Hide effects (Appear, Fade, Grow, Shrink). Clicks still pass through to the objects below.
- Set variable can now pick a random whole number between two values (trigger editor › Set variable › A random number).
- New Emphasize trigger action: plays any of the 12 emphasis effects on an object when the trigger runs.

**Storyline import**
- Random number variables (`useRandom`) and Emphasize actions are imported.
- Rounded-top shapes (arches and tabs, `roundSameSideCorner`) import as Round same side instead of being left out.
- An object resized along with its group is drawn at the size the player uses. Storyline can leave the object's own size and text margins at the old size and update only its state copies; cards on a resized row now keep their real size and their text stays below their pictures.

**Docs**
- New notes on what a `.story` file written by another program needs before Storyline opens it (`docs/formats/story/writing.md`).

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

## 0.8.7

A quick fix release: the update prompt no longer names ArtCraft, the gradient eyedropper picks the right colour, and the seek bar starts at 0 on every new slide.

**Editor**
- The update prompt shows just "CourseCraft". It wrongly said "by ArtCraft", the default of the shared update library.
- The eyedropper in a gradient fill now changes the colour you opened (Colour 2, Colour 3 …), not always Colour 1. The same fix covers every list of colour fields (issue #26).
- Switching slides while the timeline plays puts the playhead back at the start of the new slide.

**Player**
- Going to the next slide while a slide plays now starts the seek bar at 0:00, in the desktop player, Preview and the web player.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

## 0.8.6

A big round of fixes from reviews and user feedback: better contrast and clearer controls, saving in the background, durations in seconds, font sizes in points, softer shadows, and many player, accessibility and translation fixes. Thanks to Luca for the feedback fixes.

**Editor**
- Improved dark and light theme contrast for secondary text and danger actions on hovered and pressed controls so all interactive states meet WCAG AA (4.5:1).
- Reported file-read errors in the status bar and error history when picking audio, player images, or resource files fails on desktop.
- Wrapped remaining user-facing strings in the Format/Media/Inputs inspectors, Record Narration window, and States panel in `tl!` / `fmt` / `I18N.trn`, and removed double-`tl!` calls.
- Fixed singular/plural slide counts when pasting slides and in the Course inspector ("1 slide" vs "{n} slides").
- Standardized user-facing English spelling to UK "Colour" and "Recolour" across the ribbon, inspectors, and theme/style dialogs.
- Replaced Unicode glyph buttons (`×`, `✕`, `↑`, `↓`) in Radio options, State extras, Gradient stops, and Grid guides with Phosphor icon buttons.
- Added right-aligned Close footers to the Media Library, Preferences, and Version History dialogs.
- Changing the slide size no longer rounds every position and size, so resizing back and forth no longer drifts. Clean resizes such as 1280x720 to 1920x1080 still give whole pixels.
- An enlarged tall scrolling panel no longer makes the course invalid. Its height stops at 20000 and its content is never shorter than the panel.
- Changing the slide size now also scales line heights, icon outlines, table cell borders and table cell margins. All scaled values stay inside the limits the file format allows.
- A marker's open card now follows the marker's dot size. Its text and width grow or shrink with the dot. A default marker looks the same as before.
- The Slide Size preview uses the same math as the real resize and now draws layer objects too, in a softer colour.
- With Lock aspect ratio on, typing a size that hits the limit now keeps the ratio. The side you edited is adjusted too, so 6000 wide on a square slide becomes 4320 x 4320.
- A button state with rich text (`runs`) now shows that text on the button. `%variable%` names inside the runs are replaced, and screen readers read the same text.
- Deleting a state on a master slide, or adding or updating state extras with a bad or repeated id, a bad color or a bad size, is now refused even when the course already has other errors.
- Check course: a decorative object that a click, hover or key trigger responds to now gets a warning, because keyboard and screen-reader users cannot reach it. The accessibility check also treats videos, objects with a key trigger and objects with text links as interactive, so marking them decorative is an error.
- Save: Save, Save As and Save as folder now write the file in the background. A "Saving…" box with a spinner covers the window and says you can't edit while the file saves, so the window no longer freezes on a big course. Closing the window during a save waits for the save and then closes. If the save fails, you see the error and the window stays open. Autosave is unchanged.
- Course, Player and Quiz settings in the menus, the ribbon and the File page now open the matching tab of Course Settings.
- Web editor: items that only work on desktop (Open recent, Questions from spreadsheet, Quit, Connect an AI agent) are shown disabled with the reason. Publish is now on the web toolbar too.
- Web editor: Ctrl+Alt+N starts a new course (not while you type in a field or a dialog is open, and not with AltGr). The web editor now follows your theme choice from the start, and the first browser save explains once where the file went.
- Insert › Symbol now offers 60 symbols in four groups: Common, Arrows, Shapes and check marks, and Maths.
- Pressing Escape while you edit text on the slide keeps what you typed as one undo step and keeps the object selected.
- Buttons, rows and tabs now react more clearly: quiet and delete buttons show their hover colour, draggable rows show a grab cursor, table borders show a resize cursor, and scene, question bank, course map and Media Library rows show hover and pressed colours. In the light theme the active dock tab stands out from the tab strip.
- Empty lists now say why they are empty (filtered built-in variables, filtered Media Library, no spelling suggestions, an empty effect log, an empty course map), and active Flip, Zoom, spelling suggestion and table margin buttons show as selected.
- At the narrowest inspector width, URL errors, video Trim start and Trim end, the Opacity and Volume values, the web Source choice and the timer Style and Size rows now stay inside the panel.
- All durations (slide, layer, transition, motion path, timer, animation and timeline) are now shown and typed in seconds, for example 5.0 s or 0.25 s. Cue and trigger times stay in milliseconds.
- Smaller fixes: the States "Initial" label is easier to spot, the validation chip shows when its window is open, finished export messages can be dismissed, "Check for updates" says when a check is already running, an invalid variable name now shows an error, Media Library delete messages give the number of files, floating panels cannot be made too small to use, and the table inspector disables row and column buttons until you pick a cell.
- Colour eyedropper: it no longer takes a new screenshot every frame, a right-click cancels it, and the loupe shows how to pick or cancel. In slide masters the New Slide and Preview arrows are disabled with the reason.
- Dragging a font size field in points moves in whole points. Thanks to Luca.
- Playing the timeline keeps video and audio in step with the playhead when you scrub while the Course Map is open. Thanks to Luca.
- Font sizes are shown in points, like Storyline and PowerPoint, so a 20 pt Storyline text now reads 20 in CourseCraft. Switch to pixels in Preferences ▸ Interface ▸ Text size unit. Your courses are not changed. Thanks to Luca.
- The X and Y fields of motion path points now keep what you type or drag, so you can move a path's start away from its object. Thanks to Luca.
- Clicking the timeline while it plays moves the playhead there and keeps playing from the new point. Thanks to Luca.
- Keyboard shortcuts (Space to play, C to add a cue point, Ctrl+Z and the others) work while the timeline is in its own window, for example on another screen. Thanks to Luca.

**Player**
- A state picture that is only spaces no longer blocks publishing. It keeps the base picture.
- In a partial preview, a jump, scene jump or lightbox to a question-bank draw slide now lands on the exact drawn slide. If that draw is not in the preview, the preview shows its "end of preview" notice instead of opening the wrong slide.
- While a layer that blocks the slide beneath it is showing, the questions on the slide beneath now ignore clicks, typing, sequence moves, matches, hotspot clicks and drops, just like its buttons do. They work again when the layer hides.
- Under such a layer, the question's choices and drag items also leave Tab order and the screen-reader list, show no hand cursor, and cannot be picked up. Markers on the slide beneath ignore clicks too.
- A question that was already answered now shows its Correct or Incorrect layer, with its Continue button, when you open it in a lightbox, the same as when you go to it directly.
- The Course Autopilot no longer sends answers (or an empty submit) to a question while a layer that blocks the slide beneath it is showing.
- The web player now also saves your place when the browser tab is hidden, so phones that suspend a background tab do not lose progress.
- Web player: a radio group is now a group of real radio buttons. A screen reader reads every option, Tab gives the group one stop, and the arrow keys pick the exact option. A disabled radio group lists its options as disabled.
- The keyboard focus ring on a text link now follows the text when the box is rotated or flipped, and the link's screen-reader area moves with it.
- A link on text with no click trigger is now read by screen readers in the same place the Tab key reaches it, and only once. It follows the text's focus order when the text has one.
- Player: the F2 effect log now records effects only while it is open, or when effect logging is on (`--log-effects`). It no longer shows effects from before it opened.
- A sound that finished on one slide no longer plays again on the next slides of a published course. This happened with imported Storyline courses whose slides reuse the same object names. Thanks to Luca.
- Shadow blur now softens the shadow's edge instead of making the shadow bigger: rectangles, pictures, ellipses and other convex shapes get a soft edge, and other shapes and text get a softer, wider edge. Text glow spreads the same way. Thanks to Luca.
- Text shadows with blur no longer show offset ghost letters; in the Lite performance profile they stay one sharp shadow. Thanks to Luca.
- Bullets line up with the middle of the text instead of sitting too high. Thanks to Luca.

**Translation**
- Replace All no longer fails when it would empty a required text, such as a glossary term or a title. It leaves that text as it is, replaces every other match, and tells you how many it skipped.
- A translation file with a blank or spaces-only target no longer wipes out the text. The unit counts as untranslated.
- When a translation import makes the course invalid, the error now names the translation unit to fix.

**Automation, LMS and LTI**
- Saving through the control channel or `coursecraft-cli` now writes only the pictures, sounds, fonts and web folders the course really uses. Unused files are left out, and undo after a save still brings back a deleted picture.
- The control channel (`file.save` and `render.slide`) only writes inside the project folder, the current folder and the temp folder. Paths with `..` or links that lead outside are refused.
- A new check lists media the course points at but a saved `.ccraft` lacks. It never fails a save. The desktop app does not show it yet.
- A status chosen in code with `with_lms_status` is no longer replaced by the course's saved publish setting when the LMS session starts.
- LTI: the score endpoint now accepts the tool's own origin written with its default port (for example `:443`) and refuses origins with a path, odd characters or the wrong port.
- LTI: cached platform access tokens are now kept apart per platform, token address, client and scope set, and the one-time login state cookie is cleared after a successful launch.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

## 0.8.5

Copy slides and objects between projects with their media, save media back to disk, and more control over hidden objects. Thanks to Luca for most of this release.

**Player**
- An audio, video or animation set to play automatically now always respects a trigger that shows or hides it at or before its start time: the same on slow and fast computers, and when the learner skips ahead with the seekbar.

**Editor**
- Hiding an object with the eye on the timeline now hides it for learners too, and hidden audio and video stay silent, in Preview, in the published course and when you play the timeline. Opening the eye brings back the object exactly as it started before, including one you had set to start hidden. Courses made before this version that have objects hidden with the eye will now start those objects hidden for learners. Thanks to Luca.
- Publishing keeps the output quality you chose, instead of setting it back to Original. Thanks to Luca.
- Copy objects or whole slides from one project and paste them into another: their pictures, audio and video come along. Thanks to Luca.
- Save a picture, video or audio file from your course back to disk, from the media library or the object's ribbon tab. Thanks to Luca.
- Very large pictures are scaled down when you insert them, instead of being refused. Thanks to Luca.
- Replacing a picture with one of a different shape asks whether to crop it to fit or keep the new picture's shape. Thanks to Luca.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

## 0.8.4

Courses that work better with screen readers, and saved progress that survives a course update. Blind learners can now answer hotspot questions from a list, hear when they drop an item and whether an answer was right, and reach every control with a clear name. Learners who started a course no longer get stuck when you publish a new version of it.

**Screen readers and keyboard**
- Hotspot questions: give each area a **Screen-reader label** in the question form, and screen-reader users answer from a list of those labels instead of guessing where to click. Choosing a label marks that area, so grading is the same as for a mouse. Label some wrong areas too, or the list gives the answer away; the accessibility check reminds you.
- Drag and drop now says when an item is dropped, and when a wrong item goes back to its start.
- After Submit, the learner hears "Correct" or "Incorrect", followed by the feedback text.
- Answer choices are grouped with their question, so a screen reader says "2 of 4" and the arrow keys move between them.
- Videos are read with their description, and objects without a name are read by what they are ("Video", "Button") instead of an internal code.
- After pressing Play on the start screen, the screen reader starts at the slide title.
- The outline tabs, locked slides, the current slide and the seek and volume bars now use the labels screen readers expect.
- The accessibility check warns about slides and timers that move on by themselves with no way to pause, and about videos a learner can focus that have no description.
- In the editor, more panels, pickers and dialogs give their buttons names a screen reader can read.

**Player**
- Updating a published course no longer breaks learners who had already started it. The LMS keeps a learner's saved progress, and before this fix it was read by position in the new version, so an answer from one question could land on another (whose choices could then not be selected, and whose Continue button never appeared), and states and typed text could land on the wrong objects and fields. Progress is now saved with the build it came from and an identity for each slide; on a newer build it is imported slide by slide. Slides, answers, object states and variables that still exist carry over, a question whose grading changed can be answered again, and anything removed is dropped cleanly. Progress saved before this version is still read as before. Thanks to Luca for the report.

- Reloading the page, or coming back to the course, on a question you had already answered no longer leaves you stuck. Questions with a feedback layer for each choice (as Storyline imports them) came back locked with no feedback shown, so the choices could not be selected and there was no button to go on. The player now shows the feedback layer for the same result (correct or incorrect) again.

**Authoring**
- Every slide now has a stable identity that survives edits, and a new or duplicated slide gets its own even when it reuses a deleted slide's name. Storyline imports keep it across re-imports.
- Undoing a change to several objects on a slide hidden from the menu no longer shows the slide in the menu again.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

## 0.8.3

Hotspot questions that check every answer, and an editor that responds more clearly to your mouse and keyboard. A hotspot now needs a marker on every correct area, and buttons, rows and handles show hover, press, focus and the right pointer.

**Authoring**
- Hotspot questions: by default the learner must now find every correct area. One marker on one of three hazards is graded incorrect, and partial scoring counts the correct areas found. Turn off **Learner must find every correct area** in the question form for the old rule (every marker on a correct area). The question form warns when Markers is lower than the number of correct areas. Thanks to BlueRain for the feedback.

**Editor**
- Hover and pressed states are easier to see in both themes, buttons go lighter on hover and darker when pressed, and accent buttons (Publish, Export, Done editing) react to hover and clicks.
- Clickable controls show a hand pointer, including the ribbon, slide thumbnails, panel rows and the status bar. Controls with keyboard focus show a 2 px accent ring.
- Drags keep the right cursor: moving and resizing on the canvas and timeline, reordering slides, scenes, layers and focus order, rulers and guides.
- Contextual tab captions, the empty-slide hint, timeline waveforms and cue markers are readable in light mode.
- Deleting a version and resetting the theme now ask first. Escape closes the Restore Autosave prompt without deleting the autosave.
- The status bar confirms Save, Open, translation export and Copy, and its messages disappear on time.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

## 0.8.2

Smaller course packages, button text you can format, and a more capable timeline. Publish can now shrink pictures, sound and video with simple presets, a button's text takes its own font, size, colour and margins, and timeline bars are easier to read and adjust.

**Authoring**
- Buttons: change the font, size, colour, alignment, wrapping, text direction and inner margins of a button's text from the ribbon, the Text panel or the Format inspector. Buttons you don't change look exactly as before. Thanks to PhilOB for the feedback.
- Timeline: a selected bar shows handles where its entrance ends and its exit starts; drag one to change how long the animation lasts (100 ms steps, 10 ms with Shift, Escape cancels). Bars show the object's icon and the start of its text, and a scrollbar under the timeline pans a zoomed-in view. The canvas zoom control floats in the corner, so the slide gets a little more room. Thanks to Luca.

**Publishing**
- **Output quality** has presets (Original, High, Standard, Light) and per-kind settings: pictures as JPEG, WebP or PNG with a quality and a longest side; video as H.264, VP9 or AV1 with a quality and a maximum resolution; audio as AAC, MP3 or Opus with a bit rate, mono and a sample rate. It shows the package size before and after. Thanks to Luca.
- New courses start on **High**. Courses made before keep their files as they are until you choose a preset; an older "Re-encode JPEG" setting carries over as Custom.
- A file is kept as it is when re-encoding would not make it smaller. Pictures with transparency never become JPEG. Resources, fonts, captions and web objects are never re-encoded.
- Publishing shows a progress bar with the step, the file being worked on and a **Cancel** button; a cancelled publish writes nothing.
- Re-encoded media is cached on this computer, so publishing again is quick. Video re-encoding needs the desktop app or the CLI.

**Importing (experimental)**
- Storyline files: AI-voice narration on a slide now comes across as audio, with the buttons that play or pause it. Thanks to Luca.

**Under the hood**
- Sounds, pictures and video are decoded and encoded by craft-libs (craft-audio, craft-image-codecs, craft-video), replacing rodio's decoders and the `image` crate. craft-libs moved to its latest commit, except craft-ui, craft-i18n and craft-update.
- Timeline waveforms are worked out in the background, and long or damaged sound files can no longer use unbounded memory.
- For scripts and AI agents: `course.set_publish_settings` takes `output`; its old `image_quality` argument is gone. The `text.*` commands now also format a button's whole label.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

## 0.8.1

Safer web objects, uploads that strict LMSs accept, and fixes to how the player handles groups, layers, markers and keyboard links. Under the hood, a big tidy-up of the code (about 2,000 fewer lines and smaller files) with no change to what you see.

**Publishing and the web player**
- File names with spaces, `#`, `%`, `?` or accented letters now work everywhere: SCORM packages list them in a form strict LMSs accept, and the web player loads them. Zip file names stay exactly as you named them.

**Web objects**
- Web objects made from a folder of HTML now run locked down by default, so they can't reach the learner's LMS session or change scores. If one needs saved progress or modern scripts, tick **Trust this content** in the Inspector (only for content you made or trust). The Publish dialog lists folder web objects that run locked down.

**Player**
- Groups that have finished their exit animation no longer catch drops, hotspot clicks or overlap triggers.
- An object that fades in on top of another now fires its "touching" trigger at the start of the slide, as the rules say.
- "Touching" triggers now also update after a drop that misses, when a layer hides at the end of its timeline, and when the learner seeks along the timeline.
- Hiding a layer resets a "try again" layer's answers, and Escape keeps working after a marker's layer hides.
- Tab and screen readers now reach links inside table cells, in an object's changed state, and on text along a path, each with a visible focus ring.

**Under the hood**
- Removed unused code and merged duplicated code; split the largest source files into smaller parts. Two small bugs found on the way are fixed: the package checker now rejects paths like `C:foo`, and a trigger check now spots timer variables.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

## 0.8.0

Over 70 bug fixes and improvements from a full code review, plus a big contribution from Luca: experimental Storyline (.story) import, icons, table styles, font weights, new animations, a sidebar player layout, and video that works on every platform, Linux included.

**New from Luca** (thanks to Luca for this whole set)
- Insert › Icons: a searchable library of Material Design icons you can recolour and resize.
- Tables: built-in table styles, shading, borders, banded rows, cell size, alignment and margins.
- Font weights from Thin to Black, not just regular and bold.
- Built-in text styles: Normal Text and Heading 1 to 4.
- Line spacing: Exactly and At least, with a height in pixels.
- New animations: Float & peek in, and a Spin turn option.
- Course Settings is a tabbed dialog, with a sidebar player layout (the menu stays open beside the slide), light and dark player looks, a course image, and a picture quality setting for publishing.
- Quizzes: shuffle answer choices, practice questions that don't count toward the score, feedback by choice, and slides hidden from the menu.
- A Variables panel with 41 built-in values (slide number, quiz score, time spent and more) that triggers can react to.
- A layer button can resume the slide's timeline and its video.
- LMS reports show readable answers (the answer text instead of "c1"), how long each answer took, and when it was given.
- Video now plays and exports on every platform, including Linux, without relying on the system's video tools.
- Shadows and glows fade properly with their object's transparency, and long text in an SVG can no longer slow it down.
- **Open Storyline (.story) projects (experimental).** File › Open or drag a .story file in, and CourseCraft turns it into a new course. Support is partial, so things will break: curved motion paths, drag-and-drop questions, captions, cue points and a few triggers don't come across yet, and some effects play as a simple fade. After each import a report lists what was left out, so check your slides before you publish.

**Fixes from the code review**
- Saving: folder projects with non-English file names save correctly, and failed saves never damage the open project.
- Undo: removing background audio undoes cleanly, with its triggers back.
- Player: emphasis animations stop cleanly at the end of a slide, retrying a quiz clears old feedback, the Outline menu works even when Previous/Next are hidden, and the player menu animates smoothly when the slide is paused.
- Quizzes and LMS: answer IDs that are too long or clash are made safe for strict LMSs, SCORM text limits count emoji correctly, and a partial preview no longer submits the whole quiz.
- Security: tighter checks on AI provider addresses, LTI launches, SVG pictures and imported files, and API keys never appear in error messages.
- Windows: the portable zip always finds its own settings folder.
- Editor: text and panel edits are never lost when you click away, typing in one slide's text box no longer shows up in another, and switching projects clears the old project's leftovers.
- Publishing: zip files are written safely all at once, and old files are cleared from an output folder before publishing again.
- Memory: long video-heavy courses use far less memory.
- Many smaller fixes to spell check, accessibility checks, translation files (XLIFF), PowerPoint import, Course Autopilot, Logic Guard, the command line and the MCP server.

**Downloads**
- macOS: `-macos-arm64.dmg` for Apple silicon Macs, `-macos-x86_64.dmg` for Intel Macs.
- Windows: `-windows-x64-setup.exe` to install, or `-windows-x64-portable.zip` to run without installing.
- Linux: `-linux-x86_64.AppImage` to run straight away, or `-linux-x86_64.tar.gz`.
- `SHA256SUMS.txt` to check your download.

## 0.7.0

Find out why a trigger didn't run, catch broken course logic before learners do, and test how a course talks to an LMS without uploading it anywhere. Also Command Search, live previews when you point at a theme or layout, and a true portable mode for the Windows zip.

**See why things happen**
- Preview has a new "Why?" panel (F4). Click something and it tells you in plain words which triggers ran and which didn't, and why: a condition was false, the object was hidden, a layer was blocking clicks, and so on. Each line links straight to the trigger in the editor, and Preview stays open.
- Check Course now catches common trigger mistakes (Logic Guard): a trigger placed after a jump so it never runs, a layer nothing ever shows, a layer you can't close, a variable nothing changes, a slide no one can reach, and a key a button already uses. Some come with a one-click fix that you can undo. The Publish dialog lists these warnings too.

**Test the LMS side before you upload**
- Preview has a new "LMS" panel (F6). It shows what an LMS would see as you click through: completion, pass or fail, score, where the learner is, how full the resume data is, and the answers sent. It works for SCORM 1.2, SCORM 2004, cmi5 and xAPI. **Close and reopen** checks that the learner comes back where they left off.
- **Test course** in the Publish dialog plays the course for you (Course Autopilot). It tries passing, failing and coming back later, and draws from question banks, then reports anything that would break in an LMS and links to any slide where it got stuck. The same check runs from the command line (`coursecraft-cli prove`) and for AI agents (the MCP `prove` tool).

**Editor**
- Command Search (Ctrl+K, or Cmd+K on a Mac, or the Search button next to the ribbon tabs) finds any action, slide, object or panel by name.
- Point at a theme, theme font, text style, slide layout or transition and the slide shows it straight away. Turn this off in Preferences ("Preview choices on hover").
- Resizing one object no longer nudges the side you aren't dragging, and locked objects show a clearer lock.
- Undo and Redo tooltips say what they will undo or redo.
- The Triggers panel keeps triggers in the order they run, and Up and Down move them. Course Map ignores turned-off triggers and spots slides only reachable from each other.
- Renaming or deleting a state used by a group updates the group's triggers.
- Right-click a cue on the timeline to jump to it, rename it or delete it.
- Many smaller fixes to wording, Record Narration, text styles, AI Speech, outline import and the Media Library.

**Player**
- Space plays and pauses when nothing else has keyboard focus, and captions stay on screen while paused.
- The end-of-course card shows a "Start over" button when restart is turned on.
- Screen reader fixes for Play/Pause, glossary terms and answer review.
- No grey flash while the web player loads.

**Quizzes and publishing**
- Results slides now work in courses whose questions all come from a question bank, and they follow the passing score set in Course Settings.
- xAPI and cmi5 courses report the course's language instead of always English (US).
- Check Course shows slide and object names instead of internal codes.

**Downloads**
- Windows: the portable zip now runs in true portable mode. Unzip it and run CourseCraft: your settings, recent files and autosaves stay in a `CourseCraftData` folder next to it, so you can carry it on a USB stick. To update, unzip the new version over the old folder. The installer is unchanged.

## 0.6.7

Luca's two animation ideas: groups that animate as one picture and animations on slide masters. Also a dark app icon on macOS, the Windows portable download is back, and the matching question lists open again.

**Animations**
- A group now animates as one picture. An entrance, exit or emphasis on a group moves, zooms, turns, wipes and fades the whole group around its shared box, and overlapping shapes no longer show through each other halfway through a fade. Items inside the group can still have their own animations. Courses made before keep playing as they did. Thanks to Luca.
- Objects on a slide master can now have entrance, exit and emphasis animations, timed on the timeline in Master View. They play from the start of every slide that uses the master, and stay unclickable. Thanks to Luca.

**Questions**
- In the editor's Preview, the "Choose…" lists in matching questions now open. Escape closes only the open list, and the arrow keys move through the list you opened.

**Downloads**
- Windows: a portable download is back (`-portable.zip`). Unzip it and run CourseCraft without installing, handy for trying it out. The installer is still there too.
- macOS: CourseCraft has its own dark app icon when Dark icons are turned on in System Settings (macOS 26 and later).

## 0.6.6

Fixes from using 0.6.5: easier split buttons, no more pile of slide tabs, a layer bar you can always see, and shadows that follow what a shape draws.

**Ribbon**
- Split buttons such as Preview are easier to use: on large buttons the icon runs the action and the label with its arrow opens the menu, and each part lights up on its own when you point at it. Small split buttons have a wider arrow (#17).

**Slide tabs**
- Clicking slides or moving through them with the arrow keys shows them in one temporary tab, in italics, instead of opening a new tab each time. Double-click a slide or its tab, or edit the slide, to keep the tab. When the tabs don't fit, the row scrolls.

**Layers**
- The layer bar above the slide (Base, the layers, + and Base slide: Show, Dim, Hide) is always fully visible and is no longer hidden behind the slide.

**Shapes**
- With Fill turned off, a shape's shadow and glow follow its outline; with no outline either, they are hidden. The settings are kept, so turning Fill back on brings them back. The format panel says why the effect can't be seen.

## 0.6.5

Two new sample courses, redesigned templates, and fixes for triggers, question banks and variable text.

**Sample courses and templates**
- Two new sample courses on the welcome screen: Workplace Safety Basics (tabs, a spot-the-hazard question, a quiz with results) and Feature tour (video with captions, states, motion paths, a map with markers and every question type).
- The Quick Knowledge Check, Lesson, Branching scenario and Blank templates are redesigned with real layouts instead of plain text and buttons.
- The Quick Knowledge Check results slide no longer shows raw variable names to learners.

**Validation**
- Check Course and `validate` now warn when text uses an unknown `%variable%` reference.
- Validation warns when a question bank slide uses a slide master that no longer exists.

**Authoring**
- Button labels on light fills now use dark text so they stay readable and pass contrast checks, on the slide, in Preview and while you type a label.
- The trigger editor no longer saves over a different trigger after Undo or Redo; it tells you the trigger changed instead.
- A question bank slide's master can be changed or cleared, and deleting a master clears it from bank slides.

**Privacy**
- AI error messages now hide API keys that sit next to punctuation, such as in quotes or after a colon.

## 0.6.4

A fix for videos crashing the app on Windows, EMF and WMF clip art, and clearer player settings.

Thanks to LucaFontanot for EMF and WMF clip art and the player settings work (#14 and #15), and to cocoon, who reported the Windows video crash (#16).

**Fixes**
- Playing a video no longer closes the app on Windows (#16).

**Pictures**
- EMF and WMF clip art, from PowerPoint import or Insert › Picture, is kept as vectors.

**Player settings**
- A slide's own player settings no longer silently beat the course settings. Course settings names the slides that change each setting and offers "Use on all slides".
- With the player bar hidden on a slide, Next, Previous and the slide menu are refused everywhere, not only in the player window.

## 0.6.3

More than 150 bug fixes from a review of 0.6.1 and from rebuilding a sample course, and a redesigned Healthy Habits at Work sample course.

**Sample course**
- Healthy Habits at Work, the course that opens on first launch, is rebuilt: a new look with illustrations, voiceover with captions, music, check-your-understanding questions, drag-and-drop sorting, a breathing exercise, a mood check-in, a personal plan and a certificate.

**Animation and timing**
- Moving an object on the timeline also moves its emphasis. Copy Animation keeps an emphasis offset inside the target's time.
- An entrance or exit cut short by the end of the slide now finishes and sends "animation completes". Validation warns when an animation falls outside the object's time.
- PowerPoint import no longer counts the delay of an "After previous" effect twice.
- Overshoot and Elastic easing now play fully on emphasis and motion paths.
- The Fade transition no longer dips to dark at its midpoint.
- Deleting a member of a group no longer leaves a group of one object.

**Reduced motion**
- With reduced motion on, transitions, entrances and exits become a short fade, and emphasis plays one time with no movement.

**Text, paste and fonts**
- Text that plays in by letter now fills in `%variables%`.
- Symbols such as ✕ ✔ ★ ⚠ now draw, from a small bundled symbol font. `validate` warns about characters that no bundled font can draw.
- Change Case handles curly apostrophes and abbreviations such as "e.g.". Change Case and Clear Formatting with an empty selection change nothing.
- A named style with "clear overrides" also clears highlight and shadow.
- A paste mode chosen from Paste ▾ no longer applies to a later Ctrl+V. Use Destination Theme maps a heading font when the destination has only a body font. Paste Special lists Keep Text Only one time, and Paste ▾ marks the default.

**Pictures and questions**
- A picture cut into a shape keeps its crop. Picture fills have a new Fill mode that keeps the picture's proportions.
- Image shapes accept `circle` as a name for `ellipse`.
- A question can have a frame. Its prompt and answers are then laid out inside the frame.

**Editor**
- The ribbon Font box shows Inter for the default font, and font lists mark only one row.
- Escape on a font list closes only that list. The Theme Fonts window closes with its Theme window. Design › Fonts opens the font settings directly.
- The Symbol window keeps its place when its size changes.
- Focus Order shows the base layer and each layer in its own section, and closes when the slide changes under it.
- Inspector tab names are no longer cut to three letters.
- Font Color and Highlight show the current colour under the icon.
- Scale % uses the correct size after a resize elsewhere.
- Picking a gallery effect keeps the Sequence setting. An effect applied to several objects is one undo step. Entrance › Appear from the gallery now works.

**Files and CLI**
- Each untitled window has its own autosave file, so a second window cannot restore or discard the work of the first.
- `render --layer` shows only the named layer. `snapshot-player` "ended" shows the slide at its real end.

**Files, import, export and publish**
- `coursecraft-cli run`, `new` and `pack` write a real `.ccraft` archive, with all media, when the output path ends in `.ccraft` in any letter case. `publish` of a `.ccraft` packs the archive's own media.
- `import-xliff` and `import-questions` refuse an output that is the input course. All three writes keep media, check a `.ccraft` opens again, and replace the old file only when the new one is whole.
- A project folder whose `media` is a link to a folder outside the project is refused. A planted `course.json.ccraft-tmp` link is no longer written through. A case-only rename of a media file no longer leaves two files on a case-sensitive disk.
- A bare `course.json` keeps its web folders when it is opened in the app or in `coursecraft-mcp` and saved as a `.ccraft`. A project folder opened by `coursecraft-mcp` saves only what changed.
- MP4 export no longer fails on a size such as 1200 x 800, and no longer deletes an existing file when an export fails or is cancelled.
- PDF and Word review exports shrink a tall slide picture to fit the page.
- XLIFF import keeps a space typed between two formatted runs and accepts CDATA sections.
- `batch --replace-media` treats `.m4a` as audio and accepts fonts and other files. Packages from courses with the same file name no longer overwrite each other.
- `coursecraft-cli` media folders on Windows use `/` in media names, and a link loop no longer hangs.
- `course.get` with the pointer `/tracking` works. xAPI launch links with an empty `registration` or `activity_id` use the default. SCORM manifests refuse a launch path with a colon.

**Runtime (second review)**
- Nothing runs after an `exit` action, even another trigger on the same event.
- Safe Resume with a lightbox open no longer marks the base slide completed. A lightbox slide keeps its question order.
- A slide cannot open as a lightbox over itself.
- Intersections and the "hidden base" rule are rechecked after a trigger changes a state or a layer.
- Emphasis, trimmed media start, cue points at the trim end, layer media stop and seeks during a slide jump follow the spec.
- Answer review shows dragged objects where the learner dropped them.
- LTI: a failed retry no longer drops a newer result, and a 401 or 403 mid-session turns reporting off.

**Player (second review)**
- A new playback speed applies to media at once.
- Text entry commits on `Tab` and on a screen-reader focus change.
- Inputs and draggable objects on the base layer ignore the learner while a layer with "prevent base clicks" shows. A disabled object cannot be dragged.
- `M` and `C` reach the slide's key triggers when the menu or captions are off. The end card and an open speed list take no slide clicks.
- Scrollbar thumbs move the right way, and scroll panels clip their text boxes.
- Captions from web videos are not drawn two times. Flipped text stays readable, and its shadow and links follow the text.
- Scroll panel thumbs, reveal masks and base markers draw in the right place during transitions, drags and rotation.
- `run_javascript` can read built-in and timer variables. Path hit tests, table border dashes and text link areas match what is drawn. Media file types are found in any letter case.

**Editor (second review)**
- In Edit State, the Format inspector, text panel, Ctrl+B/I/U and the Size and Position panel change the edited state, not the normal state.
- Insert puts tables, inputs, markers, scroll panels, timers, meters and web objects on the selected layer. Controls that cannot work in Master View or Edit State are disabled with a reason.
- Opening another course clears old caches. Import from the Start page leaves the Start page.
- Trigger Editor: timer actions and the Timer Ends event keep separate timers, and pickers reset when the variable or target changes.
- Format and Animation Painter work between duplicated slides. Copy › Duplicate copies all selected objects.
- The ribbon shows "mixed" for mixed font, size, colour and indent. Numbering › Start at changes nothing unless the value changes.
- Emphasis sliders drag smoothly. Multi-selection rotation shows and resets correctly. Theme palette swatches update.
- Button Fill and Border open the right panel. Question Tools › Display and Scoring open the docked panel.
- A single click on a ruler adds no guide. F2 on a question bank slide does nothing. Layer eye toggles reset when the slide changes.
- More dialogs block shortcuts, and more strings are translated. Recent file names are no longer sent through translation.

**Accessibility (second review)**
- `Tab` moves between drop targets while a keyboard drag is held. `Space` on a radio group picks the next option.
- Screen readers no longer reach hidden objects, hidden master objects or the slide behind an open drawer or the end card. The end card reads "Course complete". Disabled inputs are disabled in the web page.
- Focus returns to the object that opened a lightbox, also after a mouse click.
- In the web player, links, glossary terms, draggable objects and scroll panels work by keyboard, and letter and digit keys reach key triggers.
- The player tells the course when focus leaves an object. Slide key triggers do not fire behind the drawer. Review mode is read-only for matching, hotspot and drag questions.
- The focus ring no longer wraps a state badge and covers every line of a wrapped link. The full-screen exit tooltip is translated.

**Hostile input (second review)**
- PPTX colours with non-ASCII text, very large Roman numerals, zip bombs, Lottie files with too much drawing work, very large PPTX tables, long LTI token lifetimes and very low audio rates no longer crash or hang.

**Engine (second review)**
- Text styles, connector frames, merges, state links and slide paste or duplicate now keep the course valid. Delete commands clean up the links they break.
- The theme accent follows the palette. Appear has a 500 ms default. Replace with no match makes no change. Styles apply to lines. A disabled "complete course" trigger does not count as reporting.
- `course.add_font` accepts `.ttc` and `.otc` files.

## 0.6.1

The Download and What's new buttons in the update window now work, plus text and formatting gaps (M39) and two fixes from GitHub issues.

Thanks to apomultimedia70, who reported the Triggers and Layers issues fixed in this release (#11 and #12).

**Text formatting**
- Highlight colour and text shadow for any part of the text, from Home › Font and the Text panel. PowerPoint import brings in highlights and text shadows.
- Clear Formatting removes character formatting from the selection and keeps links.
- Change Case: Sentence case, lowercase, UPPERCASE, Capitalize Each Word and tOGGLE cASE.
- Numbering is a split button: the main part turns numbering on or off, and the ▾ offers seven number styles and Start at.
- Text Direction: Horizontal, Rotate all text 90° and Rotate all text 270°.
- The Format Painter also copies highlight and shadow.

**Insert**
- Slide Number (or Slide Number of Total) at the text cursor, or in a new text box.
- A Symbol window and a Reference window that inserts a variable as `%Name%`.

**Paste and focus order**
- Paste ▾: Use Destination Theme (the default), Keep Source Formatting, Keep Text Only, and Paste Special….
- A Focus Order window sets the Tab order of a slide: move rows up and down or drag them, then OK.

**Theme fonts and size**
- A theme can have a heading font and a body font. Slide titles from layouts use the heading font.
- Design › Fonts ▾ lists font pairs and opens a new Create New Theme Fonts dialog. Font lists show the theme fonts first.
- The Size and Position panel has Scale % and, for pictures, Reset to original size.

**Fixes**
- Triggers panel (issue #11): rows for the selected object are highlighted, and the list scrolls to the first one only while the Triggers tab is open.
- Layers (issue #12): a focused layer now shows only itself and the base slide. Turn on another layer's eye to show it as well.
- Links open in the browser on the desktop: Download and What's new in the update window, Open URL in Preview, and help links.

## 0.6.0

A new animation system: many more entrance, exit and emphasis effects, slide transitions, and live previews while you pick them.

Thanks to LucaFontanot, who designed and built the whole animation system in this release (PR #13).

**Entrance and exit effects**
- 25 entrance and exit effects in four groups (Basic, Subtle, Moderate, Exciting), including Fly, Float, Wipe, Zoom, Bounce, Flip, Swivel, Wheel and Dissolve, with diagonal directions and shape, in/out, spokes and orientation options.
- Effects can scale, turn, tint and reveal objects through shaped masks, and text shrinks smoothly instead of rewrapping.
- Play an entrance or exit as one, by paragraph or letter by letter.
- New easings: Overshoot, Bounce and Elastic.

**Emphasis effects**
- 12 emphasis effects such as Pulse, Grow and shrink, Spin, Shake, Heartbeat, Jump, Blink and Colour pulse, each with its own start, duration and repeat, layered over an entrance or exit.
- The Animation Painter copies an object's animations to other objects, like the Format Painter.
- Timeline bars show strips for each animation.

**Slide transitions**
- 15 slide transitions: Fade, Fade through black, Push, Cover, Uncover, Reveal, Wipe, Split, Zoom, Shape, Clock, Dissolve, Random bars, Blinds and Checkerboard, each with its options.

**Picking and previewing**
- Every gallery tile draws its own effect, looping while you hover it. Effect Options shows directions as a compass and the other options with icons.
- The Animate panel has Entrance, Exit and Emphasis cards with an effect picker (search, Recent, groups), duration in seconds and easing drawn as curves.
- The canvas plays the selected objects' animation in place when you pick an effect or press Preview. Auto-preview turns this off.
- PowerPoint import brings in the matching entrance and exit presets.
- Agents can list every effect with the new `animation.effects` command, and add emphasis with `object.add_emphasis`, `object.set_emphasis`, `object.remove_emphasis` and `object.copy_animation`.

Courses saved by older versions open unchanged, and an unknown effect in a file plays as Fade.

## 0.5.3

Everyday-use fixes for the keyboard, the slide list, the stage, number fields and the ribbon.

**Keyboard and slide list**
- After clicking a slide in the slide list, Up/Down select the previous or next slide (across scenes) and Home/End the first or last. Shift extends the range, and the list scrolls to the slide.
- Delete, the arrow keys, Undo/Redo, Ctrl+A and Ctrl+D no longer act on the course behind the start page, the File page or a dialog.
- Ctrl+A skips locked and hidden objects, and the arrow keys and Delete leave locked objects alone.
- Holding an arrow key to nudge an object is now one undo step.
- Zooming in or out keeps the centre of the view.
- Ctrl+S in a text field now keeps what you typed and saves.
- Cancelling Open… on the start page or File page keeps the page open instead of showing an empty course.
- Help › Welcome with a course open: Course Info, Version History and Manage Fonts work, and Esc goes back.
- File › Check Course opens the problems window with the result.
- Cut, Copy, Duplicate, Move and Paste in the slide list use all selected slides, as one undo step.

**Stage**
- Ctrl+click adds an object to the selection or removes it, and Shift/Ctrl+drag on a selected object moves the selection.
- Clicking one object of a multi-selection selects just that object; dragging still moves them all.
- Dragging the middle of a straight line moves it, and thin lines are easy to click at any zoom.
- Alt+drag shows an outline of the copy, resize handles are easier to hit, and the resize cursor follows the object's rotation.
- Crop works on rotated and flipped pictures.
- Less typing lag in point text and auto-size text boxes, and less lag after edits on busy slides.

**Number fields**
- Typed numbers are kept and drags no longer jump back in Focus order, Draw-from-bank Count, motion path Duration, hotspot markers and region position and size.
- One drag or one typed number is one undo step in text insets, border width, Input max characters, Dial and Slider settings, Scroll panel height, Lottie speed and "Slides viewed – at least N".

**Ribbon, timeline and player**
- Clicking the open ribbon tab no longer collapses the ribbon; double-click it (or Ctrl+F1) instead. Inserting an object no longer expands a collapsed ribbon.
- Ribbon tooltips show the keyboard shortcut, and New Style from Selection always makes a unique name.
- Timeline Show all and Unlock all cover every layer of the slide, as one undo step.
- Smoother slide list, waveforms and state cards, and the web player saves its progress only when it changed.

**Files and translation**
- A failed open of a `.json` course no longer drops the pictures and sounds of the course that was open.
- Saving a `.json` course from the CLI or MCP writes its media to the `media/` folder beside it, and reports an error instead of marking it saved if a file can't be written.
- The translation check counts repeated `%var%` and `{var}` placeholders and finds a placeholder after a lone `%`.
- Changing the slide size with content scaling also scales tiled picture fills.

## 0.5.2

Quick fixes for everyday authoring, an Intel Mac download, and two fixes from user feedback.

- Choosing pictures, video, captions or media files that can't be read now says which file failed and why, instead of doing nothing.
- The Theme window picks fonts with the same font picker as the text panel.
- The Button Tools › On Click tooltip now says what it does.
- Insert › Media › Caption now opens the callout shapes so you can pick and draw one on the slide.
- Opening a `course.json` now loads its pictures, audio and video from the `media/` folder beside it.
- Published web courses now show a loading indicator until the player starts, or a short message if it fails to start.
- Spell check now skips non-English courses and explains this in the Check Spelling window.
- The Windows installer and Linux packages now register `.ccraft` files to open in CourseCraft.
- macOS releases now include an Intel Mac download alongside Apple Silicon.
- Unticking and re-ticking Fill on a shape or button now restores its previous colour instead of resetting to the default.
- Shortening an audio bar on the timeline now crops playback at the bar's end and keeps the waveform at its real time scale.

## 0.5.1

Choose how a course reports completion to the LMS, plus two editor fixes.

**LMS tracking options** (issue #9, thanks to apomultimedia70):
- A new Tracking section in Course Settings, the Publish window and the Course panel. Report completion when the learner has viewed all slides or at least a number of slides, from a quiz result, or both. Completion triggers keep working either way, and existing courses stay triggers-only.
- cmi5 and SCORM packages describe the chosen tracking to the LMS, so the LMS judges completion the same way the course does.
- A reported completion or pass is never lowered by a later attempt, a lower score or a relaunch, in SCORM 2004, cmi5, xAPI and LTI 1.3.
- SCORM 1.2 **Report status as** has two automatic choices. **Automatic (quiz result wins)**, the default, shows a failed quiz as failed even after the course was completed. **Automatic (completion stays)** keeps a completed course completed and still records the quiz score.
- Agents can set tracking with the new `course.set_tracking` command from the CLI and MCP.

**Fixes:**
- Question choices no longer squeeze into a narrow column when the question editor is in a narrow panel.
- Text boxes now resize while you type (one-line boxes grow sideways, wrapping boxes grow downward).

## 0.5.0

A new editor: a tabbed ribbon and panels you can arrange the way you like. Thanks to LucaFontanot, who built it.

**Ribbon and panels:**
- Commands are grouped in ribbon tabs: File, Home, Insert, Slides, Design, Transitions, Animations, View, AI and Help, plus tabs that appear for what you select (drawing, button, picture, video, audio and more). The Slide Master has its own tab.
- A button whose feature isn't built yet is greyed out, and its tooltip says why.
- Slides, Canvas, Timeline, the inspectors, States, Triggers, Variables, Question, Slide Layers and Notes are now panels. Move, tab, split, float or close them; a floating panel can leave the window as its own window. View › Panels reopens a closed panel where it was, and your layout is saved.
- The small ↘ buttons on ribbon groups open the matching settings panel (Text, Size and Position, Shape Style, Grid and Guides) instead of a dialog.
- The welcome screen is now the File tab's Start page, with a thumbnail of each recent course's first slide.
- Theme, transition and animation galleries are in the ribbon.
- Every interface label is ready for translation, with a Language setting in Preferences.

**Updates:**
- On Mac and Linux, **Update and Restart** now installs an update for you. It only happens when you click it, never while you have unsaved work, and closing the prompt during the download cancels it. Downloads are still checked against the published checksums first.
- On Windows, the update prompt gives you the installer to run.

**Downloads:**
- Windows: the installer (`-setup.exe`) only. Portable builds are no longer published; a portable copy is offered the installer when it checks for updates.
- Linux: a new `.AppImage` you can run straight away, alongside the `.tar.gz`.

Built on open-source libraries from the ArtCraft Crafting Apps (DeckCraft): `craft-ui`, `craft-i18n`, `craft-update` and the Craft egui/winit fork (MIT OR Apache-2.0).

## 0.4.6

Text boxes fit their text, and a group can work as one button.

**Point text** (issue #7):
- Click with the Text box tool to place a one-line text box that is only as wide as its text and grows as you type, so labels line up and centre without resizing. Drag to draw a fixed-width box that wraps, as before.
- Turning on Wrap text, dragging the side width handle or choosing Shrink turns it into a wrapping box, in one undo step. Works in the State Editor too, and from the CLI and MCP.

**Grouped buttons** (issue #8, part B):
- Turn on **Act as one button** for a group (or Arrange ▸ Make button from group). Hover, Down, Selected, Visited and Disabled then change on every member together, without flicker as the pointer moves between them.
- A click trigger on the group fires once, Tab stops on the button once with a focus ring around the whole group, Enter and Space activate it, and screen readers announce it as one button. Preview and published courses behave the same.
- Existing triggers on the members are never moved or deleted. Duplicating a slide keeps triggers that use the group.

Courses saved by older versions open, save and publish exactly as before.

## 0.4.5

Groups are easier to work with on the timeline, and the code underneath is tidier.

**Timeline** (part of issue #8):
- A group now shows as a **folder row** above its members. Click the arrow, or double-click the name, to collapse or expand it; this only changes your view, not the course.
- Drag the folder row's bar to move all the members' timing together (snaps to 100 ms, 10 ms with Shift, Escape cancels). It's one undo step.
- The eye and lock on the folder row show, hide, lock or unlock every member at once.

**Under the hood:**
- Media is tracked in one place, so new kinds of media can't be missed when saving, publishing or checking a course.
- Publishing shares media instead of copying it, and the command code is split into smaller files by area. Nothing changes in how CourseCraft works or what it saves.

## 0.4.4

CourseCraft is now much lighter on low-end computers, and it can tell you when an update is out.

**Faster everyday editing** (measured on a 300-slide test course):
- **Undo and redo: 3× faster** (8.8 ms → 2.9 ms), and inserting an interaction and undoing it went from 3.3 ms to 1.2 ms. Each edit now re-checks only what it changed instead of the whole course.
- **Moving between slides with pictures: about 7× faster** (3.3 ms → 0.44 ms). Pictures are decoded at the size they're shown, and the same picture used on many slides is kept in memory only once.
- **Check Spelling's Ignore: about 16× faster** (9.3 ms → 0.56 ms).
- **Published courses and Preview no longer redraw when nothing moves**, so a learner reading a slide uses almost no CPU or battery. They still wake for timers, media, animations and clicks.
- Saving in the background (autosave) no longer pauses the editor; opening and publishing big courses use much less memory; text, shapes and slides are cached instead of redrawn every frame; the published player is smaller.
- New **Performance mode** in Preferences (Auto, Standard, Lite). Lite uses less memory on weak computers and never changes how a published course looks.

**Check for updates** (thanks to aplannersguide for the idea):
- **Help → Check for updates…** shows the new version and what's new in it. CourseCraft can also check quietly once a day; turn that off in Preferences.
- **Download update** picks the right file for your computer, checks it's complete and genuine, and shows it in your Downloads folder. CourseCraft only asks GitHub for the version list and sends nothing about you.
- Each release now includes `SHA256SUMS.txt`.

## 0.4.3

Big courses are now much lighter and faster, and the menus are tidier.

**Faster, lighter editor** (measured on a 300-slide test course):
- **Undo memory: about 250 times smaller.** Each edit used to keep a full copy of the course for undo; now it keeps only what changed. 200 edits used +392 MB before and +1.6 MB now; on a course full of pictures and objects, +1.9 GB before and well under 1 MB now.
- **Editing is faster:** 200 edits took 397 ms before and 278 ms now (2.1 s → 1.1 s on the picture-heavy course), and undo or redo itself is instant.
- **The slide list only draws what you can see.** It used to redraw all 300 thumbnails every frame; now it redraws none while you're just looking, and only the one slide you change. An idle frame takes about a third of the time it did.

**Easier to find things:**
- New **Preview** menu with Preview this slide, **Preview from here** (Cmd+F12 on macOS, Ctrl+F12 elsewhere), Preview selected slides and Preview whole course.
- **File → Import** gathers PowerPoint, course from document, slides from outline, questions from a spreadsheet, translation (XLIFF), media files and fonts; **File → Export** sits next to it.
- Tooltips show the keyboard shortcut for every button and menu item that has one.
- Hovering a greyed-out button tells you why it's unavailable.
- Labels use sentence case everywhere, and each action has one name in every place it appears.

## 0.4.2

An urgent update that fixes ways to lose work, crashes and a wrong LMS result. Please update.

**Your work is safer:**
- **Ctrl+S saves** (Cmd+S on macOS). Ctrl+Shift+S is Save As, Ctrl+O opens and Ctrl+N starts a new course; they're shown in the File menu and in Keyboard shortcuts.
- In the web editor, New, Open, examples, templates and PowerPoint import ask before replacing a course with unsaved changes.
- Opening a `.ccraft` file through the MCP server (for AI agents) keeps its pictures and media, so saving no longer writes the file without them.

**Fixes:**
- **LMS results:** with SCORM 1.2 and a "Report status as" choice, a pass or completion that was already reported is never replaced by a later fail or lower score, in the same session or after resuming.
- Publishing works when a state's picture is empty; Check Course warns about it.
- The editor no longer crashes when inserting an input or interaction on a very small slide, or using Fit to content on a very tall scroll panel, and many similar edge cases are now safe.
- **Last visited slide** no longer bounces between the same two slides.
- Publishing from the web editor no longer freezes the browser tab and shows its progress.

## 0.4.1

**New: change a course's slide size** (thanks to PhilOB). A redesigned **Slide size** dialog has presets for Full HD, HD, 16:10, 4:3, square and portrait, or your own size, with an aspect-ratio lock. Choose **Scale to fit**, **Fill slide** or **Keep as is**, and a live preview shows where the content lands and how many objects would end up outside the slide before you apply. **Use as default for new courses** makes any size the starting size. Resizing now scales everything, including states and the items inside them. Open it from the File or Slide menu, the Course tab, Course settings, or the size shown in the status bar. Check Course warns about any object left completely outside the slide.

**New, small things:**
- The glossary is included in Find and Replace, Spell Check and translation (XLIFF), and can be sorted A to Z.
- **Show all** and **Unlock all** in the timeline and the View menu, each undone in one step.

**Fixes:**
- Reset overrides on a state no longer deletes the items inside it.
- In a published web course, web objects and videos no longer cover the Play button, the menu or the end screen, and keyboard shortcuts wait until the learner starts.
- A pressed button keeps its gradient or picture fill.
- Renaming the state you are editing keeps you in that state.
- The Timer uses a state's text style.
- Items inside a rotated or flipped object are placed, edited and rotated correctly.
- Dragging the seekbar to the end counts as watching the slide, so Next stays unlocked.
- The Seekbar setting is greyed out, with a reason, when the player bar or seekbar is off.

## 0.4.0

**New: rich object states.** States grow from a colour swap into a full second look for an object. Thanks to Noe for the feedback that shaped this.
- **States tab** at the bottom, next to Timeline and Triggers: every state of the selected object as a live thumbnail, side by side. Duplicate, rename and reorder states; renaming a state updates every trigger and question that uses it. Right-click an object → **Edit states…** opens the tab, and the Format panel keeps one compact Initial row.
- **Edit a state right on the canvas.** Pick a state and the normal toolbar and Format panel edit that state instead of the object. A dot marks each property the state changes, with a reset next to it, and Esc steps back out.
- **States can change much more:** fill style and gradients, outline, text style and formatted text, opacity, shadow, glow, crop, picture shape, rotation and flips, as well as the picture and text.
- **Items inside a state:** a state can add its own shapes, pictures, text and paths, such as a speech bubble on hover or a tick mark once visited. Insert, move, resize and edit them on the canvas, or from the **Items in this state** list.
- Find, Check Course and the Media Library now see everything inside states, and states come along when you translate (XLIFF), recolour or publish.
- New example course: `examples/rich-states`.

**New, from contributors** (thanks to Luca):
- **Seekbar behaviour** in Player Settings: Free (as before), Locked, or Locked until the slide's timeline has played once.
- **Play button before a web course starts.** Browsers keep sound off until the learner clicks, so a published web course now opens on its first slide behind a Play button and the first narration is never silent. It works with the mouse, the keyboard and screen readers.

## 0.3.6

**New: a calmer, more consistent editor.** Every dialog, menu, panel and player control was checked against the same 22 rules (readable contrast in light and dark, comfortable click targets, tooltips on every icon and on every greyed-out button, one scroll area per dialog, Esc closes one thing at a time) and fixed until an automated sweep of 61 editor screens and the player found nothing left to fix.

**New: states that do what you expect.** Hover and pressed states now change an object's picture and text, not only a button's colour. A state's picture is chosen with **Choose image…** (or **From project…**) instead of typing a file path, and a picture that isn't in the course is flagged in Check Course. Thanks to Noe for the feedback and the screen recordings.

**New, from tester requests** (thanks to PhilOB):
- **SCORM 1.2 status:** choose what the LMS receives: Passed/Incomplete, Passed/Failed, Completed/Incomplete or Completed/Failed (Automatic keeps today's behaviour).
- **Player bar off:** hide the player bar for the whole course or one slide and use your own buttons; the slide fills the window and the arrow keys don't skip ahead. Check Course warns about a slide with no way forward.
- **Hand pointer** over everything a learner can click in the preview and the published course.
- **Shadow and glow opacity** sliders.

**Preview and player:**
- The preview has a darker backdrop, can be resized from any edge or corner, and has a full-screen mode.
- **Preview this slide** previews only that slide, and **Preview selected slides** is new; at the end a short message offers to replay or close.
- The player's controls have their own space and never cover the slide or a video's subtitles.
- The outline drawer opens inside the player, not at the edge of the screen.
- Clicking a video plays and pauses it.

**Fixes:**
- Thick shape outlines are even all the way round, and pointed corners are no longer cut off; PowerPoint's corner style comes across, and a new **Corners** choice (Sharp, Round, Bevel) sits next to Dash.
- Bold, Italic and Underline show the style of the selected text, not of the letters next to it, and Underline toggles reliably.
- Check Course warns when a slide's states change from its timeline but revisiting keeps the old states (the example courses now reset on revisit).

## 0.3.5

**New: PowerPoint animations come across.** Importing a `.pptx` now brings its entrance and exit animations (Appear, Fly, Fade, Wipe, Zoom, Float), motion paths, effects that start on a click of a shape, and repeats, with their timing and order. Other entrance and exit effects become the closest match and are noted in the import report. Emphasis effects (Spin, Pulse and the like) are not imported yet.

Everything else in this release is bug fixes: 48 of them, found by a new strict test LMS that checks every message a course sends, a reference course that uses every feature, and tests across every part of the editor.

- **LMS reporting:** a SCORM 1.2 course with a certificate slide no longer turns "passed" into "completed"; decimal scores, empty first-launch status, long slide and question ids, and very long session times are reported correctly; the package no longer lists its own manifest; video posters and picture-filled paths are included in the package; xAPI and cmi5 save progress when a lightbox opens or closes and reject broken endpoints and empty tokens.
- **LTI:** scores post to line items with a trailing slash, a launch without score permission is refused cleanly, and a score still waiting when the learner closes the page is sent.
- **Player:** a lightbox over a slide with a video no longer resets the video's cue points, and jumping away from a lightbox no longer flashes the base audio.
- **PowerPoint import:** tables without a style get PowerPoint's thin black grid (tables with an unknown style no longer get one); "Disappear" no longer happens half a second late; grouped and connector shapes keep their animations.
- **Triggers and states:** Move Up and Move Down follow the filtered list; deleting a state that is in use explains why it can't be deleted; state names are checked; empty key-press and JavaScript triggers are refused.
- **Timeline and media:** cue markers can be dragged again; media on question-bank slides counts as used; "Go to" from the media library finds the object; renaming a font family is one Undo step; only `.vtt` caption files are accepted.
- **Editing:** reordering several selected layers keeps their order; pasting triggers between two objects keeps both ends; clicking a History step past a deleted slide selects it; deleting a layer or scene removes triggers that pointed to it; focusing a hidden layer shows it; deleting a master counts the templates using it.
- **Story View, Find and Check Course:** clicking a slide clears an old multi-slide selection (Story View could delete extra slides); arrow keys no longer move behind an open dialog; Find results and Check Course issues leave Story View and Master View and reach question-bank slides; a replacement that is too long is refused before it runs.
- **Files:** a failed Save As keeps the current file; autosave restarts for every newly opened course; deleted versions disappear from Version History at once, and its Delete button is no longer cut off.
- **Checked:** Undo and Redo were tested on all 166 editing commands.

## 0.3.0

A big round of fixes from real testing, much better PowerPoint import, real fonts, and a Windows installer. Thanks to Aurelie for testing so thoroughly and reporting the issues behind most of these fixes.

- **Text formatting:** font size, letter spacing, line spacing and paragraph spacing accept typed and dragged values, for one or many objects, with inline editing open or closed. Text keeps its fonts, colours, sizes, underline, strikethrough and super/subscript while you edit it. Justify really justifies.
- **Fonts:** fonts installed on your computer show in the editor and in a bigger, searchable font picker. Fonts packed in a PowerPoint file are imported. Publishing embeds the fonts a course uses (fonts whose licence forbids embedding are listed instead).
- **Gradients:** any number of colours, reorderable, with hard edges where two colours meet, everywhere: canvas, preview, thumbnails and the published course.
- **Animations and timeline:** exit animations play with a slide transition; exit effects are named as exits (Fly out, Fade out…); dragging the playhead shows the slide at that moment; the timeline plays to the end of the slide after a video ends (the video holds its last frame); the timeline scroll bar no longer covers the end of a bar.
- **Shapes and lines:** the drag preview shows the real shape; "Fill" and "Outline" are ticked switches; dashes and dots have adjustable length and gap; pattern fills.
- **PowerPoint import:** grouped shapes, pictures and cropped pictures, picture fills, theme colours, slide backgrounds, master and layout content, bullets and numbering, text margins, no-wrap text, exact line spacing, 4:3 and portrait slides, custom shapes, tables and video. A built-in comparison test checks every slide of a reference deck against PowerPoint's own pictures.
- **Editing:** Insert ▸ Interaction and other dialogs open full size every time; Paint copies a format (Esc or a click on empty canvas cancels); the preview closes with a click outside or Esc, and editor shortcuts no longer change the course behind it; the question editor is also in the right panel; a layer can show the base slide normally, dimmed or hidden; deleting a slide keeps your place in the list; the Spacebar no longer starts the timeline while you type.
- **Player:** at the end of a slide the Pause button shows Play and replays the slide, instead of a second Replay button.
- **Video:** selecting a video no longer freezes or crashes the app on Windows; a video that cannot be decoded shows a placeholder.
- **Windows:** a real installer (Start menu entry and uninstall), alongside the portable `.exe`.
- **Also fixed:** Find and Replace with built-in variables, Version History for `course.json` projects, inserting library templates with links or similar media names, headless MCP save keeping media, "Start over" playback speed on the web, and the web editor saving unused media.

## 0.2.5

Fixes from a full code review, faster everywhere, and new features: resume on the web, desktop playback speed, a shared template library, and open, save and publish in the web editor.

- **No more lost work:** saving through an AI agent (MCP or the control server) keeps a project's media; Ctrl+S on a plain `course.json` writes JSON instead of breaking the file; folder projects keep media whose names differ only by upper and lower case.
- **No more crashes:** fixed crashes from a ring progress meter with a zoom animation, pasting a copy bigger than the slide, dragging the end of a timeline bar near the end, very tall scroll panels, a freeze on a huge slide duration, and a damaged `.ccraft` that asks for huge memory. Slide durations and object sizes now have sensible limits.
- **Windows:** videos whose video track is not the first stream now open.
- **Import and editing:** PowerPoint and Word import keep `&`, `<` and `>`; Find and Replace keeps subscript, strikethrough, spacing and font; replacing text near a `%` no longer breaks a `%variable%`; shortcuts like Ctrl+Z act on your typing while you type; objects on question-bank slides can be deleted; duplicating slides with scroll panels or drag targets works; clicking a path point no longer moves it.
- **Player:** Retry Quiz, Review Quiz and Exit Review close an open lightbox; a resumed course runs the leave steps of the slide it resumed on; a warning when a timer is longer than its slide.
- **LMS and LTI:** a pass is no longer overwritten by a later fail; the LTI server refuses cross-site score posts, keeps working through platform key changes, and ties logins to the browser.
- **Faster:** fewer repeated checks per edit, a lighter runtime, less copying when saving, opening and autosaving, and the LTI server caches files and supports video seeking in Safari.
- **New:** courses published to Web remember where the learner stopped (with a "Start over" option); the desktop preview has playback speed; long documents for AI are read in parts instead of being cut; save templates to "My library" and use them in any course; the web editor can open, save and publish.

## 0.2.4

Everyday speed and fewer clicks.

- **Faster editor:** big courses stay smooth; the accessibility check runs once you pause; saving and publishing use much less memory.
- **Rename in place:** double-click a slide title or a timeline object name (or press F2). Timeline durations show in seconds.
- **Publish loop:** Publish remembers your last settings, finishes instantly, and has "Open in browser" to preview the result.
- **Triggers:** new triggers start on the selected object; double-click a trigger to edit it; Esc cancels and Cmd+Enter saves; filter and group the list.
- **Canvas:** Alt-drag duplicates, Shift-drag keeps one axis, Space-drag pans, and Cmd+B/I/U work while typing. Set animation, outline, opacity and font on many objects at once. Fixed: changing the fill of several buttons no longer removes their gradient.
- **Smaller web player:** about 30% smaller (3.3 MB gzipped), starts faster, and loads the next slide's pictures early. The browser console stays quiet unless the address has `?debug=1`.
- **Small fixes:** drop a `.ccraft` file to open it; one-click Hover / Selected / Visited / Disabled states; Enter adds a variable; double-click a media row to insert it; a note when an SVG has text; a note when old undo steps are dropped; `coursecraft-cli simulate --strict`, plainer `validate` errors, and `publish` finds the built player on its own.
- **Checked by two stress-test passes:** fixed Undo after Publish (remembering the publish standard no longer adds an Undo step), Cmd+B with only a caret, the state preset buttons shifting under the mouse, a rename box left open after deleting its slide, the preview server waiting on a stuck browser, and the command line picking a half-built player folder.

## 0.2.3

Share courses on any website, start from a template, give learners a second try, branch on variables, and time slides to narration. Also a fix so published courses load in SCORM Cloud.

- **Publish to Web:** File ▸ Publish has a "Web (any website, no LMS)" option (and `--standard web` in the command line). Upload the folder to any web server; results are not reported to an LMS.
- **Starter templates:** the welcome screen offers Blank, Quick Knowledge Check, Linear Lesson and Branching Scenario.
- **Lock and hide are saved:** locked and hidden objects, guides, rulers and the grid stay as you left them when you reopen a course. Hidden objects are hidden only in the editor; learners still see them.
- **Try Again layer:** a question with more than one attempt can show a Try Again layer after a wrong answer; its button clears the answer so the learner can try again. Add it with one click in the question panel.
- **Safe resume:** coming back to a question you already answered shows its feedback layer again, so its Continue button is always there.
- **Variables compared to variables:** set a variable from another variable, or compare two variables in a condition. Text checks can ignore upper and lower case.
- **More jumps:** jump to the last slide the learner visited, or to the first slide of a scene.
- **Waveforms and cue points:** audio on the timeline shows its waveform. Press C to drop a named cue point at the playhead; objects snap to cues, and a trigger can fire at a cue, so moving the cue retimes the trigger.

**Fixes**
- Published courses load in LMSs that protect course files with sign-in cookies, such as SCORM Cloud. Before, the player showed "failed to fetch course.json: HTTP 403".

## 0.2.2

Clearer everyday editing: named undo steps with a History panel, equal-spacing guides, problems marked on triggers, and live variables in Preview.

- **Undo history:** Undo and Redo in the Edit menu name the step ("Undo Set Fill Style"), and Edit ▸ History… lists every step; click one to go straight back to it.
- **Equal-spacing guides:** while you drag an object, guides show when its gap to a neighbour matches the other gaps in the row or column, with the gap in pixels, and it snaps into place.
- **Problems on triggers:** the Triggers tab marks a trigger that can't work (for example, it uses an object you deleted) with a warning and the reason, and says how many need attention.
- **Live variables in Preview:** a Variables panel (F3) in the preview shows every variable's value as it changes, so you can see why a branch went one way.

**Fixes**
- Opening "Correct when" on a Freeform question no longer crashes the editor.
- A click that closes a menu over the slide list or the course map no longer also switches the slide.
- Cmd+Shift+Z (Ctrl+Shift+Z on Windows and Linux) redoes; it used to undo.
- Insert ▸ Question ▸ Freeform works when the course's first variable is true/false or text.

## 0.2.1

A new sample course that shows off every feature, and the fixes we found by building it.

- **Healthy Habits at Work:** a new sample course opens behind the welcome screen on a fresh launch and is first under Explore an example. Its 36 slides use every feature: narration with objects timed to the spoken words (also inside layers), a video with cue points, a Lottie animation, all 12 question types, a question bank with a random draw, every ready-made interaction, layers, states, a slide template, a custom font, background music and a certificate.
- **Animations work again:** what you pick in the Animations panel is now saved, so entrances and exits play, and the timeline's Play button shows them on the slide.
- **Audio and video play by themselves:** media you place starts with the slide, like narration, and a slide shorter than its sound or video grows to fit. A long sound starts from the beginning on the next Play, and scrubbing back works.
- **Faster typing:** typing in long text with spell check on is fast again (it took most of a second per key in 0.2.0). The editor also stops redrawing while idle, and the slide list draws only the thumbnails you can see.
- **Quick preview:** F12 previews the current slide and Shift+F12 previews from the start.
- **Scenes:** each scene in the slide list has a + button for a new slide in that scene, and New Scene starts with a slide of its own.

**Fixes**
- Deleting an object that has triggers works: its triggers go with it, the status bar says how many, and one Undo brings everything back. Deleting a layer also removes the triggers that show it.
- Speaker notes typed in the Slide tab are saved.
- Saving keeps the course's background music and any media used only by question-bank slides.
- The player's outline drawer no longer draws scrolled rows over its header and tabs, and its rows ignore clicks while it slides in. On the web, the screen-reader layer no longer drifts away from the rows it describes.
- Choosing a value that is already set no longer adds an Undo step that does nothing.
- Flip cards have readable text on both sides with any theme colour, and process-step labels are centred under their circles.
- A click on a menu or popup no longer also clicks what lies underneath. Picking "Radial gradient" from the Fill type menu in a smaller window used to select the slide layer under the menu too: the layer's content appeared over the slide and the panel jumped to the Slide tab. A click that closes a menu now only closes it, and the same fix covers the canvas, rulers and timeline.
- Picture fill: choosing Picture when the course has no pictures opens the file picker, and the Image menu always offers "Choose a file…". The chosen picture fills the shape or button; it is no longer placed as a separate picture. The menu lists only pictures, not audio or video, and cancelling the file picker leaves the fill as it was.
- Gradient colours are labelled Colour 1, Colour 2 and so on, with "Add colour", and each row fits inside the panel (its position and remove button used to run off the edge).
- Radio group options fit inside the Format panel. One option row was wider than the panel and pushed every field below it past the edge.
- The timeline ruler labels every 1, 2, 5 or 10 seconds as space allows, so labels on a long slide no longer overlap.
- The colour field for an object state is wide enough to show the whole colour code.

## 0.2.0

Everyday authoring: fonts, pictures, colours, spelling and ready-made interactions.

- **Your own fonts:** use any font installed on your computer. It is copied into the course so it publishes with it, with a note when the font's maker restricts embedding.
- **Paste pictures:** Cmd/Ctrl+V pastes a screenshot straight onto the slide. Copy and paste now also works with other apps.
- **Eyedropper:** pick any colour from the screen in every colour picker.
- **Spell check:** misspelled words are underlined as you type, with suggestions on right-click. Edit ▸ Check Spelling (F7) checks the whole course, and words you add are remembered.
- **Interactions gallery:** Insert ▸ Interaction shows ready-made, editable interactions, including six new ones: flip cards, hotspot reveal, process steps, timeline, reveal grid and scenario choice.

## 0.1.2

- CourseCraft has an app icon: a "C" around a play button, in the ArtCraft family style. It shows in the Mac Dock and Finder, on the Windows .exe and taskbar, and on the Linux window.

## 0.1.1

The first release with downloads. The v0.1.0 tag never finished building, so its fixes are included here too.

**Cleaner layout**
- Dialogs open centred below the toolbar, stay on screen, and scroll when the window is small, with their action buttons always visible.
- Form fields in dialogs line up, and labels in the properties panel show in full.
- Fixed controls running past the properties panel's edge, timeline names running into their icons, and other overlaps and margins.
- An automatic check now catches overlapping or cut-off text, off-screen dialogs and clipped buttons at three window sizes, in dark and light.

**Builds**
- The Mac download is built on a current macOS build machine.

## 0.1.0 (first public release)

The first public release. CourseCraft is early: it is tested with automated tests and local mock servers, not yet certified against commercial LMSs. Try a package in your LMS before relying on it.

**Build courses**
- A visual editor for slides, scenes, layers, states, triggers, variables, timelines and animation, on macOS (Apple Silicon), Windows and Linux (less tested), and in the browser.
- Text, shapes, images, audio, video, web objects, timers, sliders, dials, scrolling panels, markers, progress meters, Lottie animations and motion paths.
- Slide masters, layouts, templates, format painter, slide size, named text styles and a theme palette.
- PowerPoint import, Word and PDF review exports, MP4 export, and XLIFF translation.
- Quizzes: twelve question types, question banks, results slides, retry and review. Questions can be imported from a CSV file.

**Learner player**
- Navigation modes, playback speed, full screen, captions, transcripts, glossary and resources, and keyboard and screen-reader use.

**Publish**
- SCORM 1.2, SCORM 2004 4th edition, cmi5, xAPI and LTI 1.3, with validation and accessibility checks first.

**Your files**
- Safe saving, version history, and project folders that work with git.

**Automation and AI**
- Every editing action is a command you can run from the command line, scripts, batch jobs or an AI agent (MCP). Optional AI that you bring yourself: off by default, never required.

**Feedback**
- Help → Report a Problem opens a pre-filled GitHub issue in your browser. Nothing is sent automatically.
