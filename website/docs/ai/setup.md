---
title: Set up AI in CourseCraft, online or on your computer
description: Connect an AI service or an AI that runs on your own computer to CourseCraft. What it costs, what is sent, where the key is kept, and what works without.
---

# Set up AI

CourseCraft can ask an AI to write a text, suggest questions or describe pictures. The AI isn’t inside CourseCraft: you choose one and connect it, once. All of this is optional. You can make a complete course without it.

![The AI tab, with buttons to write, add sound, make captions, ask questions and work with agents](images/write-tab.webp)

## What you can do without AI

Everything on the other tabs: slides, questions, triggers, themes, spelling, checks, publishing. Two things on the **AI** tab also work without a service, on your own computer and without a connection, after you download a model once: turning speech into text and timing words to a voice. See [Captions](/docs/media/captions).

## Choose where the AI comes from

| Choice | What you need | Cost | Where your text goes |
|---|---|---|---|
| **A plan you already pay for** | A subscription to one of the two agents in the list, installed on this computer | Part of your plan, within its limits | To the company of that plan |
| **An online service** | An account there and a key | You pay the service for what you use | To that service |
| **A program on this computer** | A program that runs AI models, and a computer with enough memory | Nothing | Nowhere. It stays on this computer |

If your organisation has rules about AI, ask first which service you may use. For confidential material, a program on your own computer is the safe choice, though small models write less well.

## Connect

Open the settings with **AI > AI Settings…**. The page **AI features** is the one you need.

### Use a plan you have

1. In **Use**, choose **Claude Code (your Claude plan)** or **Codex (your ChatGPT plan)**.
2. If it says **Not installed**, choose **How to install** and follow the page that opens.
3. When it’s ready, choose **Save**.

There is no key to copy. CourseCraft talks to the program on your computer, which uses your plan.

### Use an online service or a program on this computer

1. In **Use**, choose **An API endpoint**. An endpoint is the address where a service answers.
2. In **Provider**, choose the service. The address appears by itself in **Base URL**. For one that isn’t in the list, choose **Other** and type the address its instructions give.
3. In **Model**, type the name of the model, exactly as the service or the program writes it.
4. In **API key**, paste the key from your account with the service. Leave it empty for a program on this computer.
5. Choose **Test connection**. You should read **Connected to** and the name of the place.
6. Choose **Save**.

![AI settings with a program on this computer chosen. Below Test connection it says Connected to localhost](images/setup-connection.webp)

| Provider | What it is |
|---|---|
| **Ollama (on this computer)**, **LM Studio (on this computer)** | Programs that run a model here. Install one, download a model in it and start it before you test |
| **DeepSeek**, **OpenAI** | Online services |
| **Other** | Any service that speaks the same language as these, called *OpenAI-compatible* in its instructions |

An address on the internet must start with `https`. Only this computer may use `http`.

**Remove** forgets the connection and the key.

## Keep the key safe

An API key is like the number of a payment card: whoever has it can spend your money with that service.

- CourseCraft keeps it in its settings on this computer. It’s never written in your course or in what you publish, so you can share both.
- Don’t put it in an email or on a slide.
- Most services let you set a monthly limit. Set one, and you can’t get a surprise.
- If you think someone has seen it, delete it on the site of the service and make a new one.

## What is sent, and when

Nothing is sent until you ask for something, and only what is needed for it.

| You use | What the AI receives |
|---|---|
| **Insert Text** | Your request, the title and the text of the slide |
| **Edit Text** | The text you selected |
| **Summary** | The text of the scene, or of the course |
| **Quiz** | The text of the scenes you ticked |
| **Suggest Alt Text** | The pictures, and a little of the text near them |
| **Translate with AI…** | The texts to translate |
| **AI Panel** | What you write, and the slide or the selected text if you tick that |
| **Course from Document…** | The text of your document |

Before a long job the window says how much goes, and to whom. Remove names and personal data from your texts first: an online service has no need of them.

## Set up sound

The page **Audio** is for reading a text aloud and for turning speech into text with an online service. Each has its own model. If a box is empty, that feature stays off.

| Setting | What it’s for |
|---|---|
| **Speech-to-text model** | Writes down what a recording says, for [captions](/docs/media/captions) |
| **Text-to-speech model**, **Voice** | Read a text aloud, for [narration](/docs/media/narration) |
| **Manage speech models…** | Downloads models that write down speech on this computer, without a service |

A plan from the first list doesn’t do sound. For that you need an endpoint, or a model on this computer.

## If it doesn’t work

| What you see | What to try |
|---|---|
| A window says **AI isn’t set up yet** | Choose **Open AI settings** and follow the steps above |
| The test can’t reach a program on this computer | Start the program, and check that its server is on |
| The test says the key is wrong | Copy it again, without spaces before or after |
| The test says the model isn’t there | Look at the exact name in the service or the program |
| Answers are slow or strange | The model is small, or too large for your computer. Try another |

## Next

- [Write and rewrite](/docs/ai/write) with AI.
- [Make a course from a document](/docs/ai/course).
