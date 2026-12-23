// Morse code SOS with a helper function
const int LED = LED_BUILTIN;
const int UNIT = 150;

void pulse(int units) {
  digitalWrite(LED, HIGH);
  delay(units * UNIT);
  digitalWrite(LED, LOW);
  delay(UNIT);
}

void letter(const char* code) {
  for (int i = 0; code[i] != 0; i++) {
    pulse(code[i] == '-' ? 3 : 1);
  }
  delay(2 * UNIT);
}

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(115200);
}

void loop() {
  letter("...");
  letter("---");
  letter("...");
  Serial.println("SOS sent");
  delay(7 * UNIT);
}
