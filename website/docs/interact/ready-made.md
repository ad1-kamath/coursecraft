---
title: Ready-made tabs, accordions, flip cards and more
description: Insert a finished interaction, such as tabs, flip cards or numbered steps, then put your own words in. See what each does and how to change it.
---

# Ready-made interactions

Tabs, cards that turn over, a process in four steps: CourseCraft builds them for you. You only replace the words. Everything is made of ordinary objects, [layers](/docs/interact/layers) and [triggers](/docs/interact/triggers), so you can also change how it works.

![Three tabs. A click on each lights it up and shows its text](images/ready-tabs.mp4)

## Insert one

1. Go to an empty slide, or one with a title only. Most interactions fill the slide.
2. Choose **Insert > Interaction**.
3. Click a card. The pieces appear on the slide, all selected.
4. Press <kbd>F12</kbd> and click around, to see how it works before you change it.

The pieces go below your title, or below any other text in the top third of the slide. Only a title in the middle of the slide gets covered: move it up before you insert.

![The Insert interaction window with its twelve cards](images/ready-gallery.webp)

If you chose the wrong one, <kbd>Ctrl</kbd>+<kbd>Z</kbd> (<kbd>⌘</kbd>+<kbd>Z</kbd> on a Mac) takes it all away in one step.

| Card | What learners do | Good for |
|---|---|---|
| **Tabs** | Click one of three buttons and read its text | Three sides of one subject |
| **Accordion** | Open a section under its heading, one at a time | Questions and answers |
| **Marker** | Click a dot to open a label | Parts of a picture. See [Hotspots, markers and spotlights](/docs/interact/hotspots) |
| **Scrolling panel** | Scroll through long content | See [Scrolling panels, timers and meters](/docs/interact/panels) |
| **Timer** | Watch the time run down | See the same page |
| **Progress meter** | See how far they are | See the same page |
| **Flip cards** | Turn three cards over, and back | Words and meanings, myths and facts |
| **Hotspot reveal** | Click numbered spots on a picture | A machine, a room, a form |
| **Process steps** | Follow four steps with **Next** and **Back** | A procedure |
| **Timeline** | Click five dates | The history of a company, a project plan |
| **Reveal grid** | Open six tiles, with a count of those they opened | Tips, rules, a team |
| **Scenario choice** | Read a situation, choose what to do and read what follows | Difficult talks, safety |

## Put your own words in

The words on the slide itself are easy to find: double-click them and type. The rest is in one of two places.

**On a layer.** The texts of tabs, sections, spots, dates and choices each have a layer of their own.

1. In the **Slide Layers** panel, click the layer, such as *Tab 2 content*.
2. Double-click the text and write yours. You can add pictures too.
3. Click **Base layer** to go back.

In the **Accordion**, each layer has its own copy of the three headings. When you change a heading, change it on the slide and on all three layers.

**In a state.** The back of a flip card and the open side of a tile are [states](/docs/interact/states) of the same object.

1. Select the card and open the **States** panel.
2. Click the state: **Back** for a card, **Revealed** for a tile.
3. Change its **Text**, and its **Fill** if you like.

![Two cards turn over and show their back, then the first one turns again](images/ready-cards.mp4)

## Check that everything can be read

The colours come from your theme, and the text on them is light or dark, whichever reads better. If you change a **Fill**, look at the text again in the preview.

Long texts need the same care. A panel, a card or an open section of the **Accordion** doesn’t grow with its text: shorten the text, or make the box taller on its layer.

## Add or remove a part

To remove a step, a tab or a tile, delete its button, its layer and the triggers that mention them. The [Problems](/docs/check/problems) list tells you if something still points to a missing part.

To add one:

1. Copy a button with <kbd>Ctrl</kbd>+<kbd>D</kbd> and drag it to its place.
2. In the **Slide Layers** panel, duplicate a layer and change its text.
3. In the **Triggers** panel, look at what a click on the old button does, and make the new button do the same with the new layer.

With many parts, this takes care. Two slides with three tabs each are often clearer than one with six.

![Next and Back move through four steps, and a click on a circle goes straight to that step](images/ready-steps.mp4)

## Know when learners have seen it all

**Reveal grid** counts for you: *3 of 6 explored*.

![Three tiles open one after the other, and the count below goes up to 3 of 6 explored](images/ready-grid.mp4)

For the others, let the *Continue* button wait: add the condition **Object visited** for each button. [States](/docs/interact/states) shows how, step by step.

## Use yours again

When an interaction looks the way you want, keep it. Next time, select the slide, choose **Home > Duplicate** and change the words. See [Add and arrange slides](/docs/slides/add).

## Next

- [Layers](/docs/interact/layers)
- [Triggers](/docs/interact/triggers)
- [Drag and drop](/docs/interact/drag-and-drop)
