#include <Arduino.h>

#include "matrix_debouncer.h"

// MORPH UI Board: 5x4 button-matrix scan prototype.
// This firmware reports generic K01..K20 events over Serial.
// It does NOT implement USB HID or control real hardware.

constexpr uint8_t ROW_COUNT = 5;
constexpr uint8_t COLUMN_COUNT = 4;
constexpr uint32_t DEBOUNCE_MS = 20;
constexpr uint32_t SCAN_INTERVAL_MS = 2;

const uint8_t rowPins[ROW_COUNT] = {8, 9, 10, 11, 12};
const uint8_t columnPins[COLUMN_COUNT] = {13, 14, 21, 38};

MatrixDebouncer<ROW_COUNT, COLUMN_COUNT> debouncer(DEBOUNCE_MS);

void printKeyEvent(uint8_t row, uint8_t column, bool pressed) {
  const uint8_t keyNumber = row * COLUMN_COUNT + column + 1;
  Serial.print(pressed ? "PRESS K" : "RELEASE K");
  if (keyNumber < 10) {
    Serial.print('0');
  }
  Serial.println(keyNumber);
}

void scanMatrix(uint32_t now) {
  bool rawState[ROW_COUNT][COLUMN_COUNT] = {};

  for (uint8_t row = 0; row < ROW_COUNT; ++row) {
    // Only the active row is driven LOW. Other rows remain high-impedance.
    pinMode(rowPins[row], OUTPUT);
    digitalWrite(rowPins[row], LOW);
    delayMicroseconds(30);

    for (uint8_t column = 0; column < COLUMN_COUNT; ++column) {
      rawState[row][column] = digitalRead(columnPins[column]) == LOW;
    }

    pinMode(rowPins[row], INPUT);
  }

  debouncer.update(
      rawState, now,
      [](size_t row, size_t column, bool pressed) {
        printKeyEvent(static_cast<uint8_t>(row),
                      static_cast<uint8_t>(column), pressed);
      });
}

void setup() {
  Serial.begin(115200);

  for (uint8_t column = 0; column < COLUMN_COUNT; ++column) {
    pinMode(columnPins[column], INPUT_PULLUP);
  }

  for (uint8_t row = 0; row < ROW_COUNT; ++row) {
    pinMode(rowPins[row], INPUT);
  }

  Serial.println("MORPH UI Board: 5x4 matrix prototype");
  Serial.println("20 generic inputs; 20 ms debounce");
  Serial.println("USB HID is not implemented in this simulation.");
}

void loop() {
  static uint32_t lastScan = 0;
  const uint32_t now = millis();

  if (now - lastScan >= SCAN_INTERVAL_MS) {
    lastScan = now;
    scanMatrix(now);
  }
}
