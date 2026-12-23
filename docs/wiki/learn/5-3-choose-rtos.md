---
id: "5-3-choose-rtos"
title: "Lesson 5.3: Choose an RTOS"
track: "guided-learning"
module: 5
module_title: "Advanced Systems"
step: 3
duration_min: 10
difficulty: "advanced"
modes: ["cli"]
prereqs: ["5-2-debugger"]
objectives:
  - "Decide if a project needs an RTOS"
  - "Create a FreeRTOS project that runs on your computer"
---
An **RTOS**, a real-time operating system, runs several **tasks** on one processor. The task with the highest priority that is ready runs first. A sketch with one `loop()` does not need one. It becomes useful when several jobs have different deadlines and would block each other.

| | FreeRTOS | Zephyr |
|---|---|---|
| What it is | A small kernel | A complete system with drivers |
| Settings | One header file | `prj.conf` and Devicetree |
| Start | Fast, also inside Arduino sketches | More to learn first |
| Good for | A few tasks on one board | Products for several boards, with Bluetooth or networking |

## Predict

:::predict
Task A has priority 3 and calls `vTaskDelay()`. Task B has priority 1 and only calculates. Does B ever run?
---
Yes. While A waits, it does not need the processor, so B runs. When A's time is over, A interrupts B at once.
:::

## Run

:::lab
You need a C compiler and CMake. `lowlvl-cli setup-cpp` offers to install what is missing.

1. Press [[Alt+Shift+R]] for the RTOS Manager. Under **OS Setup**, install **FreeRTOS**.
2. Go to **Home → New C/C++ or RTOS Project → RTOS Project → FreeRTOS**.
3. Choose the simulator target for your computer and press [[Ctrl+U]].
:::

The template starts three tasks: `sensor`, `logger` and `monitor`. Open the RTOS Manager again and choose **Task Inspector**, then **Trace Timeline**.

## Investigate

Each task has its own **stack**. The inspector shows how much of it was used at most. It turns yellow above 75 % and red above 90 %. A stack that is too small destroys other data. One that is too large wastes RAM.

:::check A sketch blinks an LED and reads a button. Does it need an RTOS?
( ) Yes, there are two jobs :: Both are short. `millis()` handles them in one loop.
(x) No :: Two short jobs fit in one loop, without extra stacks and priorities.
( ) Only on an UNO :: An UNO has just 2 KB of RAM, which is a reason against it.
:::

## Modify

Give `sensor` the lowest priority of the three. Run again and look at the timeline.

:::hint 1
The priority is a number in the call that creates the task.
:::
:::hint 2
Look for `xTaskCreate`. The fifth argument is the priority.
:::
:::hint 3
```cpp
xTaskCreate(sensor_task, "sensor", STACK_WORDS, NULL, 1, NULL);
```

Keep the names that your template uses. Give the other two tasks a priority above 1.
:::

## Make

Choose one of your boards in the wizard and create a second project from its template. If the board cannot run the RTOS, the wizard says why.

:::check
- [ ] The three tasks appear in the Task Inspector
- [ ] The timeline looks different after your change
- [ ] You can name one project that needs an RTOS, and one that does not
:::

:::deep-dive
Read the [RTOS Overview](wiki:guides/rtos-overview), [FreeRTOS](wiki:guides/rtos-freertos) or [Zephyr](wiki:guides/rtos-zephyr). [Level 9](wiki:roadmap/level-9) builds a small scheduler.
:::
