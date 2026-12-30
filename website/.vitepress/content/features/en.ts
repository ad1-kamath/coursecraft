import type { CompareNames, Verdict } from './compare'

interface Item { name: string; text: string }
interface Picture { name: string; alt: string; caption: string }
interface Chapter { id: string; name: string; title: string; text: string; media: Picture[]; items: Item[] }

export interface Features {
  title: string
  text: string
  contents: string
  play: string
  pause: string
  chapters: Chapter[]
  compare: {
    name: string
    title: string
    text: string
    feature: string
    columns: [string, string, string, string]
    verdicts: Record<Verdict, string>
    groups: CompareNames
    note: string
    correct: string
  }
}

export const en: Features = {
  title: 'Everything in the box',
  text: 'All of it is free and works on your own computer. The pictures and films show the app itself, editing the feature tour course that comes with its source.',
  contents: 'On this page',
  play: 'Play the film',
  pause: 'Pause the film',
  chapters: [
    {
      id: 'timeline', name: 'Timeline', title: 'The timeline plays on the slide you are editing',
      text: 'Press play and the slide runs where you work, with its animations, sound and video. Drag the playhead to see any moment, move a bar, play it again. No preview window to wait for.',
      media: [{ name: 'timeline', alt: 'The playhead moves along the timeline while the slide above it animates, then a bar is dragged to an earlier start', caption: 'Drag the playhead, start the button earlier, play.' }],
      items: [
        { name: 'Cue points', text: 'Press C while the slide plays to mark a moment, then align objects to it.' },
        { name: 'Paragraph by paragraph', text: 'Open a text on the timeline and give each paragraph its own start.' },
        { name: 'Synced to the voice', text: 'Match texts and bullets to the words of the narration, and they appear when they are spoken.' },
        { name: 'Layers and masters too', text: 'Every layer and every slide master has a timeline of its own.' },
        { name: 'Many at once', text: 'Select several bars and move them together. They snap to cues and to each other. Or start them one after another in one step.' },
        { name: 'Fit to longest', text: 'Set the slide’s length to its last object or the end of its narration.' },
      ],
    },
    {
      id: 'motion', name: 'Animation', title: 'See the effect before you choose it',
      text: 'Hover over an effect and the object on your slide plays it. There are 26 ways to come in, each of them also a way to leave, 12 ways to draw attention and 15 slide transitions.',
      media: [
        { name: 'effects', alt: 'The pointer moves over the entrance effects and the Next button on the slide plays each one', caption: 'Each effect plays on the selected button as the pointer passes.' },
        { name: 'path', alt: 'A curved path is drawn by hand on the slide and a star travels along it', caption: 'Draw a path by hand and the star follows it.' },
      ],
      items: [
        { name: 'Text in motion', text: 'As one, paragraph by paragraph or letter by letter.' },
        { name: 'Motion paths', text: 'Turn the object along the path, reverse it, or bring it back to where it started.' },
        { name: 'On a trigger', text: 'Start a path or an emphasis when the learner clicks, answers or reaches a value.' },
        { name: 'Animation Painter', text: 'Copy the animations of one object to others.' },
        { name: 'Smooth states', text: 'Size, rotation, colour and opacity ease from one state to the next.' },
      ],
    },
    {
      id: 'interactivity', name: 'Interactivity', title: 'Logic you can read, and question',
      text: 'A trigger is a sentence: show this layer when the learner clicks that card. When one doesn’t do what you expected, the Why? panel lists what ran, what was skipped and the value that decided it.',
      media: [
        { name: 'why', alt: 'Cards are clicked in the preview and the Why? panel lists the triggers that ran and those that were skipped', caption: 'Every click explained, including the triggers that did not run.' },
        { name: 'states', alt: 'The States panel shows a card at rest, on hover, visited and selected', caption: 'All the states of a card, side by side.' },
      ],
      items: [
        { name: 'Layers', text: 'Feedback, hints and whole scenes that wait until a trigger calls them.' },
        { name: 'States', text: 'Hover, pressed, visited, selected and your own, each with its own text, pictures and colours.' },
        { name: 'Variables', text: 'Yours, plus 44 built in for scores, progress, time and the learner.' },
        { name: 'Conditions', text: 'Run a trigger only when they hold, and let CourseCraft warn you about logic that can’t work.' },
        { name: 'Components', text: 'Change the original and every copy in the course follows.' },
      ],
    },
    {
      id: 'insert', name: 'Insert', title: 'Put almost anything on a slide',
      text: 'Start from twelve interactions that already work and change everything about them, or build your own from the pieces.',
      media: [
        { name: 'interactions', alt: 'The Insert interaction window with tabs, accordion, flip cards, timeline and eight more', caption: 'Tabs, flip cards, process steps, scenario choices and more, ready to edit.' },
        { name: 'charts', alt: 'A column chart selected on a slide, with its options in the Properties panel', caption: 'Seven kinds of chart, with data you can paste from a spreadsheet.' },
      ],
      items: [
        { name: 'Icons and shapes', text: '2,171 icons to search by name, and shapes you can recolour and reshape.' },
        { name: 'Pictures', text: '18 frames, crop, recolour, zoom, glow, reflection, soft edges and 3-D. EMF and WMF clip art stays sharp.' },
        { name: 'Tables', text: 'Nine styles that follow the theme, with borders and shading.' },
        { name: 'Controls', text: 'Buttons, sliders, dials, hotspots, markers, text fields, timers and meters.' },
        { name: 'From elsewhere', text: 'Lottie animations, YouTube, Vimeo, web pages and PDF files.' },
      ],
    },
    {
      id: 'design', name: 'Design', title: 'One theme, the whole course',
      text: 'Point at a theme and your slide wears it at once. Choose it and every slide, chart and button follows.',
      media: [{ name: 'themes', alt: 'The pointer moves over the themes and the slide changes colours each time', caption: 'Pointing at a theme shows it on the slide, before you apply it.' }],
      items: [
        { name: 'Slide masters', text: 'Layouts, placeholders and working buttons that carry to every slide using them.' },
        { name: 'Twenty slide designs', text: 'Titles, sections, pictures, quotes and steps, drawn from your theme.' },
        { name: 'Theme packs', text: 'Colours, fonts and designs in one file you can share. Six are included.' },
        { name: 'Your player', text: 'Choose its layout, colours, menu, glossary and labels beside a live preview.' },
        { name: 'Any size', text: 'Widescreen, square, portrait or your own. The content is fitted for you.' },
        { name: 'Layered effects', text: 'Blend modes, blurred backdrops and several shadows on one object.' },
      ],
    },
    {
      id: 'quiz', name: 'Questions', title: 'Fourteen kinds of question',
      text: 'Write a question as a form or straight on the slide. Any slide you have already designed can become a graded question.',
      media: [{ name: 'questions', alt: 'A multiple choice question on the slide, with its answers, feedback and scoring in the Question panel', caption: 'The question on the slide, and its answers and scoring beside it.' }],
      items: [
        { name: 'Every common type', text: 'Choice, true or false, matching, sequence, word bank, numeric, hotspot, drag and drop, essay and more.' },
        { name: 'Question banks', text: 'Draw some questions at random, so no two attempts are the same.' },
        { name: 'Scoring', text: 'Points by question or by choice, negative ones included. Set them on many questions at once.' },
        { name: 'Feedback', text: 'By question or by answer, with text, pictures and sound.' },
        { name: 'From a spreadsheet', text: 'Import a list of questions instead of typing them in.' },
        { name: 'Results and certificate', text: 'Slides that show the score, and a certificate for those who pass.' },
      ],
    },
    {
      id: 'sound', name: 'Sound and video', title: 'Cut the video where it plays',
      text: 'Split a clip at the playhead, pick the part you don’t want and remove it. The file on your disk stays as it was, so you can bring the part back.',
      media: [{ name: 'cut', alt: 'A video is split in two places on the timeline, the part in the middle is removed and the slide plays without it', caption: 'Two splits, one click on the middle, and it is gone.' }],
      items: [
        { name: 'Voices without the cloud', text: 'Turn text into narration with the Kokoro voice or your computer’s own. Both work offline.' },
        { name: 'Transcription on your computer', text: 'Speech becomes text without leaving your machine, once the model is downloaded.' },
        { name: 'Captions', text: 'Fill them from the transcript, then correct them against the sound.' },
        { name: 'Record', text: 'Your microphone or webcam, straight onto the slide.' },
        { name: 'Questions inside a video', text: 'Pause at a point, ask, and go on when the learner has answered.' },
        { name: 'Background sound', text: 'Music that lowers itself while the narration speaks.' },
      ],
    },
    {
      id: 'languages', name: 'Languages', title: 'One course, every language',
      text: 'Keep all the translations in the same course. The slides show each one in place, and learners choose theirs.',
      media: [{ name: 'translations', alt: 'The Translations window over a slide shown in Italian, with the texts still to translate', caption: 'The slide in Italian, with a list of what is still to translate.' }],
      items: [
        { name: 'XLIFF', text: 'Send the texts to a translator and bring them back into the course.' },
        { name: 'With your own AI', text: 'Get a first draft from the provider or local model you chose, then review it.' },
        { name: 'The editor too', text: 'English and 26 more languages, with Arabic and Urdu laid out from right to left.' },
        { name: 'The learner’s buttons', text: 'Next, Submit and every other word of the player, in 29 languages.' },
      ],
    },
    {
      id: 'check', name: 'Checks', title: 'Find the problem before learners do',
      text: 'CourseCraft looks for broken logic, missing media and accessibility problems while you work, and takes you to each one.',
      media: [{ name: 'check', alt: 'The Check course window with its list of accessibility notes and how to fix each', caption: 'Each note says which guideline it is about and how to fix it.' }],
      items: [
        { name: 'Accessibility', text: 'Contrast, alternative text, focus order and more, checked against WCAG. Many findings are fixed with one click.' },
        { name: 'Test course', text: 'Plays the course by itself: one learner passes, one fails, one leaves and comes back.' },
        { name: 'LMS panel', text: 'See what the course would tell an LMS, without uploading it.' },
        { name: 'Course report', text: 'What to fix, what to look at and what is fine, in a file you can share.' },
        { name: 'Every screen', text: 'Preview at desktop, tablet and phone size, upright or sideways. A phone view can stay open beside the slide.' },
        { name: 'For review', text: 'One HTML file for reviewers. They pin comments on the slides and you merge them back.' },
      ],
    },
    {
      id: 'publish', name: 'Publishing', title: 'One course, every place it has to go',
      text: 'Publish for an LMS as SCORM 1.2, SCORM 2004, cmi5, xAPI or LTI 1.3. The same course also becomes a website, an MP4 video, a Word document or a PDF.',
      media: [
        { name: 'publish', alt: 'The Publish course window with web, video, Word, PDF and LMS', caption: 'Choose where it goes and what counts as completed.' },
        { name: 'player', alt: 'The Player window with layouts and a live preview', caption: 'Choose the player your learners see, beside a live preview of it.' },
      ],
      items: [
        { name: 'Completion', text: 'By slides seen, quiz result, a variable or a trigger, alone or together.' },
        { name: 'Resume', text: 'Learners can pick up where they stopped.' },
        { name: 'Keyboard and screen readers', text: 'The player works with both.' },
        { name: 'Works offline', text: 'A published course that goes on without a connection.' },
        { name: 'Common Cartridge', text: 'For learning platforms that import whole courses.' },
      ],
    },
    {
      id: 'work', name: 'Your way of working', title: 'Fast by hand, faster by script',
      text: 'Everything the editor does is a command with a name. Type it, script it over a hundred courses, or hand it to an AI agent.',
      media: [
        { name: 'search', alt: 'The command search with slides, commands and panels in one list', caption: 'Ctrl+K finds commands, panels and slides.' },
        { name: 'map', alt: 'The Course Map with the scenes of the course and their slides', caption: 'The Course Map shows every scene and where each slide leads.' },
      ],
      items: [
        { name: 'Import', text: 'PowerPoint, Word and SCORM packages, turned into slides you can edit.' },
        { name: 'Git', text: 'Keep a course as a folder of text and media, and read the changes in plain words.' },
        { name: 'Command line and MCP', text: 'Build, check, test and publish without opening the editor.' },
        { name: 'Your own AI, or none', text: 'Off by default. Connect a provider you choose or a model on your computer.' },
        { name: 'Version history', text: 'Earlier saves are kept, and autosave never touches your file.' },
        { name: 'Guided lessons', text: 'Four short lessons inside the editor: a slide, a quiz, a layer, publishing.' },
      ],
    },
  ],
  compare: {
    name: 'Comparison',
    title: 'Next to the alternatives',
    text: 'We read the public documentation of the best-known tools and grouped them by kind. The last part of the table is what they have and CourseCraft doesn’t, for now.',
    feature: 'Feature',
    columns: ['CourseCraft', 'Paid desktop tools', 'Online tools', 'Other open-source tools'],
    verdicts: { yes: 'Yes', most: 'Most', some: 'Some', no: 'No', unknown: 'None found' },
    groups: {
      own: {
        title: 'Yours to keep',
        rows: { free: 'Free, with no subscription', systems: 'A desktop app for macOS, Windows and Linux', offline: 'Create courses offline', file: 'Projects in an open text format' },
      },
      build: {
        title: 'Building slides',
        rows: {
          timeline: 'A timeline that plays on the slide', split: 'Split and cut clips on the slide’s timeline', logic: 'Layers, states, variables and triggers', why: 'An explanation of why a trigger didn’t run',
          effects: 'Entrance, exit and emphasis effects', paths: 'Motion paths', charts: 'Charts with editable data', banks: 'Question banks', linked: 'Components whose copies follow the original',
        },
      },
      speak: {
        title: 'Voice, languages and access',
        rows: {
          narration: 'Narration from text', offlineVoice: 'Narration from text, offline', captions: 'Captions from speech', transcription: 'Transcription on your own computer',
          languages: 'Several languages in one course', xliff: 'Translation with XLIFF files', accessibility: 'Accessibility checker',
        },
      },
      publish: {
        title: 'Publishing',
        rows: {
          scorm: 'SCORM', xapi: 'xAPI', cmi5: 'cmi5', lti: 'LTI', video: 'MP4 video', paper: 'Word or PDF', back: 'A SCORM package back into editable slides',
        },
      },
      automate: {
        title: 'Automation and AI',
        rows: { script: 'Command line or API', agent: 'Course editing by AI agents, through MCP', model: 'Your own AI provider or a local model' },
      },
      missing: {
        title: 'What CourseCraft doesn’t have, for now',
        rows: {
          stock: 'A library of stock pictures and characters', recording: 'Screen recording and software simulations', panorama: '360° pictures', review: 'Online review on a hosted service', together: 'Several authors in one course at the same time', support: 'Paid support',
        },
      },
    },
    note: 'Checked in December 2026. “Most” and “Some” count the tools in the group, so one of them may do more or less than the group. “None found” means their documentation doesn’t mention it, not that it can’t be done. CourseCraft is early software and is not yet certified with commercial LMSs.',
    correct: 'Tell us if something is wrong',
  },
}
