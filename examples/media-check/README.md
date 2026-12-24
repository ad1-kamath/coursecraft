# Media check course

A small course used by `scripts/media_browser_check.py` (run by the review
browser workflow). It covers four things a browser must get right:

- Slide 1: a video held at a pausing cue. The cue shows a layer with a Close
  button; Close hides the layer and plays the video again.
- Slide 2: the same clip trimmed to start at 8 seconds.
- Slide 3: the same clip with two removed parts ([5 s, 11 s) and
  [18 s, 23 s), so 19 s kept) and a pausing cue at file time 26 s — after
  the second removed part, at 15 s in the kept clip — plus an audio clip
  from the same file with one removed part ([10 s, 16 s), 24 s kept),
  played by a button. Publishing renders both into new files; the check
  seeks and plays through the joins in the rendered clip.
- Slide 4: a one-page PDF in a web object folder of its own.

## How the media was made

All original, made for this course, well under 1 MB in total:

- `media/clip.mp4` (30 seconds, 320x180): generated with ffmpeg from its
  built-in test pattern and a 440 Hz tone, encoded small (H.264, CRF 40,
  a keyframe every 2 seconds so players can seek cheaply, faststart):

  ```
  ffmpeg -f lavfi -i testsrc2=size=320x180:rate=10:duration=30 \
    -f lavfi -i sine=frequency=440:sample_rate=22050:duration=30 \
    -c:v libx264 -pix_fmt yuv420p -crf 40 -preset veryfast -g 20 \
    -c:a aac -b:a 24k -ac 1 -shortest -movflags +faststart media/clip.mp4
  ```

- `media/clip.vtt`: two caption cues written by hand.
- `media/web/doc/manual.pdf`: a one-page PDF written by hand as plain text
  (one Helvetica line, "Media check PDF"); the xref offsets count the bytes
  above them.

## Check it by hand

```
cargo run -p coursecraft-cli -- validate examples/media-check/course.json
```

The three video slides last 10 minutes so that a slow test machine never reaches the end of the slide
(the player bar would then offer Play instead of Pause).
