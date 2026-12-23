---
id: "4-4-disk-hygiene"
title: "Lesson 4.4: Disk Hygiene"
track: "guided-learning"
module: 4
module_title: "Signals, Memory & Hardware Design"
step: 4
duration_min: 5
difficulty: "beginner"
modes: ["cli"]
prereqs: ["0-2-install-and-doctor"]
objectives:
  - "See what the board packages need on your disk"
  - "Remove only what you do not need"
---
Board packages are large. The one for the ESP32 brings compilers for a whole family of chips, and an update can leave the old version behind. After a year this can be many gigabytes.

## Predict

:::predict
You run `lowlvl-cli clean --dry-run`. How many files does it delete?
---
None. A **dry run** only reports what a real run would do.
:::

## Run

:::lab
```sh
lowlvl-cli clean --dry-run
```
:::

The report has two parts. The first shows how much space each folder uses. The second lists what you can remove. An `[x]` marks the groups that a real run removes unless you change the choice.

| Group | What it is |
|---|---|
| Installer archives | Downloads that are already unpacked |
| Older versions | Replaced by a newer version |
| Unused platforms | Not needed by any board in **My Boards** |
| ESP32 chip SDKs | For chips that you do not own |
| Caches | Results of earlier builds, and old logs |

## Investigate

The cleaner compares the packages with **My Boards**. If this list is empty, it cannot know which platforms you use. Plug in each of your boards once, or add them in the Boards Manager with `M`.

:::check Why is "Unused platforms" not selected at first?
( ) It never frees any space :: It can free a lot.
(x) You may still want a platform for a board that is not in My Boards :: So this choice is left to you.
( ) It would delete your sketches :: Sketches are never on the list.
:::

## Modify

Look only at the caches.

:::hint 1
The command has an option that limits it to some groups.
:::
:::hint 2
The option is `--only`, followed by the name of a group.
:::
:::hint 3
```sh
lowlvl-cli clean --only caches --dry-run
```
:::

## Make

Decide what you want to remove. Then run `lowlvl-cli clean`. It shows your choice and deletes nothing until you confirm.

:::check
- [ ] You know how much space your packages use
- [ ] Your boards are in **My Boards**
- [ ] You did a dry run before the real one
:::

:::deep-dive
All options are in [My Boards & Storage Cleanup](wiki:features/storage-cleanup).
:::
