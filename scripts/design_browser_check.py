#!/usr/bin/env python3
"""Regression for a published course with slide designs and a theme pack.

Takes two web packages and, for each, the same slide drawn by
`coursecraft-cli render --mode player --width 1280`:

* examples/slide-designs: the first slide shows the design's colours and
  decoration, the pack's heading font is loaded, the learner's reading and Tab
  order goes title, text, button, and the package's course data holds no design
  that no slide uses.
* a slide with empty places (`--write-empty-steps` writes the script that makes
  one): the places show nothing, while the design's decoration is drawn.

Colours are compared between the browser and the native renderer at a few
points that are not on a letter, so the check needs no stored picture.
"""

import argparse
import json
import struct
import sys
import zlib
from pathlib import Path

try:
    from media_browser_check import DirectoryServer, click_button
except ImportError:  # pragma: no cover - only without Playwright
    DirectoryServer = click_button = None

SLIDE_W, SLIDE_H = 1280, 720
# Slide points of the sample's first slide: the two strips of the decoration,
# the panel under the title and the plain ground above it.
SAMPLE_POINTS = [(10, 100), (10, 650), (900, 650), (900, 100)]
# The empty-places slide: the rule between the columns, then inside each place.
EMPTY_POINTS = [(640, 420), (300, 420), (900, 420), (300, 100)]
EMPTY_BUTTON = {"x": 1000, "y": 632, "w": 200, "h": 48}
EMPTY_STEPS = [
    {"command": "object.add", "params": {
        "id": "go", "slide": "slide1", "kind": {"type": "button", "label": "Continue"},
        "frame": EMPTY_BUTTON}},
    {"command": "slide.set_design",
     "params": {"slides": ["slide1"], "design": "builtin:two-columns"}},
]
PROMPT = "click to add"


def png_pixels(data):
    """(width, height, pixel(x, y) -> (r, g, b)) of an 8-bit RGB or RGBA PNG."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    at, header, packed = 8, None, b""
    while at + 8 <= len(data):
        length = struct.unpack(">I", data[at:at + 4])[0]
        kind, body = data[at + 4:at + 8], data[at + 8:at + 8 + length]
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            packed += body
        at += 12 + length
    if header is None or header[2] != 8 or header[3] not in (2, 6) or header[6] != 0:
        raise ValueError("only 8-bit RGB or RGBA without interlace is read")
    width, height, size = header[0], header[1], 3 if header[3] == 2 else 4
    raw = zlib.decompress(packed)
    stride = width * size
    rows, previous = [], bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        method, row = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            left = row[i - size] if i >= size else 0
            up = previous[i]
            corner = previous[i - size] if i >= size else 0
            if method == 1:
                add = left
            elif method == 2:
                add = up
            elif method == 3:
                add = (left + up) // 2
            elif method == 4:
                guess = left + up - corner
                add = min((left, up, corner), key=lambda v: abs(guess - v))
            else:
                add = 0
            row[i] = (row[i] + add) & 0xFF
        rows.append(row)
        previous = row

    def pixel(x, y):
        return tuple(rows[y][x * size:x * size + 3])

    return width, height, pixel


def close_colour(a, b, tolerance=10):
    return all(abs(x - y) <= tolerance for x, y in zip(a, b))


def slide_to_screen(box, frame, point):
    """The screen position of a slide point, from the box on screen of an
    object whose slide frame is known."""
    scale = box["width"] / frame["w"]
    return (box["x"] + (point[0] - frame["x"]) * scale,
            box["y"] + (point[1] - frame["y"]) * scale)


def unused_designs(course):
    """Built-in design layouts in the course data that no slide uses."""
    used = {slide.get("master")
            for scene in course.get("scenes", [])
            for slide in scene.get("slides", [])}
    return sorted(m["id"] for m in course.get("masters", [])
                  if m["id"].startswith("design-") and m["id"] not in used)


def heading_font_files(course):
    """The media names of the faces of the theme's heading font."""
    family = course.get("theme", {}).get("heading_font")
    return sorted(f["src"] for f in course.get("fonts", []) if f.get("family") == family)


def slide_object(course, slide_index, object_id):
    slides = [s for scene in course["scenes"] for s in scene["slides"]]
    return next(o for o in slides[slide_index]["objects"] if o["id"] == object_id)


def screen_colours(page, box, frame, points):
    colours = []
    for point in points:
        x, y = slide_to_screen(box, frame, point)
        shot = page.screenshot(clip={"x": x, "y": y, "width": 1, "height": 1},
                               scale="css")
        colours.append(png_pixels(shot)[2](0, 0))
    return colours


def check_colours(page, element, frame, points, reference, distinct):
    width, height, pixel = png_pixels(reference.read_bytes())
    assert (width, height) == (SLIDE_W, SLIDE_H), "render the reference at --width 1280"
    expected = [pixel(x, y) for x, y in points]
    assert len(set(expected)) >= distinct, f"the points do not tell the design apart: {expected}"
    last = []

    def matches():
        # The player settles its size after the first frames, so the box is read again.
        last[:] = screen_colours(page, element.bounding_box(), frame, points)
        return all(close_colour(a, b) for a, b in zip(last, expected))

    for _ in range(100):
        if matches():
            return
        page.wait_for_timeout(100)
    raise AssertionError(f"colours differ from the design: {last} != {expected}")


def check_sample(page, origin, package, reference):
    course = json.loads((package / "course.json").read_text(encoding="utf-8"))
    assert unused_designs(course) == [], f"unused designs published: {unused_designs(course)}"
    fonts = heading_font_files(course)
    assert fonts, "the theme's heading font is not in the package"
    loaded = set()
    page.on("response", lambda r: loaded.add(r.url) if r.ok else None)
    page.goto(f"{origin}/index.html")
    click_button(page, "Play")
    layer = page.locator("#coursecraft_a11y")
    subtitle = slide_object(course, 0, "subtitle")
    words = subtitle["kind"]["text"]
    text = layer.get_by_text(words, exact=True).first
    text.wait_for(state="attached", timeout=60000)
    check_colours(page, text, subtitle["frame"], SAMPLE_POINTS, reference, 3)
    assert any(url.endswith(src) for url in loaded for src in fonts), (
        f"no heading font file was loaded: {fonts}")

    # The third slide has a title, a text and a button.
    for title in ("Before you start", "Start of the day"):
        click_button(page, "Next slide")
        layer.get_by_role("heading", name=title).wait_for(state="attached", timeout=60000)
    heading = layer.get_by_role("heading", name="Start of the day")
    body = slide_object(course, 2, "content")["kind"]["text"]
    button = layer.get_by_role("button", name="Why it matters", exact=True)
    button.wait_for(state="attached", timeout=60000)
    text = layer.get_by_text(body, exact=True).first
    follows = """([first, second]) => !!(first.compareDocumentPosition(second)
        & Node.DOCUMENT_POSITION_FOLLOWING)"""
    handles = [heading.element_handle(), text.element_handle(), button.element_handle()]
    assert page.evaluate(follows, handles[0:2]), "the title is not read before the text"
    assert page.evaluate(follows, handles[1:3]), "the text is not read before the button"
    heading.evaluate("el => el.focus()")
    page.keyboard.press("Tab")
    assert button.evaluate("el => el === document.activeElement"), (
        "Tab from the title does not reach the slide's button")


def check_empty(page, origin, reference):
    page.goto(f"{origin}/index.html")
    click_button(page, "Play")
    layer = page.locator("#coursecraft_a11y")
    button = layer.get_by_role("button", name="Continue", exact=True)
    button.wait_for(state="attached", timeout=60000)
    check_colours(page, button, EMPTY_BUTTON, EMPTY_POINTS, reference, 2)
    words = layer.inner_text().lower()
    assert PROMPT not in words, f"an empty place shows its prompt: {words!r}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write-empty-steps", type=Path,
                        help="write the script that makes the empty-places slide, then stop")
    parser.add_argument("--browser", choices=["chrome", "edge", "firefox"])
    parser.add_argument("packages", nargs="*", type=Path,
                        help="sample package, its reference PNG, empty package, its PNG")
    parser.add_argument("--screenshot-on-failure")
    parser.add_argument("--headed", action="store_true", help="Firefox: show a window")
    args = parser.parse_args()
    if args.write_empty_steps:
        args.write_empty_steps.write_text(json.dumps(EMPTY_STEPS), encoding="utf-8")
        return
    if not args.browser or len(args.packages) != 4:
        parser.error("give --browser and four paths")
    sample, sample_png, empty, empty_png = args.packages
    from playwright.sync_api import sync_playwright

    with sync_playwright() as browsers:
        if args.browser == "firefox":
            browser = browsers.firefox.launch(headless=not args.headed)
        else:
            channel = "msedge" if args.browser == "edge" else "chrome"
            browser = browsers.chromium.launch(channel=channel)
        page = browser.new_page()
        try:
            with DirectoryServer(sample, True) as origin:
                check_sample(page, origin, sample, sample_png)
            with DirectoryServer(empty, True) as origin:
                check_empty(page, origin, empty_png)
            print("design check ok", flush=True)
        except Exception:
            if args.screenshot_on_failure:
                page.screenshot(path=args.screenshot_on_failure)
            raise
        finally:
            browser.close()


if __name__ == "__main__":
    sys.exit(main())
