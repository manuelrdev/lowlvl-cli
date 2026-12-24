// BME280 at I2C address 0x77, with external 4.7 kohm pull-ups.
#include <Wire.h>

const byte SENSOR = 0x77;
const byte REG_ID = 0xD0;         // reads 0x60
const byte REG_CTRL_MEAS = 0xF4;  // 0x27: temperature and pressure x1, normal mode
const byte REG_TEMP = 0xFA;       // three bytes: MSB, LSB, XLSB

// TODO: read n registers from reg on into buf. false if the chip does not answer.
bool readRegs(byte reg, byte *buf, byte n) {
  return false;
}

void setup() {
  Serial.begin(115200);
  Wire.begin();
  // TODO: tell the I2C hardware not to wait forever
}

void loop() {
  // TODO: every 250 ms: look for the chip, start it when it is new, read it
}
