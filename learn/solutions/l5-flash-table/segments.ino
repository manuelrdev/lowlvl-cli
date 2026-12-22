const byte PATTERNS[] PROGMEM = {0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F};

void setup() {
  Serial.begin(9600);
}

void loop() {
  if (Serial.available()) {
    char c = Serial.read();
    if (c >= '0' && c <= '9') {
      Serial.println(pgm_read_byte(&PATTERNS[c - '0']), HEX);
    } else {
      Serial.println('?');
    }
  }
}
