#pragma once

// This CrowPanel has two mechanical detents per full quadrature cycle.
class RotaryEncoder {
  public:
    void reset(unsigned phases) {
        previous = phases;
        travel = 0;
    }

    int update(unsigned phases) {
        const unsigned changed = previous ^ phases;
        previous = phases;
        if (changed == 0)
            return 0;
        if (changed == 3) {
            // Both phases changed between samples. The direction is ambiguous.
            travel = 0;
            return 0;
        }
        const bool equal = phases == 0 || phases == 3;
        const bool forward = changed == 2 ? !equal : equal;
        travel += forward ? 1 : -1;
        if (travel != 2 && travel != -2)
            return 0;
        travel = 0;
        return forward ? 1 : -1;
    }

  private:
    unsigned previous = 0;
    int travel = 0;
};
