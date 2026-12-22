const int BUTTON = 2;
const unsigned long STABLE_MS = 20;

int count = 0;

void setup() {
  pinMode(BUTTON, INPUT_PULLUP);
  Serial.begin(9600);
}

void loop() {
  // TODO: this counts all the time while the button is down
  if (digitalRead(BUTTON) == LOW) {
    count++;
    Serial.println(count);
  }
}
