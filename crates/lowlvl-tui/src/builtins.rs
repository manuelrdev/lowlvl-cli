// SPDX-License-Identifier: Apache-2.0
pub const EXAMPLES: &[(&str, &str, &str, &str)] = &[
    (
        r#"01.Basics"#,
        r#"BareMinimum"#,
        r#"Start with an empty setup and loop."#,
        r#"void setup() {
  // put your setup code here, to run once:

}

void loop() {
  // put your main code here, to run repeatedly:

}
"#,
    ),
    (
        r#"01.Basics"#,
        r#"Blink"#,
        r#"Toggle the onboard LED every half second."#,
        r#"void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  digitalWrite(LED_BUILTIN, HIGH);
  delay(500);
  digitalWrite(LED_BUILTIN, LOW);
  delay(500);
}
"#,
    ),
    (
        r#"01.Basics"#,
        r#"DigitalReadSerial"#,
        r#"Connect pin 2 to ground to read LOW."#,
        r#"void setup() {
  Serial.begin(115200); pinMode(2, INPUT_PULLUP);
}

void loop() {
  Serial.println(digitalRead(2)); delay(20);
}
"#,
    ),
    (
        r#"01.Basics"#,
        r#"AnalogReadSerial"#,
        r#"Plot raw A0 counts."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  Serial.println(analogRead(A0)); delay(10);
}
"#,
    ),
    (
        r#"01.Basics"#,
        r#"Fade"#,
        r#"Use an LED with a resistor on a PWM pin."#,
        r#"void setup() {
  pinMode(5, OUTPUT);
}

void loop() {
  int p = (millis()/5) % 510;
  analogWrite(5, abs(p-255));
}
"#,
    ),
    (
        r#"01.Basics"#,
        r#"ReadAnalogVoltage"#,
        r#"Adjust 3.3 V and 10-bit scale to your board."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  float v = analogRead(A0) * 3.3f / 1023;
  Serial.println(v,3); delay(20);
}
"#,
    ),
    (
        r#"02.Digital"#,
        r#"Button"#,
        r#"Ground pin 2 to light an active-high LED."#,
        r#"void setup() {
  pinMode(LED_BUILTIN, OUTPUT); pinMode(2, INPUT_PULLUP);
}

void loop() {
  digitalWrite(LED_BUILTIN, !digitalRead(2));
}
"#,
    ),
    (
        r#"02.Digital"#,
        r#"Debounce"#,
        r#"Report a switch after 25 ms of stability."#,
        r#"void setup() {
  Serial.begin(115200); pinMode(2, INPUT_PULLUP);
}

void loop() {
  static unsigned long t;
  static int prev, stable;
  int b = digitalRead(2);
  if(b != prev){ prev=b; t=millis(); }
  if(millis()-t>=25 && stable!=b){ stable=b; Serial.println(b); }
}
"#,
    ),
    (
        r#"02.Digital"#,
        r#"ToneMelody"#,
        r#"Passive piezo on pin 5."#,
        r#"int notes[]={262,330,392};
void setup() {

}

void loop() {
  for(int f : notes){ tone(5,f,200); delay(250); }
  noTone(5); delay(500);
}
"#,
    ),
    (
        r#"02.Digital"#,
        r#"MorseSOS"#,
        r#"Send SOS on a passive piezo on pin 5."#,
        r#"void setup() {

}

void loop() {
  for(int i=0;i<9;i++){
    int ms = (i>=3 && i<6)?300:100;
    tone(5,800); delay(ms); noTone(5);
    delay(i%3==2?300:100);
  }
  delay(400);
}
"#,
    ),
    (
        r#"03.Analog"#,
        r#"AnalogInOutSerial"#,
        r#"A0 to PWM pin 5 on a 10-bit ADC."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  int p=map(analogRead(A0),0,1023,0,255);
  analogWrite(5,constrain(p,0,255)); Serial.println(p); delay(20);
}
"#,
    ),
    (
        r#"03.Analog"#,
        r#"Smoothing"#,
        r#"Compare raw and smoothed counts."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  int x=analogRead(A0); static float y;
  y+=0.1f*(x-y); Serial.print(x); Serial.print(','); Serial.println(y); delay(10);
}
"#,
    ),
    (
        r#"03.Analog"#,
        r#"KnobAnglePlotter"#,
        r#"Assumes 300 degrees and 10 bits."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 10) return;
  last=millis();
  Serial.println(analogRead(A0)*300.0/1023);
}
"#,
    ),
    (
        r#"04.Communication"#,
        r#"SerialEcho"#,
        r#"Echo incoming bytes."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  if(Serial.available()) Serial.write(Serial.read());
}
"#,
    ),
    (
        r#"04.Communication"#,
        r#"MultiChannelCSVPlotter"#,
        r#"Plot A0 and A1 together."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 10) return;
  last=millis();
  Serial.print(analogRead(A0)); Serial.print(','); Serial.println(analogRead(A1));
}
"#,
    ),
    (
        r#"04.Communication"#,
        r#"I2CScanner"#,
        r#"Scan the default SDA/SCL bus."#,
        r#"#include <Wire.h>
void setup() {
  Serial.begin(115200); Wire.begin();
}

void loop() {
  for(int i=8;i<120;i++){
    Wire.beginTransmission(i);
    if(Wire.endTransmission()==0) Serial.println(i,HEX);
  }
  delay(2000);
}
"#,
    ),
    (
        r#"04.Communication"#,
        r#"UARTBridge_NodeA_NodeB"#,
        r#"Requires Serial1 and compatible UART levels."#,
        r#"void setup() {
  Serial.begin(115200); Serial1.begin(115200);
}

void loop() {
  if(Serial.available()) Serial1.write(Serial.read());
  if(Serial1.available()) Serial.write(Serial1.read());
}
"#,
    ),
    (
        r#"05.Control"#,
        r#"ForLoopIteration"#,
        r#"Count from zero to nine."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  for(int i=0;i<10;i++){ Serial.println(i); delay(100); }
}
"#,
    ),
    (
        r#"05.Control"#,
        r#"SwitchCase"#,
        r#"Send 1 or 0 to control the LED."#,
        r#"void setup() {
  Serial.begin(115200); pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  switch(Serial.read()){
   case '1': digitalWrite(LED_BUILTIN,HIGH); break;
   case '0': digitalWrite(LED_BUILTIN,LOW); break;
  }
}
"#,
    ),
    (
        r#"05.Control"#,
        r#"NonBlockingMillis"#,
        r#"Blink while other tasks run."#,
        r#"void setup() {
  pinMode(LED_BUILTIN, OUTPUT);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 500) return;
  last=millis();
  static bool on; on=!on; digitalWrite(LED_BUILTIN,on);
}
"#,
    ),
    (
        r#"06.Braille Plotter Demos"#,
        r#"SineAndCosinePlot"#,
        r#"Generate two traces without wiring."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 10) return;
  last=millis();
  float a=(millis()%2000)*PI/1000;
  Serial.print("sin:"); Serial.print(sin(a),3);
  Serial.print(" cos:"); Serial.println(cos(a),3);
}
"#,
    ),
    (
        r#"06.Braille Plotter Demos"#,
        r#"VoltageAndCurrentTelemetry"#,
        r#"A0 and A1, 3.3 V, 10 bits, 1 V/A sensor."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 10) return;
  last=millis();
  float v = analogRead(A0) * 3.3f / 1023;
  float ma=analogRead(A1)*3300.0/1023;
  Serial.print("V_bus:"); Serial.print(v,2);
  Serial.print(" I_load:"); Serial.println(ma,1);
}
"#,
    ),
    (
        r#"06.Braille Plotter Demos"#,
        r#"PWMAndGlitchCapture"#,
        r#"Compare PWM command, raw A0 and filtered A0."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 10) return;
  last=millis();
  int pwm=(millis()/25)%256; analogWrite(5,pwm);
  float raw=analogRead(A0)*255.0/1023; static float avg;
  avg+=(raw-avg)*0.15;
  Serial.print(pwm); Serial.print(',');
  Serial.print(raw); Serial.print(','); Serial.println(avg);
}
"#,
    ),
    (
        r#"06.Braille Plotter Demos"#,
        r#"PotentiometerLiveGraph"#,
        r#"A0, 3.3 V, 10 bits, 300 degree potentiometer."#,
        r#"void setup() {
  Serial.begin(115200);
}

void loop() {
  static unsigned long last;
  if(millis()-last < 10) return;
  last=millis();
  float v = analogRead(A0) * 3.3f / 1023;
  Serial.print("V:"); Serial.print(v,3);
  Serial.print(" deg:"); Serial.println(v*300/3.3);
}
"#,
    ),
];
