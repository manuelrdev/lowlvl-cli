// Pin 8: R1 and D1 to GND. Pin 2: BTN_NODE, held HIGH by the external R2.
const byte LED_PIN = 8;
const byte BTN_PIN = 2;

void setup() {
  Serial.begin(9600);
  // TODO: configure both pins. R2 already pulls BTN_NODE up.
}

void loop() {
  // TODO 1: blink the LED at 1 Hz ("slow") without ever waiting.
  // TODO 2: one press of 20 ms or more switches between "slow" and "fast" (5 Hz)
  //         and prints the new mode once.
}
