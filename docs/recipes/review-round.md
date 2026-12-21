# Recipe: a review round

Publish a review copy, collect the reviewers' CSV files, merge them back,
fix what they found, and send a second round. No server and nothing for
the reviewers to install: `review.html` opens from disk in a browser.

1. Publish for review. This writes one self-contained `review.html` (the
   course, earlier comments, pictures, sounds and player inside it) plus a
   `README.txt`, and a `media/` folder only for media too large to fit
   (50 MB in all) or web-object folders. Keep that folder beside
   `review.html` and send the whole folder:

   ```sh
   coursecraft-cli publish course.json --standard review --out-dir review-copy
   ```

2. Send `review-copy/` to each reviewer. They open `review.html`, add
   their name once, pin comments on slides, reply to earlier comments, and
   use **Export comments (CSV)** to save a CSV file to send back. If a
   video was too large to fit inside the page, they get a "Choose the
   course folder" button that reads the media from the `media/` folder
   beside `review.html`.

3. Collect the CSV files and merge them all at once. This prints the
   summary (new, changed, replies, duplicates skipped, on deleted slides,
   from another course, from an older version, rejected rows) and updates
   the course in place; re-importing the same files changes nothing:

   ```sh
   coursecraft-cli import-feedback course.json ana.csv ben.csv
   ```

   Exit 1 means some rows were rejected; the summary names the file and
   row for each one. The good rows still imported. To keep the original
   and write a copy instead, add `-o fixed.json`. A CSV re-saved by Excel
   imports too, semicolons and all.

4. Look at what came back, by status if you like:

   ```sh
   coursecraft-cli comments list course.json --status open
   coursecraft-cli comments list course.json --status open --json
   ```

5. Fix the slides in the editor (or with `run` commands). Mark each
   comment fixed — or won't fix — with the engine command, one undo step
   each:

   ```sh
   coursecraft-cli run course.json fix.script.json -o course.json
   ```

   where `fix.script.json` holds steps such as
   `{ "command": "comment.set_status", "params": { "id": "c1", "status": "fixed" } }`.
   In the editor, the View › Comments panel does the same marking.

6. Export the comments back to CSV if you want a record of the round,
   then publish a fresh review copy for the next round. The new copy
   carries every earlier comment (see its status in the drawer), and
   reviewers can reply to them:

   ```sh
   coursecraft-cli comments export course.json -o round-1.csv
   coursecraft-cli publish course.json --standard review --out-dir review-copy-2
   ```

Comments are stored in `course.json` only. They are never written into
SCORM, xAPI, cmi5, LTI or Web packages — only a review copy includes them.

## Checking `review.html` in each browser

CI opens a published `review.html` from `file://` in headless Chrome and
Firefox on Linux and in Edge on Windows (the **Review browser check**
workflow, run manually or when the player, publishing or comment code
changes). It checks that the course starts, that a comment can be added,
and that Export comments (CSV) downloads it. To run the check locally with
Chrome installed, publish the hello-course example, install Playwright with
`python3 -m pip install playwright`, then run
`python3 scripts/review_browser_check.py --browser chrome path/to/review.html`.
For Firefox, run `python3 -m playwright install firefox` first and use
`--browser firefox`. For installed Edge use `--browser edge`. Safari on macOS
requires a manual check.
Check it by hand once per release:

1. Publish a review copy (step 1 above) and unzip or copy the folder
   somewhere plain, for example `~/review-copy`.
2. In the Finder, control-click `review.html` and choose **Open with ›
   Safari** (the first open asks you to confirm, because the file was
   downloaded or unzipped).
3. The course should start with no server and no network. Add your name,
   press Play, use **Add comment**, click a spot on the slide, write a
   comment and save it.
4. Press **Export comments (CSV)**, open the downloaded CSV, and check
   your comment is in it. Import it back with `import-feedback` (step 3).
5. Quit and reopen the page: your comment should still be there (Safari
   keeps it in its website data for the file). If Safari cleared website
   data, the comment is gone from the page but the exported CSV is safe.

A ready-made round to merge and compare against is in
[`examples/review-round/`](../../examples/review-round/): a course with
two earlier comments and two reviewers' CSV files whose merge summary is
recorded in `expected-summary.txt`.
