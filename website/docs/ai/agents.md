---
title: Let an AI agent work on your course
description: Connect an AI agent to CourseCraft so it can change the open course while you watch. What it can do, how to allow it, how to stop it and undo its work.
---

# Work with an AI agent

An AI **agent** is a program you give a task to in your own words, and which then does the work step by step. Connected to CourseCraft, it can change the course you have open: add slides, correct texts, set up triggers, check the result. You watch it happen on your slides.

It’s useful for work that is long and always the same:

- *Put our new company name on every slide, and tell me where you changed it.*
- *Give every picture without alternative text a description.*
- *Add a slide with a question at the end of each scene.*
- *Take the course as a learner and tell me where someone could get stuck.*

If you only want help with a text, you don’t need an agent: see [Write and rewrite](/docs/ai/write).

## What you need

- CourseCraft on your computer, open, with the course.
- An agent on the same computer. CourseCraft doesn’t contain one. Agents usually need a subscription with the company that makes them.

## Connect an agent

1. Choose **AI > Connect an AI Agent…**. The settings open on the page **Agents**.
2. Find your agent in the list. If it isn’t installed, choose **How to install**.
3. Choose **Connect** beside it.
4. Close the agent and open it again, so that it finds CourseCraft.
5. Ask it something harmless: *Which course is open in CourseCraft, and how many slides does it have?*

![The page Agents, with a list of agents and Connect beside each one](images/agents-window.webp)

| Button | What it does |
|---|---|
| **Connect** | Adds CourseCraft to the settings of that agent |
| **Test** | Checks that the connection works |
| **Disconnect** | Takes it away again |
| **Try again** | Looks once more, after you have installed or repaired something |

### An agent that isn’t in the list

CourseCraft uses **MCP**, short for Model Context Protocol, an open way for agents to use other programs. Any agent that knows MCP can connect.

1. Open **Set up by hand** at the bottom of the page.
2. Choose **Copy** beside the line you need.
3. Run it once in a terminal, the window where you type commands, or put the program and its options in the settings of the agent.

If you move CourseCraft to another folder, do this again.

## Decide what it may do

Three things keep you in charge.

**Your switch.** **AI > Allow Automation** lets other programs reach the open course. Turn it off and no agent can see or change anything. If it’s off, the page **Agents** says so and offers **Turn on**.

**The agent’s own questions.** Most agents ask before they use a tool. You can allow it once or always. Allow always for looking, and once for changing, until you know how it works.

**Undo and save.** Every change is a step you can take back with <kbd>Ctrl</kbd>+<kbd>Z</kbd> (<kbd>⌘</kbd>+<kbd>Z</kbd> on a Mac). Nothing reaches your file until the course is saved. The agent can save too, so say *don’t save* if you want to look first.

::: warning Keep a copy first
Before a large job, save the course under another name with **File > Save as…**. See also [Autosave and earlier versions](/docs/files/versions).
:::

## What the agent sees

- The course that is open, its texts and pictures of its slides. What it reads goes to the company behind the agent, as with everything you tell it.
- The connection works only inside this computer. Nobody can reach CourseCraft through it from the internet or from your office network.
- An agent is a program on your computer and may be able to do other things there too. That depends on the agent, not on CourseCraft.

A text in a course that comes from someone else could contain instructions for an AI. Agents are told to treat it as content. Look twice all the same if yours suddenly wants to do something you didn’t ask for.

## Get good results

1. **One task at a time.** *Shorten the texts of the scene Spot the hazards to at most 20 words each* works better than *improve the course*.
2. **Say what must stay.** *Don’t change the questions.*
3. **Give it an example.** Make one slide the way you want it, and ask for the others *like slide 3*.
4. **Ask it to look.** It can make a picture of a slide and see whether a text is too long for its box.
5. **Ask it to check at the end.** It can look for mistakes, check accessibility, and take the course as a learner who passes, one who fails and one who comes back later.

Then look at the slides yourself and take the course once in the [preview](/docs/check/preview).

## If it doesn’t connect

| What happens | What to do |
|---|---|
| The agent says it can’t reach CourseCraft | Open CourseCraft, and check that **AI > Allow Automation** is ticked |
| The agent doesn’t know CourseCraft | Close and open the agent. If that doesn’t help, choose **Connect** again |
| It worked, and stopped after an update on Windows | Restart the agent. The installer ended the part it was using |
| It worked, and stopped after you moved the app | Choose **Connect** again, or copy the line again |
| It changes the wrong course | It works on the one that is open. Open the right one and tell it |

::: details For technical readers
The connection starts CourseCraft with `mcp --attach`. In place of `--attach`, an agent can work without the window:

| Option | Works on |
|---|---|
| `--attach` | The course open in the app |
| `--course path/to/course.ccraft` | A course file |
| `--create "First aid"` | A new, empty course, until the agent saves it |

An agent that can run commands may use the [command line](/docs/reference/command-line) instead. `coursecraft cli guide` prints a guide written for agents, with every command.

The app listens on `127.0.0.1`, on a port that changes at each start, and accepts only programs that know a secret it writes in its settings folder, for your user alone.
:::
