---
title: How triggers work, step by step
description: Make buttons and objects respond in your eLearning course. Add a trigger, read it as a sentence, set conditions and find out why one doesn’t work.
---

# How triggers work

A trigger is a rule you give to the course: *when this happens, do that*. Everything a learner can do beyond reading and clicking Next is made with triggers: opening a tip, going to another slide, changing a colour, counting points.

Every trigger is one sentence:

> **Show layer First minute** when **the user clicks Show me**

The first part is the **action**, what the course does. The second is the **event**, what must happen first. A third part, the **condition**, is optional and starts with *if*.

## Add your first trigger

This slide has a button, **Show me**, and a hidden [layer](/docs/interact/layers) with the answer. A layer is a sheet on top of the slide that waits until something shows it. The trigger connects the two.

1. Click the button to select it.
2. Open the **Triggers** panel, on the right beside **Properties**, and choose **+ Add trigger**.
3. In the list on the left, choose the action. Here it is **Show layer**.
4. On the right, complete the action. **Layer** says which one to show.
5. Look at **When**. Because you selected the button first, it already says **User clicks** and *Show me*.
6. Read the sentence under **Trigger summary**. If it says what you want, choose **Add**.

![The New trigger window. Five numbers mark the list of actions, the settings of the action, the event, the condition and the summary](images/triggers-window.webp)

1. The actions, with the ones you’ll need most at the top. Scroll for the others.
2. The settings of the chosen action. They change with each action.
3. The event, and the object it is about.
4. The condition. Leave it off for now.
5. The whole trigger as a sentence.

Now press <kbd>F12</kbd> to try the slide.

![A click on Show me opens a box that says to cool the burn under running water for 20 minutes](images/triggers-result.mp4)

::: tip If Add stays grey
The words at the bottom left say what is missing, for instance *Choose an object*.
:::

There are other ways to the same window:

- **On Click**, in the **Button Tools** tab that appears when a button is selected.
- Right-click an object and choose **Add trigger…**.
- **Insert > Trigger**.

## Read the triggers of a slide

The **Triggers** panel lists the triggers of the slide you are on. The number in its name says how many there are. Select an object and its triggers are coloured.

![The Triggers panel with three triggers. The two that belong to the selected button Go on are highlighted, and small buttons stand under the last one](images/triggers-panel.webp)

Triggers live where their objects are. While you work on a layer, the panel says **On layer** and lists only the triggers of that layer. If one seems to have gone, choose **Base** above the slide.

## Change a trigger

- **One word of it**: click an underlined word, such as the name of the layer, and choose another.
- **All of it**: click the trigger, then the pencil. Or double-click it.

The other buttons, from left to right, move the trigger up, move it down and delete it. The **⋯** button has three more commands:

| Command | What it does |
|---|---|
| **Duplicate** | Makes a second one below. Good when the new trigger differs by one word |
| **Copy** | Copies it, for another object or another slide |
| **Disable** | Switches it off without deleting it. It says **Off** until you choose **Enable** |

### Give the same trigger to other objects

1. Click the trigger and choose **⋯ > Copy**.
2. Select the other object, or several objects.
3. Choose **Paste**, at the top of the panel.

Each selected object gets the trigger, with its own name in the sentence. You can paste on another slide too. CourseCraft leaves out a trigger that needs a layer or an object the other slide doesn’t have, and says so at the bottom of the window.

To copy or delete several triggers together, hold <kbd>Ctrl</kbd> (<kbd>⌘</kbd> on a Mac) and click each one.

## Do several things with one click

A trigger does one thing. For two things, add two triggers with the same event. A **Start** button could play a sound and then go to the next slide.

They run **from top to bottom**, and the order matters:

- Drag a trigger up or down, or use its arrows.
- Put **Jump to slide** last. When the learner leaves the slide, the triggers below it for the same click don’t run.
- Set a [variable](/docs/interact/variables) before the trigger that checks it.

## Run a trigger only if something is true

A condition is a question the course asks at that moment. If the answer is no, the trigger does nothing.

Say that **Go on** must work only after the learner has opened the tip:

1. Add a trigger to **Go on**, or edit the one it has. The action is **Jump to slide**, the target **Next**.
2. Tick **Enable condition**.
3. In the first box, choose **Object visited**.
4. Choose the object, *Show me*, and leave **has been visited**.

![The condition says Object visited, Show me, has been visited. The summary reads Jump to next slide when the user clicks Go on if Show me has been visited](images/triggers-condition.webp)

These are the questions you can ask:

| Condition | Asks | Example |
|---|---|---|
| **Object visited** | Has the learner used this object? | The learner has clicked the *Fire* card |
| **Object state** | Does the object have this look now? | The button is Selected |
| **Compare variable** | What is in the variable? | `points` is at least 3 |
| **All of** | Are all of these true? | The three cards have been visited |
| **Any of** | Is at least one of these true? | The learner chose *Kitchen* or *Canteen* |
| **Not** | Is this false? | The opposite of any other condition |

With **All of**, **Any of** and **Not**, use **+ Add comparison** and **+ Add object state** to add the questions inside. [Every action, event and condition](/docs/interact/reference) has the details.

### Otherwise, do something else

A click on **Go on** that does nothing looks like a broken course. Tell the learner what is missing with a second trigger, whose condition is the opposite:

1. Click the first trigger and choose **⋯ > Duplicate**.
2. Edit the copy. Change the action to **Show layer** and choose a layer that says *Click Show me first*.
3. In the condition, change **has been visited** to **has not been visited**.

![Go on first shows Click Show me first. After a click on Show me, Go on opens the next slide](images/triggers-otherwise.mp4)

One of the two always runs, never both.

::: warning When the first trigger changes what the second one checks
Triggers for the same click run one after the other, and each looks at how things are at that moment. If the first one sets `points` to 3, the second one already sees 3. When both seem to run, put them in the other order.
:::

## Find out why a trigger doesn’t work

The preview can tell you. Press <kbd>Shift</kbd>+<kbd>F12</kbd> to preview the course, then <kbd>F4</kbd> to open **Why?**. Click your object again. The panel says which triggers ran, which were skipped and for what reason.

![The preview with the Why panel. After a click on Go on it says that trigger 2 was skipped and trigger 3 showed the layer Not yet](images/triggers-why.webp)

**Open trigger** closes the preview and shows you the trigger, selected in the panel. In the reasons an object can appear with its **ID**, a short technical name, which you find in **Properties > Object > Advanced**.

If there is nothing in the panel after your click, or the reason isn’t clear, go through this list:

| What you see | What to check |
|---|---|
| Nothing happens at all | The trigger belongs to another object, often one placed under or over this one. Read its sentence again |
| The click never arrives | A layer on top blocks the slide, or the object is disabled or hidden. **Why?** says so |
| It worked before | It may say **Off**. Or you deleted the layer it used: CourseCraft then deletes the trigger too, and tells you at the bottom of the window |
| **Jump to slide** does nothing in the preview | <kbd>F12</kbd> plays only one slide. Use <kbd>Shift</kbd>+<kbd>F12</kbd> |
| Only the first trigger of a click works | It is **Jump to slide**. Move it to the end |
| It never runs, though the condition looks right | A text must match exactly, capital letters too. Choose **equals (ignore case)** |

A line at the top of the panel, such as *1 trigger on this slide needs attention*, points to a trigger that can’t work as it is. **Fix the first one** takes you there.

## Find a trigger in a long course

- From three triggers on, the panel has a box to **filter** them by any word, and a menu to group them **By object** or **By event**. In a group you see what one button does, all together.
- The small list at the top of the panel opens **All triggers**, with those of the whole course. Search, or tick **Only with a problem**. Click one to go to it: the panel shows it selected. Tick several to turn them on or off, or delete them.

## Next

- [Every action, event and condition](/docs/interact/reference)
- [Buttons](/docs/interact/buttons), [States](/docs/interact/states) and [Layers](/docs/interact/layers), the three things you’ll use triggers for most
