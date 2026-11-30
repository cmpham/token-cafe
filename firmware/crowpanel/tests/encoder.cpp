#include "../main/encoder.hpp"
#include <cassert>
#include <initializer_list>

int main() {
    // A is bit 1. Rising A with B low retains the existing clockwise direction.
    constexpr unsigned cycle[] = {0, 2, 3, 1};
    RotaryEncoder encoder;
    for (int start = 0; start < 4; ++start) {
        for (int direction : {1, -1}) {
            encoder.reset(cycle[start]);
            int pos = start;
            for (int detent = 0; detent < 8; ++detent) {
                int middle = (pos + direction + 4) % 4;
                int end = (middle + direction + 4) % 4;
                assert(encoder.update(cycle[middle]) == 0);
                assert(encoder.update(cycle[pos]) == 0); // Contact bounces back.
                assert(encoder.update(cycle[middle]) == 0);
                assert(encoder.update(cycle[end]) == direction);
                assert(encoder.update(cycle[end]) == 0);
                pos = end;
            }
            // An immediate reversal also takes exactly one detent.
            pos = (pos - direction + 4) % 4;
            assert(encoder.update(cycle[pos]) == 0);
            pos = (pos - direction + 4) % 4;
            assert(encoder.update(cycle[pos]) == -direction);
        }
    }
    encoder.reset(0);
    assert(encoder.update(2) == 0);
    assert(encoder.update(1) == 0); // Missed transition clears partial movement.
    assert(encoder.update(0) == 0);
    assert(encoder.update(2) == 1);
}
