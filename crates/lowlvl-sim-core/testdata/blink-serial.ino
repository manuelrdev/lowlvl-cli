// Blink + USART test firmware for the lowlvl-sim ATmega328P core.
void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
  Serial.begin(115200);
  Serial.println("lowlvl-sim ready");
}

unsigned long n = 0;

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  delay(100);
  digitalWrite(LED_BUILTIN, LOW);
  delay(100);
  Serial.print("blink ");
  Serial.println(++n);
  if (Serial.available()) {
    int c = Serial.read();
    Serial.print("echo ");
    Serial.println((char)c);
  }
  analogWrite(9, 128);
  int a = analogRead(A0);
  Serial.print("a0 ");
  Serial.println(a);
}
