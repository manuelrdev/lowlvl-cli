// DC motor through an L298N: ENA = D9 (PWM), IN1 = D8, IN2 = D7.
// Built for the Arduino UNO as motor-l298n.hex.
void setup() {
  pinMode(7, OUTPUT);
  pinMode(8, OUTPUT);
  pinMode(9, OUTPUT);
  Serial.begin(115200);
}

void spin(bool forward) {
  digitalWrite(8, forward);
  digitalWrite(7, !forward);
  for (int speed = 80; speed <= 255; speed += 25) {
    analogWrite(9, speed);
    Serial.print(forward ? "forward " : "reverse ");
    Serial.println(speed);
    delay(250);
  }
  analogWrite(9, 0);
  delay(400);
}

void loop() {
  spin(true);
  spin(false);
}
