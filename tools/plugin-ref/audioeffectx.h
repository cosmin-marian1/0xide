#pragma once

// Minimal host surface used by the upstream effect for offline processing.
#include <cstdint>
#include <cstdio>
#include <cstring>

using VstInt32 = std::int32_t;
using VstPlugCategory = int;
using audioMasterCallback = void*;
constexpr int kPlugCategEffect = 1;
constexpr int kVstMaxProgNameLen = 24;
constexpr int kVstMaxParamStrLen = 8;
constexpr int kVstMaxProductStrLen = 64;
constexpr int kVstMaxVendorStrLen = 64;

inline void vst_strncpy(char* destination, const char* text, int length) {
    std::snprintf(destination, length, "%s", text);
}

class AudioEffect {};
class AudioEffectX : public AudioEffect {
public:
    AudioEffectX(audioMasterCallback, int, int) {}
    void setSampleRate(float rate) { rate_ = rate; }
    float getSampleRate() const { return rate_; }
    void setNumInputs(int) {}
    void setNumOutputs(int) {}
    void setUniqueID(unsigned long) {}
    void canProcessReplacing() {}
    void canDoubleReplacing() {}
    void programsAreChunks(bool) {}
    void float2string(float value, char* text, int length) {
        std::snprintf(text, length, "%.4f", value);
    }

private:
    float rate_ = 48000;
};
