// Virtual-HAL test sketch: GPIO, ADC, Servo, I2C and serial echo.
#include <Servo.h>
#include <Wire.h>

Servo servo;
int n = 0;

void setup() {
  Serial.begin(115200);
  pinMode(D0, OUTPUT);
  servo.attach(D1, 1000, 2000);
  Wire.begin();
  Serial.println("hal ready");
}

void loop() {
  digitalWrite(D0, n % 2);
  servo.write(90);
  int a = analogRead(A2);
  Serial.print("a2 ");
  Serial.println(a);
  Wire.beginTransmission(0x76);
  Serial.print("bme ");
  Serial.println(Wire.endTransmission() == 0 ? "ack" : "nack");
  if (Serial.available()) {
    Serial.print("echo ");
    Serial.println((char)Serial.read());
  }
  report(++n);
  delay(50);
}

void report(int k) {
  Serial.print("tick ");
  Serial.println(k);
}
