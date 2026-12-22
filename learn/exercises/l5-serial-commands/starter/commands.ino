char line[16];
byte n = 0;

void setup() {
  pinMode(13, OUTPUT);
  pinMode(9, OUTPUT);
  Serial.begin(9600);
}

void handle(const char *command) {
  // TODO: carry out the command and answer
  Serial.println("error");
}

void loop() {
  while (Serial.available()) {
    char c = Serial.read();
    // TODO: collect the characters, call handle(line) at the newline
  }
}
