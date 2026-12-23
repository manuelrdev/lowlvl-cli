const int BUTTON = 2, LAMP = 8, LED = 13;

unsigned long lastBlink = 0;
unsigned long changed = 0;
int lastRaw = HIGH;
int stable = HIGH;

void setup() {
  pinMode(BUTTON, INPUT_PULLUP);
  pinMode(LAMP, OUTPUT);
  pinMode(LED, OUTPUT);
  Serial.begin(9600);
}

void loop() {
  if (millis() - lastBlink >= 500) {
    lastBlink += 500;
    digitalWrite(LED, !digitalRead(LED));
  }
  int raw = digitalRead(BUTTON);
  if (raw != lastRaw) {
    lastRaw = raw;
    changed = millis();
  }
  if (raw != stable && millis() - changed >= 20) {
    stable = raw;
    if (stable == LOW) {
      digitalWrite(LAMP, !digitalRead(LAMP));
    }
  }
  if (Serial.available()) {
    Serial.write(Serial.read());
  }
}
