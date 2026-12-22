char line[16];
byte n = 0;
bool tooLong = false;

void setup() {
  pinMode(13, OUTPUT);
  pinMode(9, OUTPUT);
  Serial.begin(9600);
}

// 0 to 255, or -1
int parseLevel(const char *s) {
  if (*s == 0) return -1;
  int value = 0;
  for (; *s; s++) {
    if (*s < '0' || *s > '9') return -1;
    value = value * 10 + (*s - '0');
    if (value > 255) return -1;
  }
  return value;
}

bool handle(const char *command) {
  if (strcmp(command, "led on") == 0) {
    digitalWrite(13, HIGH);
    return true;
  }
  if (strcmp(command, "led off") == 0) {
    digitalWrite(13, LOW);
    return true;
  }
  if (strncmp(command, "pwm ", 4) == 0) {
    int level = parseLevel(command + 4);
    if (level < 0) return false;
    analogWrite(9, level);
    return true;
  }
  return false;
}

void loop() {
  while (Serial.available()) {
    char c = Serial.read();
    if (c == '\n') {
      line[n] = 0;
      bool ok = !tooLong && handle(line);
      Serial.println(ok ? "ok" : "error");
      n = 0;
      tooLong = false;
    } else if (n < sizeof(line) - 1) {
      line[n++] = c;
    } else {
      tooLong = true;
    }
  }
}
