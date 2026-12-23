const int BUTTON = 2, LAMP = 8, LED = 13;

int last = 0;  // TODO: three mistakes in this sketch

void setup() {
  pinMode(BUTTON, INPUT);
  pinMode(LAMP, OUTPUT);
  pinMode(LED, OUTPUT);
  Serial.begin(9600);
}

void loop() {
  if (millis() >= last + 500) {
    last = millis();
    digitalWrite(LED, !digitalRead(LED));
  }
  if (digitalRead(BUTTON) == LOW) {
    digitalWrite(LAMP, !digitalRead(LAMP));
    delay(400);  // against bouncing
  }
  if (Serial.available()) {
    Serial.write(Serial.read());
  }
}
