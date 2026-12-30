---
title: Drag and drop, let learners move things on a slide
description: Make objects that learners can drag to the right place, show at once whether they are right, and send a wrong one back to where it was.
---

# Drag and drop

Moving things by hand is a good way to sort, match or put a scene in order. You choose what can be dragged and where it may land, and a trigger says what happens then.

![The jar dropped on the paper bin goes back to its place. The newspaper stays there, turns green and says Yes, paper](images/drag-result.mp4)

## Question or free interaction?

There are two ways, and they suit different needs.

| You want… | Use |
|---|---|
| Points, attempts, a **Submit** button, a result at the end | A drag question. See [Every kind of question](/docs/questions/kinds) |
| Practice with an answer at once, or a small game | Draggable objects, as on this page |

## Let the learner drag an object

First draw the things to move and the places to drop them. Give each a clear **Name** in **Properties**, such as *Newspaper* and *Paper bin*. Then, for each thing to move:

1. Select it.
2. In **Properties**, scroll to **Behaviour** and tick **Draggable**.
3. Under **Targets**, tick the places where it belongs. The newspaper belongs in the *Paper bin* only.
4. Press <kbd>F12</kbd> and try.

![The newspaper is selected. Under Behaviour, Draggable is ticked and Paper bin is its only target](images/drag-settings.webp)

| Setting | What it does |
|---|---|
| **Snap to centre** | On the target, the object moves to its middle. Turn it off when several things go to the same place, or they cover each other |
| **Return on miss** | Dropped anywhere else, the object goes back to where it was. Without the tick it stays where the learner leaves it |
| **Targets** | The objects that accept it. What counts is the middle of the dragged object: it must be over the target |

With only the right place ticked and **Return on miss** on, a wrong answer corrects itself: the object goes back.

## Say that it is right

Give the object a look for *right*, and change to it when it lands.

1. Select the newspaper. In the **States** panel choose **+ Add state > New state…** and call it *Right*.
2. Give this state a green **Fill** and the **Text** *Yes, paper*. [States](/docs/interact/states) explains the panel.
3. Choose **Insert > Trigger**. The action is **Change state**, *Newspaper* to *Right*.
4. Under **When**, choose the event **Dropped on**. **Draggable object** is *Newspaper*, **Target** is *Paper bin*.
5. Choose **Add**.

![The New trigger window. The newspaper changes to the state Right when it is dropped on the paper bin](images/drag-trigger.webp)

The **Targets** decide what can happen: **Dropped on** never fires for a place that isn’t ticked.

### Explain a wrong answer

To say why it’s wrong, tick the wrong bin as a target too. Then add a trigger with **Dropped on** the wrong bin that shows a [layer](/docs/interact/layers) with a hint. Remember that the object then stays in the wrong bin; the learner can drag it out again.

## Light up the place under the object

Select the target, choose **+ Add state** in the **States** panel and take **Drag over**. Give it a darker colour. It appears by itself while something that belongs there is held over it, with no trigger. An object that doesn’t belong there gives no sign, so leave this state out if you don’t want to give the answer away.

## Do something when everything is in place

Count the right answers with a [variable](/docs/interact/variables):

1. Create a number variable, `Sorted`, that starts at 0.
2. Give every thing one more trigger: **Set variable**, `Sorted`, **Add** 1, on **Dropped on** its bin. Add the condition that its state is not *Right*, so that nobody counts twice.
3. In the **Triggers** panel, put this trigger above the one that changes the state.
4. Add a last trigger: **Show layer** *Well done* when **Variable changes**, `Sorted`, with the condition `Sorted` `>=` 3.

::: tip Without a mouse
Everything here works with the keyboard too. <kbd>Tab</kbd> goes to an object, <kbd>Space</kbd> picks it up and holds it over the first place. The arrow keys go to the other places, <kbd>Space</kbd> drops it and <kbd>Esc</kbd> gives up. It needs no work from you.
:::

## When two objects touch

The events **Objects intersect** and **Objects stop intersecting** watch two objects, whoever moves them: the learner, a [motion path](/docs/motion/paths) or a trigger. Use them for a warning that appears while a person walks into a danger area, for example.

After the learner leaves the slide and comes back, dragged objects are at their first place again.

## Next

- [States](/docs/interact/states)
- [Every action, event and condition](/docs/interact/reference)
- [Every kind of question](/docs/questions/kinds)
