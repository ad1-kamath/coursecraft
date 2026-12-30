---
title: Shadows, 3-D and other effects
description: Give shapes, buttons and pictures a shadow, a glow, a reflection, soft edges or a 3-D look, make them see-through, or lay frosted glass over a photo.
---

# Shadows, 3-D and other effects

Effects change how an object looks without changing what it is. A soft shadow lifts a card from the slide, and soft edges let a photo melt into the background. You never need them, but one or two, used the same way everywhere, make a course look finished.

![Eight examples with their names: Shadow, Glow, Reflection, Soft Edges, 3-D Rotation, Bevel, Depth and Opacity](images/effects-examples.webp)

## Add an effect

1. Select a shape, a button or a picture. To treat several the same way, select them all.
2. Open the **Format** tab.
3. Click the arrow beside **Shape Effect**. For a picture the command is **Picture Effects**, and for a button **Button Effects**.
4. Point at a kind of effect, such as **Shadow**, and choose one from the list.

![The Shape Effect menu open on Shadow, with No Shadow, Soft, Lifted, Hard, Around, Inside Top and Inside Around](images/effects-menu.webp)

You can use more than one effect on the same object. To take one away, open the same list and choose its first line, for example **No Shadow**.

## Choose the right effect

| Effect | What it does | Choices | Good for |
|---|---|---|---|
| **Shadow** | Draws a shadow under the object, or inside its edges | **Soft**, **Lifted**, **Hard**, **Around**, **Inside Top**, **Inside Around** | Cards and buttons that should stand out |
| **Glow** | Puts a coloured light around the object | **Small glow**, **Medium glow**, **Large glow** | Drawing the eye to one thing |
| **Reflection** | Shows a faint copy below, as on a shiny table | **Faint**, **Short**, **Half**, **Half reflection, apart** and **Tall** | A product photo |
| **Soft Edges** | Fades the edges out | From 4 to 80 px | A photo on a coloured slide |
| **3-D Rotation** | Turns the object as if it stood in a room | **Swing Left**, **Swing Right**, **Lean Back**, **Lean Forward**, **Corner Left**, **Corner Right**, **Isometric Left**, **Isometric Right**, **Table Top** | A cover, or a screen shown at an angle |
| **Bevel** | Makes the edges look cut or rounded | **Soft Round**, **Deep Round**, **Chiselled**, **Stepped** | A raised button |
| **Depth** | Gives the object thickness, like a block | **Shallow**, **Medium**, **Deep** | A block seen from the side |

The isometric choices turn the object without making the far side smaller, as in a technical drawing.

::: warning Depth needs a rotation
Seen straight from the front, a block looks flat. If you choose **Depth** and nothing changes, choose a **3-D Rotation** too.
:::

With 3-D, only the picture or the fill turns. The text on a shape stays straight, so that people can read it, and so do the outline, the shadow and the glow.

## Make an object see-through

**Opacity** says how much an object hides what lies behind it. At 100% it hides everything, at 0% you can’t see the object at all.

1. Select the object.
2. In **Properties**, on the **Object** tab, drag **Opacity**, or click the number and type another.

Opacity fades the whole object, text included. To fade only the colour behind the text, change the colour of the fill instead: see [Shapes and lines](/docs/objects/shapes).

## Set an effect exactly

The menu holds ready-made choices. The exact values are in the **Properties** panel.

1. Open the effects menu and choose **Options…**. The settings open in **Properties**, under **Style**.
2. Change a number: drag it sideways, or click it and type.

![The Effects settings in Properties: a shadow with its colour, opacity, offsets and blur, then Glow, Soft edge, Reflection and the 3-D values](images/effects-panel.webp)

| Setting | What it does |
|---|---|
| **Shadow** | Turns the shadow on. **Inside** draws it within the edges |
| **Colour** and **Opacity** | The colour of the shadow and how strong it is. A pale shadow looks more natural than a black one |
| **Offset X** and **Offset Y** | How far the shadow moves to the right and down. A number below zero moves it left or up |
| **Blur** | How soft its edge is. At 0 the edge is sharp |
| **Add Shadow** | Adds another shadow to the same object, up to four in all |
| **Glow** | Turns the glow on, with its colour and size |
| **Soft edge** | How wide the faded edge is |
| **Reflection** | **Show reflection** turns it on, with its own settings |
| **3-D tilt** | Leans the object. Above zero the top moves away from you |
| **3-D turn** | Turns the object. Above zero the right side moves away from you |
| **3-D perspective** | How much smaller the far side looks. At 0 there is no difference |
| **3-D depth** | How thick the block is |
| **3-D bevel** | The shape of the edges, with its width and height |

Under **Style > More…**, objects such as text boxes and icons show only the effects they can have.

## Lay an object over a photo

Two more settings, at the end of the same list, mix an object with what lies behind it.

![On the left a panel like frosted glass over a photo, with the words Take the stairs; on the right the same photo tinted purple](images/effects-blend.webp)

**Backdrop blur** blurs what you see through the object, like frosted glass. It keeps a title readable on a busy photo.

1. Draw a rectangle over the photo and fill it with white.
2. Make the fill partly see-through. For example, type `#FFFFFF66` as the colour: the last two characters say how strong it is.
3. Select the rectangle and open **Properties > Style > More…**.
4. Set **Backdrop blur** to about 16.

**Blend mode** says how the colours of the object mix with those below it.

| Blend mode | Result |
|---|---|
| **Normal** | No mixing. The object covers what is behind it |
| **Multiply** | Darker, like coloured film on a photo. Good for giving photos the colour of your brand |
| **Screen** | Lighter, like two lamps on the same wall |
| **Overlay** | Stronger contrast: dark parts get darker, light parts lighter |
| **Darken** | Keeps the darker of the two colours |
| **Lighten** | Keeps the lighter of the two colours |
| **Soft light** | Like **Overlay**, but gentler |
| **Difference** | Shows how far apart the two colours are. For special looks |

::: warning Four on a slide
A slide draws these two settings for at most four objects, counted from the one furthest back. The others look normal.
:::

## Good to know

- Effects belong to the object as it normally looks. While you change one of its [states](/docs/interact/states), the effects menu is grey.
- Keep effects small. If people notice the shadow before the words, it is too strong.
- Check that the text is still easy to read. The [accessibility check](/docs/accessibility/check) helps you find weak contrast.
