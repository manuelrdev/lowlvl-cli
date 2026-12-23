# Starter circuits

Ready-wired circuits for the guided lessons. Open one with
`lowlvl-sim learn/circuits/1-1-blink.lsim` or **File → Open .lsim…**. Yellow
notes name the pins and resistor values and say what to try.

| Circuit | Lessons | What is on it |
|---|---|---|
| `1-1-blink.lsim` | 1.1 Blink, 2.2 Serial, 3.1 Multi-board projects | UNO R3, LED on D13, 220 Ω |
| `1-2-ohms-law.lsim` | 1.2 Ohm's Law | 5 V supply and an LED that burns until you use the resistor |
| `1-3-button.lsim` | 1.3 Inputs and debouncing | Button on D2, LED on D13 |
| `1-4-sos-beacon.lsim` | 1.4 SOS beacon | Button on D2, LED on D13, CH1 on the LED |
| `2-1-potentiometer.lsim` | 2.1 ADC, 2.3 Plotter | 10 kΩ potentiometer on A0, CH1 on its wiper |
| `4-1-pwm.lsim` | 4.1 PWM, 4.3 Schematic and PCB | LED on D9, CH1 on the pin |

The circuits with a board hold no firmware: write the sketch in lowlvl-cli and
press `Ctrl+U` to flash it.

The files are written by `lessons()` in `crates/lowlvl-sim/src/templates.rs`.
After changing it, run
`LOWLVL_UPDATE_LESSONS=1 cargo test -p lowlvl-sim lesson_circuits`.
