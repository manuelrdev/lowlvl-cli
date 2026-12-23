---
id: "0-3-navigation"
title: "Lesson 0.3: Keyboard-First Navigation"
track: "guided-learning"
module: 0
module_title: "Ready to Build"
step: 3
duration_min: 6
difficulty: "beginner"
modes: ["playground", "sim", "hardware"]
prereqs: ["0-1-choose-your-lab"]
playground_example: "blink"
objectives:
  - "Move between the numbered windows without the mouse"
  - "Find any command by its name"
---
lowlvl-cli has numbered windows: **1** Home, **2** Code Studio, **3** Serial, **4** Plotter, **5** Libs & Pkgs and **6** Preferences. Windows 7 and 8 are optional and come in Module 5.

## Predict

:::predict
You are typing in the editor and want to see the Serial window. Why is the key `3` alone not enough?
---
In the editor, `3` types the digit 3. There you need [[Ctrl+3]] or [[Alt+3]]. Outside text fields the digit alone works.
:::

## Run

:::lab
Visit the windows 1 to 6.
:::

:::mode playground
Click the terminal once, but not the code. Then press the digits `1` to `6`.
:::
:::mode sim
In `lowlvl-cli`, press [[Alt+1]] to [[Alt+6]]. The simulator uses digits as well: `1` to `5` select its tabs.
:::
:::mode hardware
In `lowlvl-cli`, press [[Alt+1]] to [[Alt+6]]. On a Mac, [[Alt]] is the **Option** key.
:::

## Investigate

Three keys help you when you are lost:

| Key | What it does |
|---|---|
| [[F1]] | Opens the Command Palette. Type a part of a command's name |
| [[Esc]] | Goes back one step. Press it twice for Home |
| [[Alt+K]] | Lists every shortcut |

:::check You forgot the shortcut for the Boards Manager. What is the fastest way?
( ) Restart lowlvl-cli :: That does not show any shortcut.
(x) Press F1 and type "boards" :: The palette finds every command by name and also shows its key.
( ) Search the settings file :: It holds only the keys that you changed yourself.
:::

## Modify

Change the theme with the keyboard only. Then change it back.

:::hint 1
Themes are a command too.
:::
:::hint 2
Press [[F1]] and type `theme`.
:::
:::hint 3
[[F1]], type `theme`, [[Enter]]. Move with [[↑]] and [[↓]] to preview, then press [[Enter]] to keep a theme or [[Esc]] to cancel.
:::

## Make

:::check
- [ ] You reached all six windows without the mouse
- [ ] You ran a command from the palette
:::

:::deep-dive
All keys, and the terminal settings for Mac keyboards, are in [Keybindings](wiki:using/keybindings).
:::
