# review-round (sample)

One complete review round on a small course, for trying the comments flow
and for the test that runs the merge (`m105_s11_sample_review_round_merges`).

- `course.json` — the course as the author has it, with two comments from
  the first round already inside (`c-ana-1`, `c-ben-1`).
- `ana.csv` — Ana's reply file: she edited her earlier comment (newer date,
  so it counts as changed) and added a new one on the first slide.
- `ben.csv` — Ben's reply file: a reply to Ana's comment, a duplicate of
  his earlier comment (unchanged), a comment pinned on a slide that has
  since been deleted (`s-old`, kept and flagged), and a comment that came
  from an older copy of another course (flagged, still imported).
- `expected-summary.txt` — exactly what `import-feedback` prints for the
  two files together.

Try it on a copy (the merge updates the course in place):

```sh
cp examples/review-round/course.json /tmp/course.json
coursecraft-cli import-feedback /tmp/course.json \
  examples/review-round/ana.csv examples/review-round/ben.csv
```

That prints the eight lines in `expected-summary.txt`: 4 new comments
(one of them a reply), 1 changed, 1 duplicate skipped, and one each on a
deleted slide, from another course and from an older version.

To see the round from the start instead, publish this course for review
(`publish --standard review`), open `review.html`, and comment as Ana or
Ben; the exports land in the same format as `ana.csv` and `ben.csv`.
