#pragma once

#include <stddef.h>
#include <stdint.h>
#include <stdexcept>

// Portable debounce logic shared by ESP32 firmware and host-side tests.
template <size_t ROWS, size_t COLUMNS>
class MatrixDebouncer {
 public:
  explicit MatrixDebouncer(uint32_t debounce_ms)
      : debounce_ms_(debounce_ms) {}

  template <typename Callback>
  void update(const bool (&raw_state)[ROWS][COLUMNS],
              uint32_t now_ms,
              Callback on_transition) {
    for (size_t row = 0; row < ROWS; ++row) {
      for (size_t column = 0; column < COLUMNS; ++column) {
        const bool raw_pressed = raw_state[row][column];

        if (raw_pressed != candidate_state_[row][column]) {
          candidate_state_[row][column] = raw_pressed;
          candidate_since_[row][column] = now_ms;
          continue;
        }

        // Unsigned subtraction keeps the timeout valid across millis() wrap.
        const uint32_t stable_for =
            static_cast<uint32_t>(now_ms - candidate_since_[row][column]);

        if (candidate_state_[row][column] != stable_state_[row][column] &&
            stable_for >= debounce_ms_) {
          stable_state_[row][column] = candidate_state_[row][column];
          on_transition(row, column, stable_state_[row][column]);
        }
      }
    }
  }

  bool is_pressed(size_t row, size_t column) const {
    if (row >= ROWS || column >= COLUMNS) {
      throw std::out_of_range("Matrix position is outside configured dimensions");
    }
    return stable_state_[row][column];
  }

 private:
  const uint32_t debounce_ms_;
  bool stable_state_[ROWS][COLUMNS] = {};
  bool candidate_state_[ROWS][COLUMNS] = {};
  uint32_t candidate_since_[ROWS][COLUMNS] = {};
};
