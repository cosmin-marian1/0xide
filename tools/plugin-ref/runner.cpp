#include PLUGIN_HEADER

#include <bit>
#include <chrono>
#include <cmath>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <limits>
#include <vector>

int main(int argc, char** argv) {
    static_assert(std::endian::native == std::endian::little && sizeof(double) == 8);
    if (argc != 4 + kNumParameters) {
        std::cerr << "usage: runner input.f64le output.f64le sample_rate [normalized parameters]\n";
        return 2;
    }
    const float rate = std::strtof(argv[3], nullptr);
    if (!std::isfinite(rate) || rate <= 0) return 2;

    std::ifstream input(argv[1], std::ios::binary | std::ios::ate);
    const auto bytes = input.tellg();
    if (bytes <= 0 || bytes % 16 != 0 || bytes / 16 > std::numeric_limits<VstInt32>::max()) return 2;
    const auto count = static_cast<VstInt32>(bytes / 16);
    std::vector<double> interleaved(2ULL * count);
    input.seekg(0);
    if (!input.read(reinterpret_cast<char*>(interleaved.data()), bytes)) return 2;

    std::vector<double> left(count), right(count), outLeft(count), outRight(count);
    for (VstInt32 index = 0; index < count; ++index) {
        left[index] = interleaved[2ULL * index];
        right[index] = interleaved[2ULL * index + 1];
    }
    std::srand(1);
    PLUGIN_CLASS plugin(nullptr);
    plugin.setSampleRate(rate);
    for (int index = 0; index < kNumParameters; ++index) {
        char* end = nullptr;
        const char* argument = argv[4 + index];
        const float parameter = std::strtof(argument, &end);
        if (end == argument || *end != '\0' || !std::isfinite(parameter) || parameter < 0 || parameter > 1) return 2;
        plugin.setParameter(index, parameter);
    }

    double* channels[] = {left.data(), right.data()};
    double* outputs[] = {outLeft.data(), outRight.data()};
    const auto start = std::chrono::steady_clock::now();
    plugin.processDoubleReplacing(channels, outputs, count);
    const std::chrono::duration<double> elapsed = std::chrono::steady_clock::now() - start;
    std::cerr << "frames=" << count << " rate=" << rate
              << " cpu_percent=" << 100.0 * elapsed.count() * rate / count << '\n';
    for (VstInt32 index = 0; index < count; ++index) {
        interleaved[2ULL * index] = outLeft[index];
        interleaved[2ULL * index + 1] = outRight[index];
    }
    std::ofstream output(argv[2], std::ios::binary);
    return output.write(reinterpret_cast<const char*>(interleaved.data()), bytes) ? 0 : 1;
}
