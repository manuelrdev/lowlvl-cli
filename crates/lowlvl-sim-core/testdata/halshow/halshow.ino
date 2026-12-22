// Virtual-HAL display test: LiquidCrystal (bit-banged) and NeoPixel.
#include <LiquidCrystal.h>
#include <Adafruit_NeoPixel.h>
#include <SPI.h>

LiquidCrystal lcd(2, 3, 4, 5, 6, 7);
Adafruit_NeoPixel strip(8, 8, NEO_GRB + NEO_KHZ800);

void setup() {
  lcd.begin(16, 2);
  lcd.print("Hello lowlvl");
  lcd.setCursor(0, 1);
  lcd.print(42);
  strip.begin();
  strip.setPixelColor(0, strip.Color(255, 0, 0));
  strip.setPixelColor(7, 0, 0, 255);
  strip.show();
  SPI.begin();
  SPI.transfer(0x42);
}

void loop() { delay(100); }
