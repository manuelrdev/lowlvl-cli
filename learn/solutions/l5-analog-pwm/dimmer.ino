const int KNOB = A0;
const int LED = 9;

void setup() {
  pinMode(LED, OUTPUT);
}

void loop() {
  analogWrite(LED, analogRead(KNOB) / 4);
}
