---
title: Add a chart to a slide
description: Turn numbers into a column, bar, line, pie or doughnut chart. Type the data or paste it from a spreadsheet, then set the labels, colours and axes.
---

# Charts

A chart turns numbers into a picture, so that people see in a second what a list of figures hides. Use one when the point is a comparison or a change, such as fewer accidents each year. If people need the exact figures, use a [table](/docs/objects/tables).

## Add a chart

1. Choose **Insert** and click the arrow under **Chart**.
2. Choose a kind, for example **Column chart**. The chart appears with invented numbers.
3. Double-click the chart. The **Chart data** window opens.
4. Replace the names and the numbers with yours.
5. Choose **Apply**.

![The Chart data window with four years as categories, and two series named Warehouse and Office](images/charts-data.webp)

Two words help you here:

- A **category** is what you compare, such as the years. Each one has a row in the window.
- A **series** is a set of numbers with the same colour, such as the accidents in the warehouse. Each one has a column in the window.

::: tip The numbers are part of the course
The chart keeps its own copy of the numbers. If your spreadsheet changes later, open **Chart data** and change them here too.
:::

## Choose the right kind

![The seven kinds of chart: column, stacked column, bar, stacked bar, line, pie and doughnut](images/charts-types.webp)

| Kind | Use it to show |
|---|---|
| **Column chart** | A comparison between a few things or years |
| **Stacked column chart** | A total, and what it is made of |
| **Bar chart** | A comparison between things with long names, which fit better beside a bar |
| **Stacked bar chart** | A total and its parts, with long names |
| **Line chart** | A change over time, with many dates |
| **Pie chart** | The parts of a whole. Use up to five parts, and one series |
| **Doughnut chart** | The same as a pie, with a lighter look |

To change the kind later, select the chart and choose **Chart Type** on the **Design** tab beside **Chart Tools**. The numbers stay.

## Change the numbers

Double-click the chart, or choose **Edit Data…** on the **Design** tab.

| Command | What it does |
|---|---|
| **Add category**, **Add series** | Adds a row or a column. A chart holds up to 100 categories and 12 series |
| The arrows | Change the order |
| The bin | Deletes the row or the column |
| **Paste from spreadsheet** | Fills the window with numbers you copied |
| **Copy data** | Copies everything, to paste it into a spreadsheet |

If you have no number for a place, leave it empty. The chart shows a gap, which is not the same as 0.

### Paste from a spreadsheet

1. In the spreadsheet, select the cells, with the names in the first row and in the first column. Copy them.
2. In **Chart data**, choose **Paste from spreadsheet**. An empty box appears.
3. Click in the box and press <kbd>Ctrl</kbd>+<kbd>V</kbd> (<kbd>⌘</kbd>+<kbd>V</kbd> on a Mac).
4. Choose **Replace grid**. The new numbers take the place of the old ones.
5. Choose **Apply**.

It’s quicker without the box: click a cell of the numbers in **Chart data** and press <kbd>Ctrl</kbd>+<kbd>V</kbd>. If what you copied has names in its first row and column, it replaces the whole table. Numbers alone go in from the cell you clicked.

## Add a title and labels

Select the chart. The most used settings are on the **Design** tab, and all of them are in **Properties**, under **Chart**.

![A chart named Accidents each year with a number on each column, and its settings in Properties](images/charts-options.webp)

| Setting | What it does |
|---|---|
| **Title** | A line above the chart. Say what the numbers are, such as “Accidents each year” |
| **Legend** | The list that says which colour is which. Put it at the **Bottom**, **Top**, **Left** or **Right**, or choose **None** |
| **Value labels** | Writes the number on each column, bar or point. In a pie or a doughnut you choose between the value, the percentage, both or nothing |
| **Patterns** | Adds stripes and other patterns to the colours of columns and bars. It helps people who can’t tell the colours apart |
| **Number format** | **Integer** has no decimals, **Decimal** has them, and **Percent** adds the % sign to your number. **Auto** decides for you |
| **Prefix**, **Suffix** | A few characters before or after each number, such as `€` or ` kg` |

## Set the axes

The axes are the two edges with the names and the numbers. Pie and doughnut charts have none.

| Setting | What it does |
|---|---|
| **Category axis** | A title for the edge with the names, such as “Year” |
| **Value axis** | A title for the edge with the numbers, such as “Accidents” |
| **Min**, **Max** | Where the numbers start and end. Leave them empty to let CourseCraft decide |

::: warning Start at zero
Keep **Min** at 0 for columns and bars. If the edge starts at 50, a small difference looks huge.
:::

## Change the colours and the text

| Setting | What it does |
|---|---|
| **Series colours**, **Slice colours** | The colour of each series, or of each slice of a pie or a doughnut |
| **Auto** | Gives the choice back to CourseCraft. It takes colours from your theme that people can tell apart, and changes them when the theme changes |
| **Font**, **Text size**, **Style** | The look of all the text in the chart |
| **Text colour**, **Background** | The colour of the words, and of the area behind the chart |

## Help people who can’t see the chart

Programs that read the slide aloud get the numbers of a chart as a table. Add the message in one sentence: in **Properties**, under **Accessibility**, write it in **Description**. For example, “Accidents in the warehouse fell from 24 to 7 in four years.”

## Related

- [Tables](/docs/objects/tables), for the exact figures.
- [Variables](/docs/interact/variables), to show a number that changes while people take the course.
