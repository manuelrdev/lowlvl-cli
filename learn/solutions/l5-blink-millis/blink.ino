const int LED = 13;
const unsigned long INTERVAL_MS = 250;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(9600);
}

void loop() {
  static unsigned long last = 0;
  if (millis() - last >= INTERVAL_MS) {
    last += INTERVAL_MS;
    digitalWrite(LED, !digitalRead(LED));
  }
  if (Serial.available()) {
    Serial.write(Serial.read());
  }
}
