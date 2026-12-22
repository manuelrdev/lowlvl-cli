// Pushbutton on D2 (INPUT_PULLUP) toggles the LED on D13.
// Built for the Arduino UNO as button-toggle.hex.
bool lit = false;
int last = HIGH;

void setup() {
  pinMode(2, INPUT_PULLUP);
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(115200);
  Serial.println("Press the button to toggle the LED");
}

void loop() {
  int now = digitalRead(2);
  if (now == LOW && last == HIGH) {
    lit = !lit;
    digitalWrite(LED_BUILTIN, lit);
    Serial.println(lit ? "LED on" : "LED off");
  }
  last = now;
  delay(20); // debounce
}
