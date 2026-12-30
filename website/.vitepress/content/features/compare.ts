/**
 * What we found in the public documentation of other tools, last checked in December 2026.
 * `unknown` means that we found nothing about it, not that a tool lacks it.
 */
export type Verdict = 'yes' | 'most' | 'some' | 'no' | 'unknown'

/** CourseCraft, paid desktop tools, online tools, other open-source tools. */
const row = (...verdicts: [Verdict, Verdict, Verdict, Verdict]) => verdicts

export const COMPARE = {
  own: {
    free: row('yes', 'no', 'some', 'yes'),
    systems: row('yes', 'no', 'no', 'some'),
    offline: row('yes', 'some', 'no', 'some'),
    file: row('yes', 'unknown', 'unknown', 'some'),
  },
  build: {
    timeline: row('yes', 'some', 'some', 'unknown'),
    split: row('yes', 'unknown', 'unknown', 'unknown'),
    logic: row('yes', 'some', 'some', 'unknown'),
    why: row('yes', 'unknown', 'unknown', 'unknown'),
    effects: row('yes', 'most', 'some', 'some'),
    paths: row('yes', 'some', 'unknown', 'unknown'),
    charts: row('yes', 'some', 'some', 'some'),
    banks: row('yes', 'most', 'most', 'some'),
    linked: row('yes', 'some', 'unknown', 'unknown'),
  },
  speak: {
    narration: row('yes', 'yes', 'yes', 'some'),
    offlineVoice: row('yes', 'some', 'unknown', 'unknown'),
    captions: row('yes', 'some', 'some', 'some'),
    transcription: row('yes', 'unknown', 'unknown', 'unknown'),
    languages: row('yes', 'some', 'most', 'some'),
    xliff: row('yes', 'most', 'most', 'unknown'),
    accessibility: row('yes', 'some', 'some', 'some'),
  },
  publish: {
    scorm: row('yes', 'yes', 'yes', 'yes'),
    xapi: row('yes', 'yes', 'yes', 'some'),
    cmi5: row('yes', 'most', 'some', 'some'),
    lti: row('yes', 'unknown', 'some', 'some'),
    video: row('yes', 'some', 'some', 'unknown'),
    paper: row('yes', 'some', 'some', 'some'),
    back: row('yes', 'unknown', 'some', 'unknown'),
  },
  automate: {
    script: row('yes', 'some', 'some', 'some'),
    agent: row('yes', 'unknown', 'some', 'unknown'),
    model: row('yes', 'unknown', 'unknown', 'some'),
  },
  missing: {
    stock: row('no', 'yes', 'yes', 'unknown'),
    recording: row('no', 'most', 'some', 'unknown'),
    panorama: row('no', 'some', 'unknown', 'some'),
    review: row('no', 'most', 'yes', 'unknown'),
    together: row('no', 'some', 'most', 'some'),
    support: row('no', 'yes', 'yes', 'unknown'),
  },
} satisfies Record<string, Record<string, Verdict[]>>

export type GroupKey = keyof typeof COMPARE
/** A name for every group and every row. */
export type CompareNames = { [G in GroupKey]: { title: string; rows: Record<keyof (typeof COMPARE)[G], string> } }
