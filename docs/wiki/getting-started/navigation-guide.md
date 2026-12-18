---
title: Navigation Guide
description: How this wiki is organized, how to search it, and where to go when you're stuck.
---
![Use the arrows or Tab to browse actions, recent projects and tools. Choose Check / Install Update to verify the download and restart automatically.](screenshots/home.svg)

Arrows follow the tool grid. Esc closes a dialog or clears a filter first, then goes back one screen at a time. Home remembers your selection. Ctrl+W closes the tab.

## Finding your way around

The wiki has five sections, in the order most people need them:

| Section | Read it when |
|---|---|
| [Getting Started](wiki:getting-started/why) | you want to know what lowlvl-cli is and get a first sketch running |
| [Installation](wiki:installation/install) | you're installing, moving or repairing lowlvl-cli |
| [Using lowlvl-cli](wiki:using/home-screen) | you want to learn the windows, keys, errors, serial tools and themes |
| [Hardware & Updates](wiki:hardware/boards-drivers) | a board isn't detected, or you're updating cores and firmware |
| [Reference](wiki:reference/doctor) | you're troubleshooting, or checking what a download contains |

The left sidebar lists every page; click a section name to open or close it. The page you're on is highlighted. On a phone, the **☰** button opens the sidebar. On wide screens, **On this page** on the right lists the sections of the current page and follows along as you scroll.

At the bottom of each page, **Previous** and **Next** take you through the wiki in order, so you can read it start to finish like a short book.

## Searching

Press [[Ctrl+K]] (or [[⌘+K]] on a Mac), or [[/]], from any page. Search looks through every page and section title and the text under it, so you can type a command (`--doctor`), a key (`Alt+M`), an error (`permission denied`) or a board name (`XIAO`).

- [[↑]] and [[↓]] choose a result, [[Enter]] opens it, [[Esc]] closes search.
- Results point at the exact section, not just the page.
- Search runs in your browser. Nothing you type is sent anywhere.

## Reading code blocks

There are two kinds of boxes with monospaced text:

```sh title="Something to run"
lowlvl-cli --doctor
```

Boxes like this one are commands or files you can use. The **Copy** button in the corner copies the whole box.

```output title="What you'll see"
7 ok, 0 warnings, 0 failures
```

Boxes with a dashed border and no Copy button show **output**: what the program prints. You don't type those.

When instructions differ between systems, you'll see tabs. The wiki picks your OS's tab for you and remembers the last one you clicked:

::: tabs
@@ macOS
On a Mac, this tab is selected for you.
@@ Windows
On Windows, this one is.
@@ Linux
And on Linux, this one.
:::

## Notes and warnings

> [!NOTE]
> Background that's useful but not required.

> [!TIP]
> A shortcut or a better way to do something.

> [!WARNING]
> Something that can go wrong if you skip it.

> [!CAUTION]
> Something that can damage a board, lose work or weaken security. Read these.

## Keys and menus

Keys look like [[Ctrl+R]]. Where macOS differs, both are given, for example [[Ctrl+Q]] / [[⌘+Q]]. On macOS, [[Alt]] is the **Option** key. Menu paths are written like *Home → Tools → Boards Manager*.

## Improving the wiki

Every page ends with **Edit this page on GitHub**. Fixes and clearer wording are welcome. Bug reports and questions go to the [issue tracker](https://github.com/manuelrdev/lowlvl-cli/issues).
