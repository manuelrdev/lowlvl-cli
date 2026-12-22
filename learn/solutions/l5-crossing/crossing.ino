const int RED_LAMP = 8;
const int YELLOW_LAMP = 9;
const int GREEN_LAMP = 10;
const int BUTTON = 2;

enum State { RED, GREEN, YELLOW };

State state;
unsigned long since;
bool wish = false;
int lastButton = HIGH;

void enter(State next) {
  state = next;
  since = millis();
  digitalWrite(RED_LAMP, next == RED);
  digitalWrite(YELLOW_LAMP, next == YELLOW);
  digitalWrite(GREEN_LAMP, next == GREEN);
}

void setup() {
  pinMode(RED_LAMP, OUTPUT);
  pinMode(YELLOW_LAMP, OUTPUT);
  pinMode(GREEN_LAMP, OUTPUT);
  pinMode(BUTTON, INPUT_PULLUP);
  enter(RED);
}

void loop() {
  int button = digitalRead(BUTTON);
  if (button == LOW && lastButton == HIGH) wish = true;
  lastButton = button;
  unsigned long t = millis() - since;
  switch (state) {
    case RED:
      if (wish && t >= 300) {
        wish = false;
        enter(GREEN);
      }
      break;
    case GREEN:
      if (t >= 500) enter(YELLOW);
      break;
    case YELLOW:
      if (t >= 200) enter(RED);
      break;
  }
}
