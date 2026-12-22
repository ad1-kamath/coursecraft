#!/usr/bin/env python3
"""Keyboard and download regression for the hello-course review copy."""

import argparse
import csv
import re
import time
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


def check(page, path):
    page.goto(path.resolve().as_uri())
    host = page.locator("#coursecraft_review")
    name = host.get_by_role("textbox", name="Your name", exact=True)
    draft = host.get_by_role("textbox", name="Comment", exact=True)
    add = host.get_by_role("button", name="Add comment", exact=True)
    save = host.get_by_role("button", name="Save", exact=True)
    export = host.get_by_role("button", name="Export comments (CSV)", exact=True)
    play = page.get_by_role("button", name="Play", exact=True)
    reviewer = "Ada Reviewer"
    comment = "Please fix the title on this slide"

    def tab_to(control):
        expect(control).to_be_enabled(timeout=30000)
        for _ in range(60):
            if control.evaluate("el => el === document.activeElement"):
                return
            # Towards the control: tabbing past the last one would leave the
            # page for the toolbar of a browser that shows its window.
            behind = control.evaluate("""el => {
                const now = document.activeElement;
                return !!now && now !== document.body &&
                    !!(now.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_PRECEDING);
            }""")
            page.keyboard.press("Shift+Tab" if behind else "Tab")
        expect(control).to_be_focused()

    def press(control):
        tab_to(control)
        page.keyboard.press("Enter")

    expect(name).to_be_attached(timeout=60000)
    expect(play).to_be_attached()
    tab_to(name)
    page.keyboard.type(reviewer)
    press(save)
    expect(name).to_have_count(0)
    press(play)
    expect(play).to_have_count(0)
    welcome = page.get_by_role("button", name="About this course", exact=True)
    expect(welcome).to_be_attached()
    press(add)
    expect(host).to_have_attribute("data-placing", "")
    page.keyboard.press("Escape")
    expect(host).not_to_have_attribute("data-placing", "")
    expect(welcome).to_be_attached()
    press(add)
    expect(host).to_have_attribute("data-placing", "")
    page.keyboard.press("ArrowRight")
    page.keyboard.press("Enter")
    expect(draft).to_be_focused()
    expect(welcome).to_be_attached()
    page.keyboard.type(comment)
    press(save)
    expect(draft).to_have_count(0)

    pin = host.get_by_role("button", name=re.compile("^Comment 1 by Ada Reviewer"))
    press(pin)
    row = host.locator('[data-review^="row-"]')
    expect(row).to_be_focused()
    expect(row).to_have_accessible_name(re.compile(comment))
    page.wait_for_function("text => JSON.stringify(localStorage).includes(text)", arg=comment)
    press(host.get_by_role("button", name="Reply", exact=True))
    expect(draft).to_be_focused()
    page.keyboard.type("Keep this draft")
    page.evaluate("""() => {
        window.originalURL = URL.createObjectURL;
        URL.createObjectURL = () => { throw new Error('test failure'); };
    }""")
    press(export)
    failure = "Comments could not be written as a CSV file."
    expect(page.locator('#coursecraft_a11y [aria-live="polite"]').first).to_have_text(failure)
    expect(host.locator('[data-review="export-failure"]')).to_have_text(failure)
    expect(draft).to_have_value("Keep this draft")
    page.evaluate("() => { URL.createObjectURL = window.originalURL; }")
    with page.expect_download() as download:
        press(export)
    with download.value.path().open(encoding="utf-8-sig", newline="") as stream:
        rows = list(csv.DictReader(stream))
    assert any(row["reviewer"] == reviewer and row["comment"] == comment
               and row["slide_id"] == "s-intro" and row["comment_id"] for row in rows), rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", choices=["chrome", "edge", "firefox"], required=True)
    parser.add_argument("page", type=Path)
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
            browser = browsers.chromium.launch(channel=channel)
        page = browser.new_page(accept_downloads=True)
        started = time.monotonic()
        # Kept for the failure report: a page that never starts says why here.
        events = []

        def note(kind, text):
            events.append(f"{time.monotonic() - started:6.1f}s {kind}: {text[:500]}")

        page.on("console", lambda message: note(f"console {message.type}", message.text))
        page.on("pageerror", lambda error: note("page error", str(error)))
        page.on("crash", lambda _: note("crash", "the page crashed"))
        try:
            check(page, args.page)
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
