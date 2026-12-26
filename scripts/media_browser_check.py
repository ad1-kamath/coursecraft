#!/usr/bin/env python3
"""Media regression for the media-check course (examples/media-check).

Covers, in a review copy opened from file:// and in a web package served
over HTTP: a video held at a pausing cue showing a pop-up layer and
resuming after Close; a trimmed clip starting at its trim point; a clip
with two removed parts (published as one rendered file of the kept
length, with a pausing cue after the second removed part) played and
seeked through both joins, paused and played at a join, and its cue
firing once, plus an audio clip with one removed part; the
review comment box leaving a playing video visible and paused, playback
continuing after Save, but not when the learner had already paused; the
saved comment's pin; and a lone-PDF web object whose frame carries no
sandbox. The web package is served twice: once by a handler that answers
Range requests and once by one that ignores them (always the whole file).

Positions are compared with ranges and conditions are polled, so a slow
CI machine does not need fixed sleeps. Where Playwright's Firefox cannot
play H.264 at all, this says so and skips the video parts (the PDF part
still runs) instead of skipping silently.
"""

import argparse
import functools
import os
import re
import threading
import time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

CUE_MS = 3000
TRIM_START_MS = 8000
REVIEWER = "Ada Reviewer"
NEXT_TRIM_BUTTON = "Next: trimmed clip"
NEXT_CUT_BUTTON = "Next: cut clip"
NEXT_PDF_BUTTON = "Next: PDF"

# The cut slide's video (30 s file): removed parts [5 s, 11 s) and
# [18 s, 23 s), so the joins sit at 5 s and 12 s in clip time, the kept
# length is 19 s, and the pausing cue at file time 26 s fires at clip
# time 15 s. The audio clip loses [10 s, 16 s) of the same file, keeping
# 24 s. Publishing renders these to new files, so the browser only ever
# sees the kept clip; the joins are the clip times above.
CUT_JOIN_1_S = 5.0
CUT_JOIN_2_S = 12.0
CUT_CUE_S = 15.0
CUT_VIDEO_KEPT_S = 19.0
CUT_AUDIO_KEPT_S = 24.0

MIME_TYPES = {
    **SimpleHTTPRequestHandler.extensions_map,
    ".wasm": "application/wasm",
    ".mp4": "video/mp4",
    ".m4a": "audio/mp4",
    ".vtt": "text/vtt; charset=utf-8",
    ".pdf": "application/pdf",
}


class QuietFiles(SimpleHTTPRequestHandler):
    """Serves files without logging every request to the test output."""

    extensions_map = MIME_TYPES

    def log_message(self, format, *args):
        pass


class NoRangeFiles(QuietFiles):
    """A server that ignores byte ranges: Range is dropped, so the stdlib
    handler always sends the whole file with a 200 and never a 206."""

    def do_GET(self):
        if "Range" in self.headers:
            del self.headers["Range"]
        super().do_GET()

    def do_HEAD(self):
        if "Range" in self.headers:
            del self.headers["Range"]
        super().do_HEAD()


class RangeFiles(QuietFiles):
    """Serves one byte range per request (206 with Content-Range), the
    way a static host with range support answers a media seek."""

    def do_GET(self):
        self.serve(head_only=False)

    def do_HEAD(self):
        self.serve(head_only=True)

    def serve(self, head_only):
        path = self.translate_path(self.path)
        if os.path.isdir(path):
            # The package root is asked for as /index.html, so this is
            # only a fallback; let the stdlib handler deal with it.
            if head_only:
                super().do_HEAD()
            else:
                super().do_GET()
            return
        if not os.path.isfile(path):
            self.send_error(404)
            return
        size = os.path.getsize(path)
        start, end, status = 0, size - 1, 200
        header = self.headers.get("Range")
        if header:
            match = re.fullmatch(r"bytes=(\d*)-(\d*)", header.strip())
            if match and (match.group(1) or match.group(2)):
                if match.group(1) == "":
                    start = max(0, size - int(match.group(2)))
                else:
                    start = int(match.group(1))
                    if match.group(2):
                        end = int(match.group(2))
                if start >= size or end < start:
                    self.send_response(416)
                    self.send_header("Content-Range", f"bytes */{size}")
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                end = min(end, size - 1)
                status = 206
        self.send_response(status)
        self.send_header("Content-Type", self.guess_type(path))
        self.send_header("Content-Length", str(end - start + 1))
        self.send_header("Accept-Ranges", "bytes")
        if status == 206:
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        self.end_headers()
        if head_only:
            return
        remaining = end - start + 1
        with open(path, "rb") as stream:
            stream.seek(start)
            while remaining > 0:
                chunk = stream.read(min(65536, remaining))
                if not chunk:
                    break
                try:
                    self.wfile.write(chunk)
                except (BrokenPipeError, ConnectionResetError):
                    break
                remaining -= len(chunk)


class DirectoryServer:
    """Serves one folder on an ephemeral localhost port in a thread.

    Always shut down on exit, exceptions included, so no server (and the
    browser page pointing at it) can outlive the check.
    """

    def __init__(self, root, support_ranges):
        self.root = str(root)
        self.support_ranges = support_ranges

    def __enter__(self):
        handler = RangeFiles if self.support_ranges else NoRangeFiles
        factory = functools.partial(handler, directory=self.root)
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), factory)
        self.server.daemon_threads = True
        self.thread = threading.Thread(
            target=self.server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True
        )
        self.thread.start()
        return f"http://127.0.0.1:{self.server.server_address[1]}"

    def __exit__(self, *exc_info):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=10)
        return False


def video_state(page):
    return page.evaluate("""() => {
        const video = [...document.querySelectorAll('video')].pop();
        if (!video) return null;
        const style = getComputedStyle(video);
        const rect = video.getBoundingClientRect();
        return {
            time: video.currentTime,
            duration: video.duration,
            paused: video.paused,
            ready: video.readyState,
            error: video.error ? video.error.message : null,
            visible: style.display !== 'none' && style.visibility !== 'hidden'
                && rect.width > 0 && rect.height > 0,
        };
    }""")


# The player never attaches its audio elements to the page, so a DOM query
# cannot find them: this remembers the last audio element told to play.
REMEMBER_AUDIO = """(() => {
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function () {
        if (this instanceof HTMLAudioElement) window.__checkAudio = this;
        return play.apply(this, arguments);
    };
})()"""


def audio_state(page):
    return page.evaluate("""() => {
        const audio = window.__checkAudio;
        if (!audio) return null;
        return {
            time: audio.currentTime,
            duration: audio.duration,
            paused: audio.paused,
            ready: audio.readyState,
            error: audio.error ? audio.error.message : null,
        };
    }""")


def press(locator):
    """Click a mirrored control: a real click where it can land, else a
    synthetic one.

    The player's accessibility layer mirrors every button in the DOM, and
    most mirrors sit under the canvas, where a real click cannot reach
    them. Asking first matters: waiting for a covered button to clear takes
    seconds, in which a playing clip runs past the moment under test.
    """
    expect(locator).to_be_attached(timeout=60000)
    # A click on a disabled button does nothing: Save, for one, turns on only
    # in the frame after the typed text arrives.
    expect(locator).to_be_enabled(timeout=60000)
    reachable = locator.evaluate("""el => {
        el.scrollIntoView({block: 'nearest', inline: 'nearest'});
        const box = el.getBoundingClientRect();
        const top = document.elementFromPoint(
            box.left + box.width / 2, box.top + box.height / 2);
        return !!top && (top === el || el.contains(top));
    }""")
    if reachable:
        try:
            locator.click(timeout=10000)
            return
        except Exception:
            pass
    locator.evaluate("el => el.click()")


def wait_for_button(page, name, within=None):
    host = within if within is not None else page
    expect(host.get_by_role("button", name=name, exact=True).first).to_be_attached(
        timeout=60000
    )


def click_button(page, name, within=None):
    host = within if within is not None else page
    press(host.get_by_role("button", name=name, exact=True).first)


def type_into(page, locator, text):
    expect(locator).to_be_attached(timeout=30000)
    try:
        locator.click(timeout=5000)
    except Exception:
        locator.evaluate("el => el.focus()")
    if not locator.evaluate("el => el === document.activeElement"):
        locator.evaluate("el => el.focus()")
    page.keyboard.type(text)


def wait_advances(page, by=1.0, min_time=None, timeout_ms=20000):
    """Poll until the video has played at least `by` seconds further.

    When `min_time` is given (captured before clicking Close or Save), any
    drop below `min_time` fails immediately so a restart from 0.0 cannot
    pass by playing forward from the beginning.
    """
    state = video_state(page)
    assert state is not None, "no video element"
    if min_time is not None:
        assert state["time"] >= min_time, (
            f"video restarted before advancing: time={state['time']:.2f}s"
            f" < min_time={min_time:.2f}s ({state})"
        )
        base = max(state["time"], min_time)
    else:
        base = state["time"]
    handle = page.wait_for_function(
        """({target, minTime}) => {
            const video = [...document.querySelectorAll('video')].pop();
            if (!video) return null;
            if (minTime !== null && video.currentTime < minTime) {
                return {ok: false, time: video.currentTime, paused: video.paused};
            }
            if (!video.paused && video.currentTime >= target) {
                return {ok: true, time: video.currentTime};
            }
            return null;
        }""",
        arg={"target": base + by, "minTime": min_time},
        timeout=timeout_ms,
    )
    outcome = handle.json_value()
    assert outcome and outcome.get("ok"), (
        f"video restarted while advancing: time={outcome.get('time', -1):.2f}s"
        f" < min_time={min_time:.2f}s (target={base + by:.2f}s)"
    )


def seek_video(page, seconds):
    """Seek the video element itself (the published clip is a plain
    rendered file, so this is the jump a seek bar or a resume makes)."""
    page.evaluate(
        """(target) => {
            const video = [...document.querySelectorAll('video')].pop();
            video.currentTime = target;
        }""",
        seconds,
    )


def pause_at(page, seconds):
    """Have the page itself press Pause once the clip reaches `seconds`.

    Every step from outside can take seconds on a slow machine, in which a
    clip that cannot seek back runs past the part under test."""
    pause = page.get_by_role("button", name="Pause", exact=True).first
    expect(pause).to_be_enabled(timeout=30000)
    pause.evaluate(
        """(button, seconds) => {
            const timer = setInterval(() => {
                const video = [...document.querySelectorAll('video')].pop();
                if (!video || video.currentTime < seconds) return;
                clearInterval(timer);
                if (!video.paused) button.click();
            }, 20);
        }""",
        seconds,
    )


def wait_plays_through(page, target, min_time, cue=None, timeout_ms=30000):
    """Poll until the video reaches `target` still playing: dropping
    below `min_time` (a jump back) or pausing and staying paused (a
    stall at a join) fails at once instead of passing on a late retry.
    A slow machine can reach the pausing cue at `cue` between two polls;
    being held there also proves the clip played through."""
    handle = page.wait_for_function(
        """({target, minTime, cue}) => {
            const video = [...document.querySelectorAll('video')].pop();
            if (!video) return null;
            if (cue !== null && video.paused && video.currentTime >= cue - 0.1) {
                return {ok: true, why: null, time: video.currentTime};
            }
            if (video.currentTime < minTime) {
                return {ok: false, why: 'jumped back', time: video.currentTime};
            }
            if (video.currentTime >= target) {
                return {ok: !video.paused, why: video.paused ? 'paused at target' : null,
                        time: video.currentTime};
            }
            if (video.paused && !video.seeking && video.readyState >= 2) {
                return {ok: false, why: 'paused before target', time: video.currentTime};
            }
            return null;
        }""",
        arg={"target": target, "minTime": min_time, "cue": cue},
        timeout=timeout_ms,
    )
    outcome = handle.json_value()
    assert outcome and outcome.get("ok"), (
        f"video did not play through: {outcome} (target={target:.2f}s)"
    )


def wait_still_paused(page, seconds=1.5):
    """Hold and sample: the video must stay paused (and not jump).

    The wait is the observation window itself, not a sleep before an
    action, so it stays short.
    """
    first = video_state(page)
    assert first is not None and first["paused"], f"video not paused: {first}"
    page.wait_for_timeout(int(seconds * 1000))
    second = video_state(page)
    assert second is not None and second["paused"], f"video resumed: {second}"
    drift = abs(second["time"] - first["time"])
    assert drift <= 0.6, f"video moved {drift:.2f}s while paused: {first} -> {second}"
    return second


def at_cue(page):
    def held():
        state = video_state(page)
        return (
            state is not None
            and state["paused"]
            and state["ready"] >= 2
            and not state["error"]
            and CUE_MS / 1000 - 0.6 <= state["time"] <= CUE_MS / 1000 + 1.2
        )

    wait_until(page, held, timeout=60000)


def wait_until(page, condition, timeout):
    """Polls `condition()` for up to `timeout` ms (Playwright for Python has no
    `expect.poll`), letting the page run between tries."""
    deadline = time.monotonic() + timeout / 1000
    while not condition():
        if time.monotonic() > deadline:
            raise AssertionError(f"still not true after {timeout} ms; video: {video_state(page)}")
        page.wait_for_timeout(100)


def open_composer(page, host):
    """Add a comment: press Add comment, then place the pin.

    Placement is a mouse click on the slide (which also proves it works
    over the video overlay); the keyboard placement the review check
    uses is the fallback if the pin does not land.
    """
    click_button(page, "Add comment", within=host)
    expect(host).to_have_attribute("data-placing", "", timeout=30000)
    draft = host.get_by_role("textbox", name="Comment", exact=True)
    page.mouse.click(400, 300)
    try:
        expect(draft).to_be_focused(timeout=8000)
    except Exception:
        page.keyboard.press("ArrowRight")
        page.keyboard.press("Enter")
        expect(draft).to_be_focused(timeout=30000)
    return draft


def save_comment(page, host):
    click_button(page, "Save", within=host)
    draft = host.get_by_role("textbox", name="Comment", exact=True)
    expect(draft).to_have_count(0, timeout=30000)


def start_review(page, review_page):
    page.goto(review_page.resolve().as_uri())
    host = page.locator("#coursecraft_review")
    name = host.get_by_role("textbox", name="Your name", exact=True)
    expect(name).to_be_attached(timeout=60000)
    type_into(page, name, REVIEWER)
    click_button(page, "Save", within=host)
    expect(name).to_have_count(0, timeout=30000)
    click_button(page, "Play")


def check_comments(page):
    """The comment box over a playing video, at a held cue, and over a
    learner-paused video. Runs on the review copy's first slide."""
    host = page.locator("#coursecraft_review")

    # Held at the cue: the box opens without disturbing the hold, and
    # closing it (empty draft, Escape) leaves the cue holding.
    state = video_state(page)
    assert state is not None and state["visible"], f"video not visible at cue: {state}"
    open_composer(page, host)
    state = video_state(page)
    assert state is not None and state["visible"] and state["paused"], (
        f"video should stay visible and paused at the cue: {state}"
    )
    page.keyboard.press("Escape")
    draft = host.get_by_role("textbox", name="Comment", exact=True)
    expect(draft).to_have_count(0, timeout=30000)
    held = wait_still_paused(page)
    assert CUE_MS / 1000 - 0.6 <= held["time"] <= CUE_MS / 1000 + 1.2, held

    # Close on the pop-up resumes from the cue.
    click_button(page, "Close")
    wait_advances(page, by=1.0, min_time=CUE_MS / 1000 - 0.6)

    # While playing: the box leaves the video visible and pauses it;
    # Save shows the pin and playback continues.
    draft = open_composer(page, host)
    type_into(page, draft, "On the video")
    wait_until(page, lambda: (video_state(page) or {}).get("paused"), timeout=30000)
    state = video_state(page)
    assert state is not None and state["visible"], f"video hidden by comment box: {state}"
    paused_state = wait_still_paused(page, seconds=1.2)
    save_comment(page, host)
    pin = host.get_by_role("button", name=re.compile("^Comment 1 by Ada Reviewer"))
    expect(pin).to_be_attached(timeout=30000)
    wait_advances(page, by=1.0, min_time=max(0.0, paused_state["time"] - 0.6))

    # Learner already paused: Save must not resume playback.
    click_button(page, "Pause")
    wait_until(page, lambda: (video_state(page) or {}).get("paused"), timeout=30000)
    draft = open_composer(page, host)
    type_into(page, draft, "Still paused")
    save_comment(page, host)
    wait_still_paused(page)
    # Resume by hand so the slide buttons answer again.
    click_button(page, "Play")


def check_trim(page):
    """The trimmed clip starts at its trim point (with room for a slow
    machine to notice late) and plays on from there."""

    def at_trim():
        state = video_state(page)
        return (
            state is not None
            and not state["paused"]
            and not state["error"]
            and TRIM_START_MS / 1000 - 1.0 <= state["time"] <= TRIM_START_MS / 1000 + 4.0
        )

    wait_until(page, at_trim, timeout=60000)
    wait_advances(page, by=0.8, min_time=TRIM_START_MS / 1000 - 1.0)


def check_cut_clip(page):
    """The rendered cut clip: kept lengths, playing and seeking through
    both joins, pause and play at the second join, and the cue after the
    second removed part firing exactly once."""

    def lengths_ready():
        state = video_state(page)
        return (
            state is not None
            and not state["paused"]
            and not state["error"]
            and state["ready"] >= 2
            and CUT_VIDEO_KEPT_S - 1.5 <= (state["duration"] or 0) <= CUT_VIDEO_KEPT_S + 1.5
        )

    wait_until(page, lengths_ready, timeout=60000)
    state = video_state(page)
    assert abs(state["duration"] - CUT_VIDEO_KEPT_S) <= 1.5, (
        f"cut video length is {state['duration']}s, expected about "
        f"{CUT_VIDEO_KEPT_S}s kept (30s file minus 11s removed): {state}"
    )

    # The audio clip with one removed part, played by its button: its
    # rendered file keeps 24 s of the same 30 s file.
    click_button(page, "Play cut audio")

    def audio_ready():
        state = audio_state(page)
        return (
            state is not None
            and not state["error"]
            and not state["paused"]
            and state["time"] > 0.3
            and CUT_AUDIO_KEPT_S - 1.5 <= (state["duration"] or 0) <= CUT_AUDIO_KEPT_S + 1.5
        )

    wait_until(page, audio_ready, timeout=60000)
    state = audio_state(page)
    assert abs(state["duration"] - CUT_AUDIO_KEPT_S) <= 1.5, (
        f"cut audio length is {state['duration']}s, expected about "
        f"{CUT_AUDIO_KEPT_S}s kept: {state}"
    )
    page.evaluate("""() => {
        if (window.__checkAudio) window.__checkAudio.pause();
    }""")

    # A server that ignores byte ranges leaves the element unseekable, and
    # setting its time there restarts the clip. The player never does that
    # (check_trim covers its own way of seeking), so on such a server the
    # clip plays straight through both joins instead.
    seekable = page.evaluate("""() => {
        const video = [...document.querySelectorAll('video')].pop();
        return video.seekable.length > 0
            && video.seekable.end(video.seekable.length - 1) > 1;
    }""")

    # Play through the first join without pausing or jumping back, then
    # seek back before it and play through it again.
    if seekable:
        seek_video(page, CUT_JOIN_1_S - 2.0)
        wait_plays_through(page, CUT_JOIN_1_S + 1.5, CUT_JOIN_1_S - 2.6)
        seek_video(page, CUT_JOIN_1_S - 1.5)
        wait_plays_through(page, CUT_JOIN_1_S + 1.0, CUT_JOIN_1_S - 2.1)
    else:
        before = video_state(page)["time"]
        pause_time = CUT_JOIN_1_S + 2.5
        pause_at(page, pause_time)
        wait_plays_through(page, CUT_JOIN_1_S + 1.5, before - 0.1, cue=pause_time)

    # Pause before the second join, hold still exactly on it, then Play from
    # before it, through it. The moves around the join happen while paused: a
    # slow machine can take seconds between two steps, and a playing clip
    # would run into the pausing cue meanwhile. For the same reason the clip
    # goes back a little before Pause: the click itself may take seconds. A clip
    # that cannot seek was paused by the page itself, above.
    if seekable:
        seek_video(page, CUT_JOIN_1_S - 1.0)
        click_button(page, "Pause")
    wait_until(page, lambda: (video_state(page) or {}).get("paused"), timeout=30000)
    wait_still_paused(page, seconds=1.2)
    # A clip that can seek may stop after the join, as long as the cue has not
    # taken over: the next step moves it back.
    pause_limit = CUT_CUE_S - 0.3 if seekable else CUT_JOIN_2_S
    assert video_state(page)["time"] < pause_limit, (
        f"paused too late to test the second join: {video_state(page)}"
    )
    if seekable:
        seek_video(page, CUT_JOIN_2_S)
        wait_still_paused(page, seconds=1.2)
        seek_video(page, CUT_JOIN_2_S - 1.0)
    held_at = CUT_JOIN_2_S - 1.0 if seekable else video_state(page)["time"]
    click_button(page, "Play")
    # The click reaches the video a frame or two later.
    wait_until(
        page,
        lambda: (video_state(page) or {}).get("time", 0) > held_at + 0.2,
        timeout=30000,
    )
    wait_plays_through(page, CUT_JOIN_2_S + 1.5, held_at - 0.1, cue=CUT_CUE_S)

    # The cue after the second removed part fires once: held with its
    # pop-up, Close resumes it, and no second pop-up appears.
    close = page.get_by_role("button", name="Close", exact=True).first
    expect(close).to_be_attached(timeout=60000)

    def at_cut_cue():
        state = video_state(page)
        return (
            state is not None
            and state["paused"]
            and state["ready"] >= 2
            and not state["error"]
            and CUT_CUE_S - 0.6 <= state["time"] <= CUT_CUE_S + 1.2
        )

    wait_until(page, at_cut_cue, timeout=60000)
    click_button(page, "Close")
    wait_advances(page, by=1.5, min_time=CUT_CUE_S - 0.6)
    expect(
        page.get_by_role("button", name="Close", exact=True)
    ).to_have_count(0, timeout=30000)


def check_pdf(page):
    frame = page.locator("iframe").last
    expect(frame).to_be_attached(timeout=30000)
    sandbox = frame.get_attribute("sandbox")
    assert sandbox is None, f"lone PDF frame must have no sandbox, got {sandbox!r}"


def check_cue_pop(page):
    """Wait for the cue pop-up, check the hold, close it, check resume."""
    close = page.get_by_role("button", name="Close", exact=True).first
    expect(close).to_be_attached(timeout=60000)
    at_cue(page)
    click_button(page, "Close")
    wait_advances(page, by=1.0, min_time=CUE_MS / 1000 - 0.6)


def review_flow(page, review_page, video_ok):
    print("review copy (file://):", flush=True)
    start_review(page, review_page)
    if video_ok:
        close = page.get_by_role("button", name="Close", exact=True).first
        expect(close).to_be_attached(timeout=60000)
        at_cue(page)
        check_comments(page)
        click_button(page, NEXT_TRIM_BUTTON)
        wait_for_button(page, NEXT_CUT_BUTTON)
        check_trim(page)
        click_button(page, NEXT_CUT_BUTTON)
        wait_for_button(page, NEXT_PDF_BUTTON)
        check_cut_clip(page)
        click_button(page, NEXT_PDF_BUTTON)
    else:
        print("  NOTE: this browser cannot play H.264; skipping the video"
              " parts and checking the PDF slide only", flush=True)
        click_button(page, NEXT_TRIM_BUTTON)
        wait_for_button(page, NEXT_CUT_BUTTON)
        click_button(page, NEXT_CUT_BUTTON)
        wait_for_button(page, NEXT_PDF_BUTTON)
        click_button(page, NEXT_PDF_BUTTON)
    check_pdf(page)
    print("  review copy ok", flush=True)


def web_flow(page, web_dir, support_ranges, video_ok, browser_name):
    mode = "ranges" if support_ranges else "no ranges"
    print(f"web package ({mode}):", flush=True)
    if not video_ok:
        print(f"  NOTE: {browser_name} cannot play H.264; skipping the"
              " video parts on the web package", flush=True)
        return
    with DirectoryServer(web_dir, support_ranges) as origin:
        page.goto(f"{origin}/index.html")
        click_button(page, "Play")
        check_cue_pop(page)
        click_button(page, NEXT_TRIM_BUTTON)
        wait_for_button(page, NEXT_CUT_BUTTON)
        check_trim(page)
        click_button(page, NEXT_CUT_BUTTON)
        wait_for_button(page, NEXT_PDF_BUTTON)
        check_cut_clip(page)
    print(f"  web package ({mode}) ok", flush=True)


def check(page, review_page, web_dir, browser_name):
    # Playwright's Firefox build may have no H.264 decoder. Ask the
    # browser itself for clip.mp4's codec (High level 1.2 + AAC-LC); only
    # Firefox may skip the video parts when H.264 is unavailable.
    playable = page.evaluate(
        """() => document.createElement('video')
            .canPlayType('video/mp4; codecs="avc1.64000c, mp4a.40.2"')"""
    )
    video_ok = bool(playable)
    if not video_ok:
        assert browser_name == "firefox", (
            f"{browser_name} reports no H.264 support (canPlayType={playable!r}); "
            "only Firefox may skip video checks"
        )
        print(f"NOTE: {browser_name} reports no H.264 support "
              f"(canPlayType={playable!r}); video parts will be skipped"
              " with a note, the PDF part still runs", flush=True)
    review_flow(page, review_page, video_ok)
    web_flow(page, web_dir, support_ranges=False, video_ok=video_ok, browser_name=browser_name)
    web_flow(page, web_dir, support_ranges=True, video_ok=video_ok, browser_name=browser_name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", choices=["chrome", "edge", "firefox"], required=True)
    parser.add_argument("page", type=Path, help="review.html of the media-check review copy")
    parser.add_argument("web", type=Path, help="folder of the published web package")
    parser.add_argument("--screenshot-on-failure")
    parser.add_argument("--headed", action="store_true", help="Firefox: show a window")
    args = parser.parse_args()
    with sync_playwright() as browsers:
        if args.browser == "firefox":
            # Headless Firefox has no WebGL on a machine without a screen, so CI
            # runs this one with a window, under xvfb-run.
            browser = browsers.firefox.launch(headless=not args.headed)
        else:
            channel = "msedge" if args.browser == "edge" else "chrome"
            # The course asks its videos to autoplay; the start gate's Play
            # click is a real gesture, and this keeps a headless browser
            # from second-guessing it on a slow machine.
            browser = browsers.chromium.launch(
                channel=channel, args=["--autoplay-policy=no-user-gesture-required"]
            )
        page = browser.new_page(
            viewport={"width": 1280, "height": 900}, accept_downloads=True
        )
        page.add_init_script(REMEMBER_AUDIO)
        started = time.monotonic()
        events = []

        def note(kind, text):
            events.append(f"{time.monotonic() - started:6.1f}s {kind}: {text[:500]}")

        page.on("console", lambda message: note(f"console {message.type}", message.text))
        page.on("pageerror", lambda error: note("page error", str(error)))
        page.on("crash", lambda _: note("crash", "the page crashed"))
        try:
            check(page, args.page, args.web, args.browser)
        except Exception:
            print(f"{args.browser} {browser.version}: failed after "
                  f"{time.monotonic() - started:.1f}s; page events:")
            print("\n".join(events) or "(none)", flush=True)
            if args.screenshot_on_failure:
                page.screenshot(path=args.screenshot_on_failure)
            raise
        finally:
            browser.close()


if __name__ == "__main__":
    main()
