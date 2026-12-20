window.LOWLVL_EXAMPLES = [
 [
  "01.Basics",
  "BareMinimum",
  "Start with an empty setup and loop.",
  "void setup() {\n  // put your setup code here, to run once:\n\n}\n\nvoid loop() {\n  // put your main code here, to run repeatedly:\n\n}\n"
 ],
 [
  "01.Basics",
  "Blink",
  "Toggle the onboard LED every half second.",
  "void setup() {\n  pinMode(LED_BUILTIN, OUTPUT);\n}\n\nvoid loop() {\n  digitalWrite(LED_BUILTIN, HIGH);\n  delay(500);\n  digitalWrite(LED_BUILTIN, LOW);\n  delay(500);\n}\n"
 ],
 [
  "01.Basics",
  "DigitalReadSerial",
  "Connect pin 2 to ground to read LOW.",
  "void setup() {\n  Serial.begin(115200); pinMode(2, INPUT_PULLUP);\n}\n\nvoid loop() {\n  Serial.println(digitalRead(2)); delay(20);\n}\n"
 ],
 [
  "01.Basics",
  "AnalogReadSerial",
  "Plot raw A0 counts.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  Serial.println(analogRead(A0)); delay(10);\n}\n"
 ],
 [
  "01.Basics",
  "Fade",
  "Use an LED with a resistor on a PWM pin.",
  "void setup() {\n  pinMode(5, OUTPUT);\n}\n\nvoid loop() {\n  int p = (millis()/5) % 510;\n  analogWrite(5, abs(p-255));\n}\n"
 ],
 [
  "01.Basics",
  "ReadAnalogVoltage",
  "Adjust 3.3 V and 10-bit scale to your board.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  float v = analogRead(A0) * 3.3f / 1023;\n  Serial.println(v,3); delay(20);\n}\n"
 ],
 [
  "02.Digital",
  "Button",
  "Ground pin 2 to light an active-high LED.",
  "void setup() {\n  pinMode(LED_BUILTIN, OUTPUT); pinMode(2, INPUT_PULLUP);\n}\n\nvoid loop() {\n  digitalWrite(LED_BUILTIN, !digitalRead(2));\n}\n"
 ],
 [
  "02.Digital",
  "Debounce",
  "Report a switch after 25 ms of stability.",
  "void setup() {\n  Serial.begin(115200); pinMode(2, INPUT_PULLUP);\n}\n\nvoid loop() {\n  static unsigned long t;\n  static int prev, stable;\n  int b = digitalRead(2);\n  if(b != prev){ prev=b; t=millis(); }\n  if(millis()-t>=25 && stable!=b){ stable=b; Serial.println(b); }\n}\n"
 ],
 [
  "02.Digital",
  "ToneMelody",
  "Passive piezo on pin 5.",
  "int notes[]={262,330,392};\nvoid setup() {\n\n}\n\nvoid loop() {\n  for(int f : notes){ tone(5,f,200); delay(250); }\n  noTone(5); delay(500);\n}\n"
 ],
 [
  "02.Digital",
  "MorseSOS",
  "Send SOS on a passive piezo on pin 5.",
  "void setup() {\n\n}\n\nvoid loop() {\n  for(int i=0;i<9;i++){\n    int ms = (i>=3 && i<6)?300:100;\n    tone(5,800); delay(ms); noTone(5);\n    delay(i%3==2?300:100);\n  }\n  delay(400);\n}\n"
 ],
 [
  "03.Analog",
  "AnalogInOutSerial",
  "A0 to PWM pin 5 on a 10-bit ADC.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  int p=map(analogRead(A0),0,1023,0,255);\n  analogWrite(5,constrain(p,0,255)); Serial.println(p); delay(20);\n}\n"
 ],
 [
  "03.Analog",
  "Smoothing",
  "Compare raw and smoothed counts.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  int x=analogRead(A0); static float y;\n  y+=0.1f*(x-y); Serial.print(x); Serial.print(','); Serial.println(y); delay(10);\n}\n"
 ],
 [
  "03.Analog",
  "KnobAnglePlotter",
  "Assumes 300 degrees and 10 bits.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  static unsigned long last;\n  if(millis()-last < 10) return;\n  last=millis();\n  Serial.println(analogRead(A0)*300.0/1023);\n}\n"
 ],
 [
  "04.Communication",
  "SerialEcho",
  "Echo incoming bytes.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  if(Serial.available()) Serial.write(Serial.read());\n}\n"
 ],
 [
  "04.Communication",
  "MultiChannelCSVPlotter",
  "Plot A0 and A1 together.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  static unsigned long last;\n  if(millis()-last < 10) return;\n  last=millis();\n  Serial.print(analogRead(A0)); Serial.print(','); Serial.println(analogRead(A1));\n}\n"
 ],
 [
  "04.Communication",
  "I2CScanner",
  "Scan the default SDA/SCL bus.",
  "#include <Wire.h>\nvoid setup() {\n  Serial.begin(115200); Wire.begin();\n}\n\nvoid loop() {\n  for(int i=8;i<120;i++){\n    Wire.beginTransmission(i);\n    if(Wire.endTransmission()==0) Serial.println(i,HEX);\n  }\n  delay(2000);\n}\n"
 ],
 [
  "04.Communication",
  "UARTBridge_NodeA_NodeB",
  "Requires Serial1 and compatible UART levels.",
  "void setup() {\n  Serial.begin(115200); Serial1.begin(115200);\n}\n\nvoid loop() {\n  if(Serial.available()) Serial1.write(Serial.read());\n  if(Serial1.available()) Serial.write(Serial1.read());\n}\n"
 ],
 [
  "05.Control",
  "ForLoopIteration",
  "Count from zero to nine.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  for(int i=0;i<10;i++){ Serial.println(i); delay(100); }\n}\n"
 ],
 [
  "05.Control",
  "SwitchCase",
  "Send 1 or 0 to control the LED.",
  "void setup() {\n  Serial.begin(115200); pinMode(LED_BUILTIN, OUTPUT);\n}\n\nvoid loop() {\n  switch(Serial.read()){\n   case '1': digitalWrite(LED_BUILTIN,HIGH); break;\n   case '0': digitalWrite(LED_BUILTIN,LOW); break;\n  }\n}\n"
 ],
 [
  "05.Control",
  "NonBlockingMillis",
  "Blink while other tasks run.",
  "void setup() {\n  pinMode(LED_BUILTIN, OUTPUT);\n}\n\nvoid loop() {\n  static unsigned long last;\n  if(millis()-last < 500) return;\n  last=millis();\n  static bool on; on=!on; digitalWrite(LED_BUILTIN,on);\n}\n"
 ],
 [
  "06.Braille Plotter Demos",
  "SineAndCosinePlot",
  "Generate two traces without wiring.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  static unsigned long last;\n  if(millis()-last < 10) return;\n  last=millis();\n  float a=(millis()%2000)*PI/1000;\n  Serial.print(\"sin:\"); Serial.print(sin(a),3);\n  Serial.print(\" cos:\"); Serial.println(cos(a),3);\n}\n"
 ],
 [
  "06.Braille Plotter Demos",
  "VoltageAndCurrentTelemetry",
  "A0 and A1, 3.3 V, 10 bits, 1 V/A sensor.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  static unsigned long last;\n  if(millis()-last < 10) return;\n  last=millis();\n  float v = analogRead(A0) * 3.3f / 1023;\n  float ma=analogRead(A1)*3300.0/1023;\n  Serial.print(\"V_bus:\"); Serial.print(v,2);\n  Serial.print(\" I_load:\"); Serial.println(ma,1);\n}\n"
 ],
 [
  "06.Braille Plotter Demos",
  "PWMAndGlitchCapture",
  "Compare PWM command, raw A0 and filtered A0.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  static unsigned long last;\n  if(millis()-last < 10) return;\n  last=millis();\n  int pwm=(millis()/25)%256; analogWrite(5,pwm);\n  float raw=analogRead(A0)*255.0/1023; static float avg;\n  avg+=(raw-avg)*0.15;\n  Serial.print(pwm); Serial.print(',');\n  Serial.print(raw); Serial.print(','); Serial.println(avg);\n}\n"
 ],
 [
  "06.Braille Plotter Demos",
  "PotentiometerLiveGraph",
  "A0, 3.3 V, 10 bits, 300 degree potentiometer.",
  "void setup() {\n  Serial.begin(115200);\n}\n\nvoid loop() {\n  static unsigned long last;\n  if(millis()-last < 10) return;\n  last=millis();\n  float v = analogRead(A0) * 3.3f / 1023;\n  Serial.print(\"V:\"); Serial.print(v,3);\n  Serial.print(\" deg:\"); Serial.println(v*300/3.3);\n}\n"
 ]
];
