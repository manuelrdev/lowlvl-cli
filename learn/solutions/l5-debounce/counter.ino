const int BUTTON = 2;
const unsigned long STABLE_MS = 20;

int count = 0;
int stable = HIGH;
int lastRaw = HIGH;
unsigned long changed = 0;

void setup() {
  pinMode(BUTTON, INPUT_PULLUP);
  Serial.begin(9600);
}

void loop() {
  int raw = digitalRead(BUTTON);
  if (raw != lastRaw) {
    lastRaw = raw;
    changed = millis();
  }
  if (raw != stable && millis() - changed >= STABLE_MS) {
    stable = raw;
    if (stable == LOW) {
      count++;
      Serial.println(count);
    }
  }
}
