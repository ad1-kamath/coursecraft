---
title: Hotspots, markers and spotlights on a picture
description: Let learners click parts of a picture, open small labels on a map or a machine, and dim the slide to show one thing. Three tools, step by step.
---

# Hotspots, markers and spotlights

These three work on top of a picture, a map or a screenshot. Each has its own job:

| | What learners see | Use it to |
|---|---|---|
| **Hotspot** | Nothing. A part of the picture answers their click | Let them find something by themselves |
| **Marker** | A small round button. A click opens a label | Explain the parts of a machine or a map |
| **Spotlight** | The slide goes dark, except for one place | Say *look here* |

## Make part of a picture clickable

A hotspot is an invisible area. You see it while you edit, as a striped shape with the word *Hotspot*. Learners don’t.

![The pointer turns into a hand over the pile of boxes. A click shows a text about how high to stack them](images/hotspots-result.mp4)

1. Put the picture on the slide.
2. Choose **Insert > Hotspot** and a shape: **Rectangle**, **Oval** or **Freeform**.
3. Draw it over the part that matters. A little larger than the thing is better, above all for fingers on a phone.
4. In **Properties**, give it a **Name**, such as *Boxes*. You will need it in triggers.
5. Under **Accessibility**, write a **Description**, such as *A tall pile of boxes*. A screen reader says it to people who can’t see the picture.
6. Add a [trigger](/docs/interact/triggers): **Show layer**, when the **User clicks** the hotspot.
7. Press <kbd>F12</kbd> to try it.

A hotspot does nothing until it has a trigger.

### Follow an irregular shape

With **Freeform** you click around the thing, corner by corner.

![Clicks around a pile of boxes draw a line. The last click, on the first point, closes the shape and makes the hotspot](images/hotspots-freeform.mp4)

- Click for each corner. <kbd>Backspace</kbd> takes back the last one.
- To finish, click the first point again, double-click, or press <kbd>Enter</kbd>.

::: tip Say that something can be clicked
Learners can’t see hotspots, so tell them what to do: *Click the three things that could hurt someone*. The pointer becomes a hand over a hotspot, but there is no pointer on a phone.
:::

### Answer the clicks that miss

To react to a wrong click, draw one large hotspot over the whole picture first, with a trigger that shows a layer with *Try again*. Then draw the small ones. The newest object lies on top, so a click on a small one never reaches the large one.

If the right spot should give points, use a hotspot question instead. See [Every kind of question](/docs/questions/kinds).

## Explain the parts with markers

A marker brings its own label, so it needs no layer and no trigger.

![A click on the round button opens the label Wet floor. A click elsewhere closes it](images/hotspots-marker-result.mp4)

1. Choose **Insert > Sliders & Markers > Marker**. It appears in the middle of the slide.
2. Drag it to its place.
3. In **Properties**, scroll to **Behaviour** and write a **Title** and a **Body**, the text under it.

![A marker on a wet floor, with its label open, and its settings on the right](images/hotspots-marker.webp)

| Setting | What it does |
|---|---|
| **Label width** | **Auto** fits the text. Without the tick you choose the width |
| **Label position** | The side where the label opens. **Auto** finds one with room |
| **Title**, **Body** | The two parts of the label. Keep the body to one or two sentences |
| **Icon** | **Info**, **Plus**, **Question**, **Star** or **Pin** |
| **Theme colour** | Takes the colour from the theme. Without the tick you choose another |

One label is open at a time. It closes when the learner opens another, clicks elsewhere or presses <kbd>Esc</kbd>.

To check that all the markers have been opened, use the condition **Object visited**. The events **Marker opens** and **Marker closes** can start a trigger, for example to play a recording.

For five markers, make one, get it right and copy it with <kbd>Ctrl</kbd>+<kbd>D</kbd> (<kbd>⌘</kbd>+<kbd>D</kbd> on a Mac).

## Show one thing with a spotlight

A spotlight lays a dark veil over the slide and leaves a hole where you want learners to look.

![The slide is dark except for a round window on the fire extinguisher. Then the light comes back](images/hotspots-spotlight.mp4)

1. Make sure that nothing is selected.
2. Choose **Insert > Sliders & Markers > Spotlight** and pick a shape for the hole.
3. Draw it around the thing.
4. In the **Timeline** panel, drag the ends of its bar to say when the spotlight starts and stops. See [The timeline](/docs/motion/timeline).

While you edit, you see only a dashed line, so the veil isn’t in your way.

::: tip Follow an object
Select the object first, then insert the spotlight. The hole takes its shape and size, and moves with it.
:::

### Change the veil and the hole

Select the spotlight and open **Spotlight Tools > Format**.

| Command | What it does |
|---|---|
| **Link Selected** | Lights up other objects too. Hold <kbd>Ctrl</kbd> and click them while the spotlight stays selected, then choose this |
| **Unlink** | Lets go of the objects. The hole stays where you put it |
| **Linked Objects** | The list of the objects it lights up |
| **Veil Colour**, **Opacity** | The colour of the dark part, and how dark it is |
| **Padding** | The space between a linked object and the edge of the hole |
| **Change Shape** | Another shape for the hole you drew |
| **Reveal**, **Hide** | How the light comes and goes: at once, slowly, or with the hole growing or closing in |

Clicks go through the veil, so learners can still use the buttons under it. To show a spotlight after a click, set its **Initial** state to **Hidden** and change it to **Normal** with a trigger, or put it on a [layer](/docs/interact/layers).

## Next

- [Layers](/docs/interact/layers), for what a hotspot opens
- [Pictures](/docs/objects/pictures)
- [Ready-made interactions](/docs/interact/ready-made), with a **Hotspot reveal** to start from
