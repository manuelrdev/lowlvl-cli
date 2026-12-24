// BME280 at I2C address 0x77, with external 4.7 kohm pull-ups.
#include <Wire.h>

const byte SENSOR = 0x77;
const byte REG_ID = 0xD0;         // reads 0x60
const byte REG_CTRL_MEAS = 0xF4;  // 0x27: temperature and pressure x1, normal mode
const byte REG_TEMP = 0xFA;       // three bytes: MSB, LSB, XLSB

bool readRegs(byte reg, byte *buf, byte n) {
  Wire.beginTransmission(SENSOR);
  Wire.write(reg);
  if (Wire.endTransmission(false) != 0) return false;
  if (Wire.requestFrom(SENSOR, n) != n) return false;
  for (byte i = 0; i < n; i++) buf[i] = Wire.read();
  return true;
}

bool writeReg(byte reg, byte value) {
  Wire.beginTransmission(SENSOR);
  Wire.write(reg);
  Wire.write(value);
  return Wire.endTransmission() == 0;
}

enum State { UNKNOWN, MISSING, RUNNING };
State state = UNKNOWN;
unsigned long last = 0;

void setup() {
  Serial.begin(115200);
  Wire.begin();
  Wire.setWireTimeout(3000, true);
}

void loop() {
  if (millis() - last < 250) return;
  last = millis();
  byte id = 0;
  if (!readRegs(REG_ID, &id, 1) || id != 0x60) {
    if (state != MISSING) Serial.println("sensor missing");
    state = MISSING;
    return;
  }
  if (state != RUNNING) {
    if (!writeReg(REG_CTRL_MEAS, 0x27)) return;
    Serial.println("id 0x60");
    state = RUNNING;
    return;  // the first conversion needs a moment
  }
  byte b[3];
  if (!readRegs(REG_TEMP, b, 3)) return;
  const unsigned long raw = (unsigned long)b[0] << 12 | (unsigned long)b[1] << 4 | b[2] >> 4;
  Serial.print("raw ");
  Serial.println(raw);
}
