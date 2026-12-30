---
title: Every action, event and condition in triggers
description: The full list of what a trigger can do, when it can do it and what it can check first. One line and one example for each, in the order of the app.
---

# Every action, event and condition

A trigger says **what** happens (the action), **when** (the event) and, if you want, **only if** something is true (the condition). This page lists them all, grouped as in the **New trigger** window. If triggers are new to you, start with [How triggers work](/docs/interact/triggers).

To find a word on this page, press <kbd>Ctrl</kbd>+<kbd>F</kbd> (<kbd>⌘</kbd>+<kbd>F</kbd> on a Mac).

## Actions: what happens

### Most used

| Action | What it does | For example |
|---|---|---|
| **Jump to slide** | Opens the **Next** slide, the **Previous** one, the **Last visited**, a **Specific slide** or the first slide of a **Scene** | A *Continue* button goes to the next slide |
| **Show layer** | Opens a layer. **Other layers** says whether those already open stay | A click on *More* opens an explanation |
| **Hide layer** | Closes a layer. **This layer** is the one the trigger is on | A cross closes a window |
| **Change state** | Gives an object another look, or hides and shows it | A lamp goes from *Off* to *On* |
| **Set variable** | Changes a value: puts one in, adds, subtracts, takes one at random. See [Variables](/docs/interact/variables) | Add 1 to `Points` |
| **Open URL** | Opens a web address, or starts an email with `mailto:`. In **A new tab**, **The same window** or **A window with a size** | Open the rules on your intranet |
| **Open file** | Opens one of the course’s [resources](/docs/player/resources) or downloads it. Add the file there first | Download a checklist |

### Media and timing

| Action | What it does | For example |
|---|---|---|
| **Play media** | Starts a sound or a video on the slide | A loudspeaker icon plays a word |
| **Pause media** | Holds it where it is | Pause the video when a layer opens |
| **Play/pause media** | Starts it if it’s still, pauses it if it plays | One button for both |
| **Stop media** | Stops it. The next **Play media** begins at the start. It can stop the background sound too | A *Stop* button |
| **Stop all media** | Stops every sound and video of the slide. The background sound plays on | Silence before a question |
| **Pause timeline** | Stops the slide’s time, and what depends on it | Wait until learners click |
| **Resume timeline** | Lets the time run again | Go on after the click |
| **Go to a time on the timeline** | Moves to a time, a cue or the end | *Show me again* goes back to 0 |
| **Start timer** | Starts or resumes a [timer](/docs/interact/panels) | Start when learners say *Ready* |
| **Pause timer** | Holds it | Pause while help is open |
| **Reset timer** | Puts it back to its full time, stopped | Try again |

### Movement and effects

| Action | What it does | For example |
|---|---|---|
| **Move on path** | Moves an object along its [motion path](/docs/motion/paths) | The van drives to the shop |
| **Move back to start** | Brings a moved object back, at once or slowly | Put the van back |
| **Emphasize** | Makes an object pulse, shake, spin, grow and so on, once or several times | Shake a wrong answer |
| **Reset object states** | Gives the objects of the slide their first look again | *Start again* |
| **Set focus** | Moves the keyboard to an object. Good for people who don’t use a mouse | Go to the first field of a form |

### Questions and results

| Action | What it does | For example |
|---|---|---|
| **Submit question** | Checks the answer | Your own *Check* button |
| **Submit results** | Ends the quiz and sends the result | *Finish the test* |
| **Retry quiz** | Clears the answers and starts the quiz again | *Try again* on the results slide |
| **Review quiz** | Goes back through the questions with the answers shown | *See my mistakes* |
| **Print results** | Opens the results on a page ready to print | *Print* on the results slide |
| **Exit review** | Leaves the review | *Back to my result* |

### Course and player

| Action | What it does | For example |
|---|---|---|
| **Lightbox slide** | Opens another slide in a window over this one. The current slide waits | Look at a map, then go on |
| **Close lightbox** | Closes that window | A *Close* button on the map slide |
| **Complete course** | Marks the course as **Passed**, **Failed**, **Completed** or **Incomplete**. See [When a course is complete](/docs/publish/completion) | *I have read everything* |
| **Restart course** | Starts from the beginning. It can **Ask the learner** first | *Start again* on the last slide |
| **Exit course** | Closes the course | *Leave* |
| **Print slide** | Prints the slide as it is now | Print a filled-in plan |

### Advanced

| Action | What it does | For example |
|---|---|---|
| **Run JavaScript** | Runs your own code in the published course. See [JavaScript](/docs/interact/javascript) | Greet according to the time of day |

## Events: when it happens

Open the **Event** list under **When**. The fields below it change with the event.

![The Event list is open and shows the group Mouse and keyboard, from User clicks to Focus leaves](images/reference-events.webp)

### Mouse and keyboard

| Event | When | For example |
|---|---|---|
| **User clicks** | The learner clicks or taps an object, or presses <kbd>Enter</kbd> on it | The usual choice for buttons |
| **User double-clicks** | Two quick clicks | Open a folder, in training on a program |
| **User right-clicks** | The right button. On a phone, a long press | Show a menu, in training on a program |
| **User hovers over** | The pointer comes over an object. **Restore when the mouse leaves** undoes the action afterwards | Show a hint |
| **User stops hovering** | The pointer leaves | Take the hint away |
| **User clicks outside of** | A click anywhere else | Close a small window |
| **Key press** | A letter, a digit, an arrow, <kbd>Enter</kbd>, <kbd>Space</kbd> or <kbd>Esc</kbd>. Not while the learner types in a field | <kbd>H</kbd> opens help |
| **Dropped on** | An object lands on a target. See [Drag and drop](/docs/interact/drag-and-drop) | The jar lands in the glass bin |
| **Slider is released** | The learner lets go of a slider or a dial | Comment on the chosen value |
| **Player button is pressed** | **Next**, **Previous**, **Submit** or **Menu** in the player. It can still do its own job, or only what your trigger says | Show a reminder before the next slide |
| **Focus arrives on** | The keyboard reaches an object | Show a hint to people without a mouse |
| **Focus leaves** | The keyboard leaves it | Take the hint away |

::: tip Phones have no pointer
Nothing hovers on a touch screen. Never put something important behind **User hovers over** only.
:::

### Timeline and media

| Event | When | For example |
|---|---|---|
| **Timeline starts** | The slide opens, or the layer, if the trigger is on a layer | Set a variable at the start |
| **Timeline ends** | Its time is over | Go to the next slide by itself |
| **Timeline reaches** | A time or a cue comes | Light up a word as the voice says it |
| **Animation completes** | An entrance or a motion path is over | Show the text after the van stops |
| **Media starts** | A sound or video begins | Show *Listen* |
| **Media pauses** | It is paused | Show *Paused* |
| **Media reaches** | It comes to a certain time | Ask something at the 20th second |
| **Media ends** | It is over | Let *Continue* appear |
| **Video cue reached** | It comes to a cue you put in the video | Show the name of the tool on screen |
| **Timer ends** | The timer reaches zero | Show *Time is up* |

### Slide and layers

| Event | When | For example |
|---|---|---|
| **Slide is left** | The learner goes away. The trigger can’t send them elsewhere | Stop a sound, count a visit |
| **Layer is shown** | A layer opens | Pause the video |
| **Layer is hidden** | A layer closes | Go on with the video |

### Variables and objects

| Event | When | For example |
|---|---|---|
| **Variable changes** | The variable has a new value | Show *Well done* at 3 points |
| **State changes** | An object gets a certain look, or **Any state change** | Light the lamp when the switch is *On* |
| **Marker opens** | The learner opens a [marker](/docs/interact/hotspots) | Play its recording |
| **Marker closes** | The label closes | Stop the recording |
| **Objects intersect** | Two objects begin to touch | The person enters the danger area |
| **Objects stop intersecting** | They no longer touch | The warning goes away |

### Questions

| Event | When | For example |
|---|---|---|
| **User submits** | The learner presses **Submit** in the player | Stop the timer |
| **User selects a choice** | An answer is chosen, one you name or **Any choice** | Give a hint for a frequent mistake |

## Conditions: only if

Tick **Enable condition**, then **Add condition**. The trigger acts only if what you say is true at that moment.

| Condition | What it checks | For example |
|---|---|---|
| **Compare variable** | A variable against a value or against another variable | `Points` `>=` 3 |
| **Object state** | Whether an object **is** or **is not** in a state | *Switch* is *On* |
| **Object visited** | Whether the learner has used an object: clicked it, changed it or opened it | All three cards have been visited |
| **All of** | Every condition inside it is true | Name filled in *and* rules read |
| **Any of** | At least one is true | Manager *or* safety officer |
| **Not** | The condition inside it is false | Not a manager |

### Signs for numbers

| Sign | Read it as |
|---|---|
| `==` | is equal to |
| `!=` | is not equal to |
| `<`, `<=` | is less than, is less than or equal to |
| `>`, `>=` | is greater than, is greater than or equal to |

### Checks for text

For text you can use `==` and `!=`, and these:

| Check | True when the text |
|---|---|
| **contains** | has the word somewhere in it |
| **starts with**, **ends with** | begins or finishes with it |
| **equals (ignore case)**, **contains (ignore case)**, **starts with (ignore case)**, **ends with (ignore case)** | does so, no matter whether the letters are capital or small |
| **is empty** | has nothing in it |

For what learners type, choose a check that ignores case: *paris* and *Paris* are the same answer.

There is no *otherwise*. For the opposite case, add a second trigger with the opposite condition.

## Next

- [How triggers work](/docs/interact/triggers), with the reasons why one doesn’t act
- [Variables](/docs/interact/variables)
- [Find and fix problems](/docs/check/problems)
