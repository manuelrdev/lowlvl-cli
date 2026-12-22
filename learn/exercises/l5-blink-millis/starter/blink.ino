const int LED = 13;
const unsigned long INTERVAL_MS = 250;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(9600);
}

void loop() {
  // TODO 1: toggle the LED when INTERVAL_MS has passed. No delay().
  // TODO 2: if a byte has arrived, send it back.
}
