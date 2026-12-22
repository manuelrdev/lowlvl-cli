// Virtual-HAL test sketch: pull-ups, pulseIn, tone, prompts and long input.
void setup() {
  Serial.begin(115200);
  pinMode(1, INPUT_PULLUP);
  Serial.print("open ");
  Serial.println(digitalRead(1));
  Serial.print("echo ");
  Serial.print(pulseIn(3, HIGH));
  Serial.print(' ');
  Serial.println(pulseIn(3, HIGH, 1000));
  String s = "abcdef";
  s.remove(2);
  Serial.println("cut " + s);
  tone(2, 440, 100);
  Serial.print("name? ");
  delay(300);
  Serial.println("done");
}

void loop() {
  if (Serial.available()) {
    String line = Serial.readStringUntil('\n');
    Serial.print("got ");
    Serial.println(line.length());
  }
  delay(5);
}
