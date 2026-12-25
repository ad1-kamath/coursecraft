"""Builds 'Slide designs', a short course that shows the built-in slide designs and the Harbour theme pack.

Eight slides on eight designs: a cover, a section, text with a layer, two columns, a picture, a quote, a question
and a closing slide. Run from the repository root:
    python3 examples/slide-designs/build.py
It uses `cargo run -p coursecraft-cli`, rewrites examples/slide-designs/course.json and its media/fonts, and
checks the result with validate and a11y-check. The picture is a picture from the Safety basics example.
"""
import json
import os
import shutil
import subprocess
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))


def cli(*args):
    subprocess.run(["cargo", "run", "--quiet", "-p", "coursecraft-cli", "--", *args], cwd=ROOT, check=True,
                   stdout=subprocess.DEVNULL)


steps = []


def step(command, **params):
    steps.append({"command": command, "params": params})


def slide(design, sid, title, after):
    step("slide.add_with_layout", layout="builtin:" + design, after=after)
    step("slide.update", slide=sid, title=title, title_from_slide=False)


def fill(sid, place, text):
    """Fill the text place `place`; the title is filled already."""
    if place != "title":
        step("slide.fill_placeholder", slide=sid, placeholder=place)
    step("text.set", slide=sid, object=place, text=text)


# `new` makes slide1; the ids below are what the engine gives the slides added after it.
slide("cover-type", "slide2", "Welcome", "slide1")
fill("slide2", "title", "Looking after a workshop")
fill("slide2", "subtitle", "A short tour of one tidy working day")

slide("section-number", "slide3", "Before you start", "slide2")
fill("slide3", "number", "01")
fill("slide3", "title", "Before you start")
fill("slide3", "content", "Two minutes of checking saves an hour of putting right.")

slide("text-panel", "slide4", "Start of the day", "slide3")
fill("slide4", "title", "Start of the day")
fill("slide4", "content", "Walk the floor, clear the walkways and check that the guards are in place.")
step("object.add", id="more", slide="slide4", name="More button",
     kind={"type": "button", "label": "Why it matters"}, frame={"x": 640, "y": 590, "w": 240, "h": 56})
step("layer.add", id="why", slide="slide4", name="Why it matters")
step("layer.update", slide="slide4", layer="why", pause_base_timeline=True, prevent_base_clicks=True)
step("object.add", id="why-card", slide="slide4", layer="why", name="Card",
     kind={"type": "shape", "shape": "rounded_rectangle", "fill": "#FFFFFF"},
     frame={"x": 320, "y": 210, "w": 640, "h": 300})
step("object.add", id="why-text", slide="slide4", layer="why", name="Reason",
     kind={"type": "text", "text": "Most trips and cuts happen when something is left where it should not be.",
           "style": {"font": "Inter", "size": 28, "color": "#14213D", "align": "center"}},
     frame={"x": 360, "y": 260, "w": 560, "h": 140})
step("object.add", id="why-close", slide="slide4", layer="why", name="Close button",
     kind={"type": "button", "label": "Close"}, frame={"x": 540, "y": 420, "w": 200, "h": 56})
step("trigger.add", slide="slide4",
     trigger={"when": {"event": "click", "object": "more"}, "action": {"action": "show_layer", "layer": "why"}})
step("trigger.add", slide="slide4", layer="why",
     trigger={"when": {"event": "click", "object": "why-close"}, "action": {"action": "hide_layer", "layer": "why"}})

slide("two-columns", "slide5", "Two habits", "slide4")
fill("slide5", "title", "Two habits")
fill("slide5", "content", "Put each tool back as soon as you have finished with it.")
fill("slide5", "content2", "Wipe up a spill at once, then say what caused it.")

slide("picture-edge", "slide6", "Spills", "slide5")
fill("slide6", "title", "Spills")
fill("slide6", "content", "Put out the sign, mop it up and keep people clear until the floor is dry.")
step("slide.fill_placeholder", slide="slide6", placeholder="picture", size=[1.0, 1.0],
     kind={"type": "image", "src": "spills.jpg",
           "alt": "A mop, a bucket and a wet floor sign beside a spill in a corridor."})

slide("quote", "slide7", "A good rule", "slide6")
fill("slide7", "quote", "Leave the place ready for the next person.")
fill("slide7", "name", "A workshop rule of thumb")

# A question slide keeps its own question layout; its design gives it the title and the background.
step("slide.add", id="check", title="A quick check", after="slide7")
step("question.insert", slide="check", kind="multiple_choice", prompt="What do you do first when you see a spill?",
     correct_feedback="Yes. Wipe it up before someone slips.", incorrect_feedback="Deal with the spill first.")
step("question.set", slide="check", question={
    "kind": "multiple_choice", "prompt": "What do you do first when you see a spill?",
    "choices": [{"id": "a", "text": "Wipe it up", "correct": True},
                {"id": "b", "text": "Walk around it", "correct": False},
                {"id": "c", "text": "Leave it for later", "correct": False}],
    "points": 10, "attempts": 1, "correct_layer": "Correct1", "incorrect_layer": "Incorrect1"})
step("slide.set_design", slides=["check"], design="builtin:margin-title")

slide("closing", "slide8", "That is all", "check")
fill("slide8", "title", "That is all")
fill("slide8", "content", "A tidy workshop is a safer one.")
fill("slide8", "next", "Next: walk your own floor.")

step("course.add_finish_button")
step("object.set_frame", slide="slide8", object="button1", frame={"x": 594, "y": 432, "w": 160, "h": 48})
step("slide.delete", slide="slide1")

with tempfile.TemporaryDirectory() as work:
    blank = os.path.join(work, "blank.json")
    designed = os.path.join(work, "designed.json")
    script = os.path.join(work, "script.json")
    os.makedirs(os.path.join(work, "media"))
    shutil.copy(os.path.join(ROOT, "examples", "safety-basics", "media", "spills.jpg"),
                os.path.join(work, "media", "spills.jpg"))
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f)
    cli("new", blank, "--title", "Slide designs")
    cli("run", blank, script, "-o", designed)
    shutil.rmtree(os.path.join(HERE, "media"), ignore_errors=True)
    cli("apply-pack", designed, "builtin:harbour", "-o", os.path.join(HERE, "course.json"))

course = os.path.join(HERE, "course.json")
cli("validate", course)
cli("a11y-check", course)
print("wrote", course)
