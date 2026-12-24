// Pin 8: R1 and D1 to GND. Pin 2: BTN_NODE, held HIGH by the external R2.
const byte LED_PIN = 8;
const byte BTN_PIN = 2;
const unsigned long DEBOUNCE_MS = 20;

unsigned long lastBlink = 0;
unsigned long lastChange = 0;
bool rawState = HIGH;
bool stableState = HIGH;
bool ledOn = false;
bool fast = false;

void setup() {
  Serial.begin(9600);
  pinMode(LED_PIN, OUTPUT);
  pinMode(BTN_PIN, INPUT);
}

void blink(unsigned long now) {
  const unsigned long half = fast ? 100 : 500;
  if (now - lastBlink >= half) {
    lastBlink = now;
    ledOn = !ledOn;
    digitalWrite(LED_PIN, ledOn);
  }
}

bool pressed(unsigned long now) {
  const bool raw = digitalRead(BTN_PIN);
  if (raw != rawState) {
    rawState = raw;
    lastChange = now;
  }
  if (now - lastChange >= DEBOUNCE_MS && raw != stableState) {
    stableState = raw;
    return stableState == LOW;
  }
  return false;
}

void loop() {
  const unsigned long now = millis();
  if (pressed(now)) {
    fast = !fast;
    Serial.println(fast ? "fast" : "slow");
  }
  blink(now);
}
