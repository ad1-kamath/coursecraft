---
title: Run JavaScript in a course
description: For people who write code. Read and change variables and jump to a slide from your own JavaScript, and know where it runs and what the limits are.
---

# JavaScript

JavaScript is a programming language that browsers understand. With it, a course can do things that have no action of their own, such as looking at the clock. You need to know the language: if you don’t, you can skip this page, and nothing in the rest of the documentation depends on it.

Before you write code, look at the [list of all actions](/docs/interact/reference). Calculations, random numbers and conditions don’t need any code.

## Add a script

This example greets learners according to the time of day.

1. Create a text [variable](/docs/interact/variables) with the name `Greeting`.
2. Write `%Greeting%` in a text on the slide.
3. Choose **Insert > Trigger**. In the list on the left, under **Advanced**, choose **Run JavaScript**.
4. Write the code in the **Code** box.
5. Under **When**, choose the event. Here **Timeline starts** is best: the text is ready when the slide opens.
6. Choose **Add**.

![Run JavaScript is chosen in the New trigger window, with three lines of code in the Code box](images/javascript-code.webp)

```js
const hour = new Date().getHours();
const text = hour < 12 ? "Good morning" : "Good afternoon";
CourseCraft.setVar("Greeting", text);
```

::: warning The preview doesn’t run it
JavaScript runs in the published course only. In the preview, the effect log (<kbd>F2</kbd>) says *JavaScript runs in the published course*, and shows that the trigger fired. To test the code, [publish for the web](/docs/publish/web) and open the result.
:::

## Talk to the course

Your code has an object, `CourseCraft`, with three functions.

| Function | What it does |
|---|---|
| `CourseCraft.getVar("Name")` | Gives the value of a variable: a text, a number, or `true` or `false`. It reads the built-in ones too, such as `Course.Progress`. A name that doesn’t exist gives `undefined` |
| `CourseCraft.setVar("Name", value)` | Changes one of your variables. Triggers with the event **Variable changes** fire, as they do after **Set variable** |
| `CourseCraft.jump("slide-id")` | Goes to a slide. It wants the slide’s ID from the course file, not its title |

The value must be of the right type. A text in a number variable is ignored: write `5`, not `"5"`.

In the same script, `getVar` answers with the value you have already set. The triggers and the texts of the slide see it when the script ends. The built-in variables keep the value they had when the script started.

::: tip Jump without an ID
Let the script change a variable, and let a trigger do the rest: **Jump to slide** when **Variable changes**. The trigger keeps working when you move or copy slides.
:::

## Where it runs

| Course opened… | What the code can use |
|---|---|
| in a browser, from a website or an LMS | Everything a page can use, `window` and `document` included |
| in the CourseCraft player on a computer | The language and `CourseCraft`. There is no `window` or `document`, no network and no files |
| in the preview, in a video, on paper | It doesn’t run |

If the course may be opened in more ways than one, use only the language itself and `CourseCraft`.

## Limits

- The code of one trigger can be 64 KB long.
- `CourseCraft` works only while the script runs. Inside `setTimeout`, a promise or an event of the page it does nothing. To wait, use a [timer](/docs/interact/panels) or a cue on the timeline, and run a second script then.
- One script may call `setVar` and `jump` 1,024 times in all.
- In the player on a computer, a script is stopped after one second.

## When something goes wrong

A mistake in the code never stops the course: the script ends and the learner goes on. The message is in the console of the browser, which opens with <kbd>F12</kbd> in most of them. Look there for a wrong name or a wrong type too.

## Keep it safe

In a browser, your code can do whatever the page can do, in the learner’s name.

- Use only code you understand, or that comes from somebody you trust. This holds for code an AI wrote as well.
- Never write passwords or keys in it. Anyone who opens the course can read them.
- Ask before you send anything about learners to another website. In many countries there are laws about it.
- Don’t reach into the player’s own parts through `document`. They may be different in the next version.
- Tell the people who run your LMS. Some don’t allow courses that load things from other addresses.

## Next

- [Variables](/docs/interact/variables)
- [Web pages and Lottie animations](/docs/media/web), to show a page of your own on a slide
- [Triggers](/docs/interact/triggers)
