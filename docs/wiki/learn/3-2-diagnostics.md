---
id: "3-2-diagnostics"
title: "Lesson 3.2: Read Compiler Errors"
track: "guided-learning"
module: 3
module_title: "Real-World Embedded Workflows"
step: 2
duration_min: 7
difficulty: "intermediate"
modes: ["playground", "cli"]
prereqs: ["1-1-blink"]
playground_example: "broken"
verify: "compile"
objectives:
  - "Jump from an error message to its line"
  - "Choose how errors are shown"
---
A compiler message has four parts: file, line, column and text.

```output title="An error"
Blink.ino:4:31 expected ';' before '}'
```

The compiler reports the place where it **noticed** the problem. The cause is often just before it.

## Predict

:::predict
A semicolon is missing at the end of line 4. Line 5 holds only `}`. Which line does the message name?
---
Line 4 or line 5. GCC notices the problem when it reads the `}`, and points to the end of the line before it. Always look at the line above as well.
:::

## Run

:::lab
The sketch has a mistake. Press **Verify**, read the message, repair the line and verify again. If the playground asks for a file, confirm with Enter.
:::

In the playground, the menu **Error style** switches between four styles. In `lowlvl-cli` they are in Preferences ([[Ctrl+,]]) under *Errors*.

| Style | Good for |
|---|---|
| Banner | Seeing that something is wrong |
| Inline | Several errors in their context |
| Toast | A clean screen |
| Drawer | Long lists |

## Investigate

[[F8]] jumps to the next problem and [[Shift+F8]] to the one before it. [[Ctrl+J]] opens the list of all problems.

**clangd** checks C++ while you type. For a sketch it needs one successful Verify first, because only then does it know the files of your board.

:::check One missing brace gives you 14 errors. Where do you start?
(x) At the first error :: The later ones are often only a result of it. Repair it and verify again.
( ) At the last error :: It is the farthest from the cause.
( ) At all of them, in any order :: You would repair lines that are correct.
:::

## Modify

Repair the sketch.

:::hint 1
Read the message aloud. It names the missing character.
:::
:::hint 2
Look at the end of the line with `pinMode`.
:::
:::hint 3
```cpp title="Solution"
void setup() {
  Serial.begin(115200);
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  delay(250);
}
```
:::

## Make

Make three mistakes on purpose, one at a time: misspell `digitalWrite`, remove a `}`, use a variable that does not exist. Write down what each message says.

:::check
- [ ] The repaired sketch builds with 0 errors
- [ ] You tried at least two error styles
- [ ] You know the message for each of your three mistakes
:::

:::deep-dive
[Editor, clangd LSP & Error UI](wiki:using/sdk-errors) lists formatting, static checks and the settings.
:::
