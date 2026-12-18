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

  // Every one of the 20 matrix positions can report an independent transition.
  MatrixDebouncer<5, 4> all_keys(1);
  bool all_pressed[5][4];
  for (size_t row = 0; row < 5; ++row) {
    for (size_t column = 0; column < 4; ++column) {
      all_pressed[row][column] = true;
    }
  }
  std::vector<KeyEvent> all_events;
  const auto collect_all = [&all_events](size_t row, size_t column, bool pressed) {
    all_events.push_back({row, column, pressed});
  };
  all_keys.update(all_pressed, 500, collect_all);
  all_keys.update(all_pressed, 501, collect_all);
  assert(all_events.size() == 20);
  for (size_t index = 0; index < all_events.size(); ++index) {
    assert(all_events[index].row == index / 4);
    assert(all_events[index].column == index % 4);
    assert(all_events[index].pressed);
  }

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

  // State queries outside the configured matrix must fail safely.
  bool out_of_range_thrown = false;
  try {
    all_keys.is_pressed(5, 0);
  } catch (const std::out_of_range&) {
    out_of_range_thrown = true;
  }
  assert(out_of_range_thrown);

  out_of_range_thrown = false;
  try {
    all_keys.is_pressed(0, 4);
  } catch (const std::out_of_range&) {
    out_of_range_thrown = true;
  }
  assert(out_of_range_thrown);

  return 0;
}
