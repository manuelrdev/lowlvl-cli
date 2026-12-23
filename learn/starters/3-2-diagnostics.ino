// This one has a typo on purpose
void setup() {
  Serial.begin(115200);
  pinMode(LED_BUILTIN, OUTPUT)
}

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  delay(250);
}
