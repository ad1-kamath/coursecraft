export interface DocsLink { path: string; title: string }

/** The documentation's menu, and the order of its previous and next links. */
export const DOCS: { title: string; pages: DocsLink[] }[] = [
  {
    title: 'Start here',
    pages: [
      { path: '/docs/', title: 'Introduction' },
      { path: '/docs/start/courses', title: 'What a course is made of' },
      { path: '/docs/start/window', title: 'A tour of the window' },
      { path: '/docs/start/first-course', title: 'Make your first course' },
      { path: '/docs/start/tutorials', title: 'Guided lessons in the app' },
      { path: '/docs/start/words', title: 'Words you’ll meet' },
    ],
  },
  {
    title: 'Installation',
    pages: [
      { path: '/docs/install/', title: 'Before you install' },
      { path: '/docs/install/macos', title: 'macOS' },
      { path: '/docs/install/windows', title: 'Windows' },
      { path: '/docs/install/linux', title: 'Linux' },
      { path: '/docs/install/update', title: 'Update' },
      { path: '/docs/install/troubleshooting', title: 'If it doesn’t start' },
    ],
  },
  {
    title: 'Files',
    pages: [
      { path: '/docs/files/save', title: 'New, open and save' },
      { path: '/docs/files/versions', title: 'Autosave and earlier versions' },
      { path: '/docs/files/import-powerpoint', title: 'Bring in a PowerPoint' },
      { path: '/docs/files/import-courses', title: 'Bring in an existing course' },
      { path: '/docs/files/preferences', title: 'Preferences' },
    ],
  },
  {
    title: 'Slides and scenes',
    pages: [
      { path: '/docs/slides/course-map', title: 'Scenes and the Course Map' },
      { path: '/docs/slides/add', title: 'Add and arrange slides' },
      { path: '/docs/slides/designs', title: 'Slide designs and templates' },
      { path: '/docs/slides/themes', title: 'Themes, colours and fonts' },
      { path: '/docs/slides/settings', title: 'Slide size, background and settings' },
      { path: '/docs/slides/masters', title: 'Slide masters and layouts' },
      { path: '/docs/slides/components', title: 'Components' },
    ],
  },
  {
    title: 'Text and objects',
    pages: [
      { path: '/docs/objects/select', title: 'Select, move and arrange' },
      { path: '/docs/objects/text', title: 'Text boxes and formatting' },
      { path: '/docs/objects/paragraphs', title: 'Lists and paragraphs' },
      { path: '/docs/objects/special-text', title: 'Links, symbols and values in text' },
      { path: '/docs/objects/spelling', title: 'Spelling, find and replace' },
      { path: '/docs/objects/shapes', title: 'Shapes' },
      { path: '/docs/objects/pictures', title: 'Pictures' },
      { path: '/docs/objects/icons', title: 'Icons' },
      { path: '/docs/objects/effects', title: 'Shadows, 3-D and other effects' },
      { path: '/docs/objects/tables', title: 'Tables' },
      { path: '/docs/objects/charts', title: 'Charts' },
    ],
  },
  {
    title: 'Sound and video',
    pages: [
      { path: '/docs/media/audio', title: 'Add sound' },
      { path: '/docs/media/record', title: 'Record your voice or webcam' },
      { path: '/docs/media/narration', title: 'Narration from text' },
      { path: '/docs/media/video', title: 'Add video' },
      { path: '/docs/media/edit', title: 'Cut sound and video' },
      { path: '/docs/media/captions', title: 'Captions' },
      { path: '/docs/media/web', title: 'Web pages and Lottie animations' },
      { path: '/docs/media/library', title: 'The media library' },
    ],
  },
  {
    title: 'Movement',
    pages: [
      { path: '/docs/motion/timeline', title: 'The timeline' },
      { path: '/docs/motion/animations', title: 'Animate objects' },
      { path: '/docs/motion/paths', title: 'Motion paths' },
      { path: '/docs/motion/transitions', title: 'Slide transitions' },
      { path: '/docs/motion/sync', title: 'Match movement to a voice' },
    ],
  },
  {
    title: 'Interactions',
    pages: [
      { path: '/docs/interact/triggers', title: 'How triggers work' },
      { path: '/docs/interact/reference', title: 'Every action, event and condition' },
      { path: '/docs/interact/buttons', title: 'Buttons' },
      { path: '/docs/interact/states', title: 'States' },
      { path: '/docs/interact/layers', title: 'Layers' },
      { path: '/docs/interact/variables', title: 'Variables' },
      { path: '/docs/interact/hotspots', title: 'Hotspots, markers and spotlights' },
      { path: '/docs/interact/inputs', title: 'Typing, ticking and sliding' },
      { path: '/docs/interact/drag-and-drop', title: 'Drag and drop' },
      { path: '/docs/interact/panels', title: 'Scrolling panels, timers and meters' },
      { path: '/docs/interact/ready-made', title: 'Ready-made interactions' },
      { path: '/docs/interact/javascript', title: 'JavaScript' },
    ],
  },
  {
    title: 'Questions and quizzes',
    pages: [
      { path: '/docs/questions/add', title: 'Add a question' },
      { path: '/docs/questions/kinds', title: 'Every kind of question' },
      { path: '/docs/questions/feedback', title: 'Feedback' },
      { path: '/docs/questions/scoring', title: 'Points, attempts and time' },
      { path: '/docs/questions/banks', title: 'Question banks' },
      { path: '/docs/questions/results', title: 'Results and certificates' },
      { path: '/docs/questions/custom', title: 'Questions of your own design' },
      { path: '/docs/questions/import', title: 'Questions from a spreadsheet' },
    ],
  },
  {
    title: 'The player',
    pages: [
      { path: '/docs/player/look', title: 'Layout and colours' },
      { path: '/docs/player/menu', title: 'The menu' },
      { path: '/docs/player/navigation', title: 'How learners move' },
      { path: '/docs/player/resources', title: 'Resources, glossary and notes' },
      { path: '/docs/player/learners', title: 'Settings for the learner' },
      { path: '/docs/player/labels', title: 'The player’s own words' },
    ],
  },
  {
    title: 'Languages',
    pages: [
      { path: '/docs/languages/translate', title: 'A course in several languages' },
      { path: '/docs/languages/files', title: 'Work with a translator' },
    ],
  },
  {
    title: 'Accessibility',
    pages: [
      { path: '/docs/accessibility/check', title: 'Make a course everyone can use' },
      { path: '/docs/accessibility/alt-text', title: 'Describe pictures' },
      { path: '/docs/accessibility/focus-order', title: 'Keyboard and reading order' },
    ],
  },
  {
    title: 'Preview and check',
    pages: [
      { path: '/docs/check/preview', title: 'Preview' },
      { path: '/docs/check/problems', title: 'Find and fix problems' },
      { path: '/docs/check/test-course', title: 'Test the whole course' },
      { path: '/docs/check/review', title: 'Collect comments from reviewers' },
    ],
  },
  {
    title: 'Publish',
    pages: [
      { path: '/docs/publish/choose', title: 'Choose how to publish' },
      { path: '/docs/publish/lms', title: 'For an LMS' },
      { path: '/docs/publish/completion', title: 'When a course is complete' },
      { path: '/docs/publish/web', title: 'For the web' },
      { path: '/docs/publish/quality', title: 'Quality and file size' },
      { path: '/docs/publish/documents', title: 'Video, Word and PDF' },
      { path: '/docs/publish/lti', title: 'LTI and Common Cartridge' },
    ],
  },
  {
    title: 'AI',
    pages: [
      { path: '/docs/ai/setup', title: 'Set up AI' },
      { path: '/docs/ai/write', title: 'Write and rewrite' },
      { path: '/docs/ai/course', title: 'A course from a document' },
      { path: '/docs/ai/agents', title: 'Work with an AI agent' },
    ],
  },
  {
    title: 'Reference',
    pages: [
      { path: '/docs/reference/shortcuts', title: 'Keyboard shortcuts' },
      { path: '/docs/reference/command-line', title: 'Command line' },
    ],
  },
]

/** The documentation is in English only, so its pages have no other language to offer. */
export const isDocs = (relativePath: string) => relativePath.startsWith('docs/')

/** The group a page belongs to and the page itself. The build stops on a page missing from the menu. */
export function findDoc(path: string): { group: string; page: DocsLink } {
  for (const { title, pages } of DOCS) {
    const page = pages.find((p) => p.path === path)
    if (page) return { group: title, page }
  }
  throw new Error(`${path} is not in the menu of .vitepress/docs.ts`)
}
