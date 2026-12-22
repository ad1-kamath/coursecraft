#!/usr/bin/env python3
"""Media regression for the media-check course (examples/media-check).

Covers, in a review copy opened from file:// and in a web package served
over HTTP: a video held at a pausing cue showing a pop-up layer and
resuming after Close; a trimmed clip starting at its trim point; the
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
NEXT_PDF_BUTTON = "Next: PDF"

MIME_TYPES = {
    **SimpleHTTPRequestHandler.extensions_map,
    ".wasm": "application/wasm",
    ".mp4": "video/mp4",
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
            paused: video.paused,
            ready: video.readyState,
            error: video.error ? video.error.message : null,
            visible: style.display !== 'none' && style.visibility !== 'hidden'
                && rect.width > 0 && rect.height > 0,
        };
    }""")


def press(locator):
    """Click a mirrored control, falling back to a synthetic click.

    The player's accessibility layer mirrors every button in the DOM;
    a real click is preferred, but where the mirror sits under the
    canvas a synthetic one still reaches the same handler.
    """
    expect(locator).to_be_attached(timeout=60000)
    try:
        locator.click(timeout=10000)
    except Exception:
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
        wait_for_button(page, NEXT_PDF_BUTTON)
        check_trim(page)
        click_button(page, NEXT_PDF_BUTTON)
    else:
        print("  NOTE: this browser cannot play H.264; skipping the video"
              " parts and checking the PDF slide only", flush=True)
        click_button(page, NEXT_TRIM_BUTTON)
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
        wait_for_button(page, NEXT_PDF_BUTTON)
        check_trim(page)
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
