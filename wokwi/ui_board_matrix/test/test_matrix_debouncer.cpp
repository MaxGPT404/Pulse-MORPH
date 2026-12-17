#include <assert.h>
#include <stdint.h>

#include <vector>

#include "../src/matrix_debouncer.h"

struct KeyEvent {
  size_t row;
  size_t column;
  bool pressed;
};

int main() {
  MatrixDebouncer<5, 4> scanner(20);
  bool raw[5][4] = {};
  std::vector<KeyEvent> events;

  const auto collect = [&events](size_t row, size_t column, bool pressed) {
    events.push_back({row, column, pressed});
  };

  // A press is not accepted before the debounce interval.
  raw[0][0] = true;
  scanner.update(raw, 100, collect);
  assert(events.empty());
  scanner.update(raw, 119, collect);
  assert(events.empty());
  scanner.update(raw, 120, collect);
  assert(events.size() == 1);
  assert(events.back().row == 0 && events.back().column == 0);
  assert(events.back().pressed);

  // Release is debounced independently from the press.
  raw[0][0] = false;
  scanner.update(raw, 130, collect);
  scanner.update(raw, 149, collect);
  assert(events.size() == 1);
  scanner.update(raw, 150, collect);
  assert(events.size() == 2);
  assert(!events.back().pressed);

  // A short bounce must not produce a false event.
  raw[1][2] = true;
  scanner.update(raw, 200, collect);
  raw[1][2] = false;
  scanner.update(raw, 207, collect);
  scanner.update(raw, 230, collect);
  assert(events.size() == 2);

  // Independent keys can become stable in the same update.
  raw[0][1] = true;
  raw[4][3] = true;
  scanner.update(raw, 300, collect);
  scanner.update(raw, 320, collect);
  assert(events.size() == 4);
  assert(events[2].row == 0 && events[2].column == 1);
  assert(events[3].row == 4 && events[3].column == 3);

  // Unsigned elapsed-time arithmetic must survive a 32-bit timer rollover.
  MatrixDebouncer<1, 1> rollover(20);
  bool rollover_raw[1][1] = {{true}};
  bool rollover_event = false;
  rollover.update(rollover_raw, UINT32_MAX - 9U,
                  [&rollover_event](size_t, size_t, bool pressed) {
                    rollover_event = pressed;
                  });
  assert(!rollover_event);
  rollover.update(rollover_raw, 10U,
                  [&rollover_event](size_t, size_t, bool pressed) {
                    rollover_event = pressed;
                  });
  assert(rollover_event);

  return 0;
}
