#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <iterator>
#include <limits>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#if defined(__APPLE__) || defined(__linux__)
#include <sys/resource.h>
#endif

#define PTT_SHARED_LIB
#include POCKETTTS_CPP_SOURCE_FILE

namespace {

using Clock = std::chrono::steady_clock;

struct Options {
    std::filesystem::path models;
    std::filesystem::path voice;
    std::optional<std::filesystem::path> output;
    std::string text;
    std::string precision = "int8";
    std::uint64_t seed = 42;
    int threads = 2;
    int warmups = 2;
    int iterations = 10;
};

struct Measurement {
    double first_audio_ms = 0;
    double completion_ms = 0;
    std::size_t audio_samples = 0;
    std::size_t audio_frames = 0;
};

constexpr std::size_t MAX_TEXT_BYTES = 16384;
constexpr std::size_t MAX_AUDIO_SAMPLES = 24000 * 60 * 10;

[[noreturn]] void usage_error() {
    throw std::runtime_error("invalid command line");
}

int parse_positive(const char* value, int maximum) {
    char* end = nullptr;
    const long parsed = std::strtol(value, &end, 10);
    if (!value[0] || !end || *end || parsed < 1 || parsed > maximum) usage_error();
    return static_cast<int>(parsed);
}

int parse_nonnegative(const char* value, int maximum) {
    char* end = nullptr;
    const long parsed = std::strtol(value, &end, 10);
    if (!value[0] || !end || *end || parsed < 0 || parsed > maximum) usage_error();
    return static_cast<int>(parsed);
}

std::uint64_t parse_seed(const char* value) {
    char* end = nullptr;
    const unsigned long long parsed = std::strtoull(value, &end, 10);
    if (!value[0] || !end || *end || parsed > std::numeric_limits<std::uint32_t>::max()) {
        usage_error();
    }
    return static_cast<std::uint64_t>(parsed);
}

Options parse_options(int argc, char** argv) {
    Options options;
    std::optional<std::filesystem::path> text_file;
    for (int index = 1; index < argc; ++index) {
        const std::string argument = argv[index];
        auto next = [&]() -> const char* {
            if (++index >= argc) usage_error();
            return argv[index];
        };
        if (argument == "--models") options.models = next();
        else if (argument == "--voice") options.voice = next();
        else if (argument == "--text") {
            if (!options.text.empty() || text_file) usage_error();
            options.text = next();
        }
        else if (argument == "--text-file") {
            if (!options.text.empty() || text_file) usage_error();
            text_file = std::filesystem::path(next());
        }
        else if (argument == "--output") options.output = std::filesystem::path(next());
        else if (argument == "--precision") options.precision = next();
        else if (argument == "--seed") options.seed = parse_seed(next());
        else if (argument == "--threads") options.threads = parse_positive(next(), 64);
        else if (argument == "--warmups") options.warmups = parse_nonnegative(next(), 100);
        else if (argument == "--iterations") options.iterations = parse_positive(next(), 100);
        else usage_error();
    }
    if (text_file) {
        std::ifstream input(*text_file, std::ios::binary);
        if (!input) usage_error();
        options.text.assign(
            std::istreambuf_iterator<char>(input),
            std::istreambuf_iterator<char>()
        );
    }
    if (options.models.empty() || options.voice.empty() || options.text.empty()) usage_error();
    if (
        options.precision != "int8" &&
        options.precision != "mixed" &&
        options.precision != "fp32"
    ) {
        usage_error();
    }
    if (options.text.size() > MAX_TEXT_BYTES) usage_error();
    return options;
}

double milliseconds(Clock::duration duration) {
    return std::chrono::duration<double, std::milli>(duration).count();
}

Measurement synthesize(
    pocket_tts::PocketTTS& engine,
    const Options& options,
    std::vector<float>* retained_audio = nullptr
) {
    const auto started = Clock::now();
    std::optional<Clock::time_point> first_audio;
    Measurement result;
    bool callback_failed = false;
    pocket_tts::rng::seed(options.seed);
    engine.stream(options.text, options.voice.string(), [&](const float* samples, std::size_t count) {
        if (!samples || count == 0) return true;
        if (!first_audio) first_audio = Clock::now();
        if (count > MAX_AUDIO_SAMPLES - std::min(result.audio_samples, MAX_AUDIO_SAMPLES)) {
            callback_failed = true;
            return false;
        }
        result.audio_samples += count;
        ++result.audio_frames;
        if (retained_audio) {
            try {
                retained_audio->insert(retained_audio->end(), samples, samples + count);
            } catch (...) {
                callback_failed = true;
                return false;
            }
        }
        return true;
    });
    const auto completed = Clock::now();
    if (callback_failed || !first_audio || result.audio_samples == 0 || result.audio_frames == 0) {
        throw std::runtime_error("synthesis returned no audio");
    }
    result.first_audio_ms = milliseconds(*first_audio - started);
    result.completion_ms = milliseconds(completed - started);
    return result;
}

std::uint64_t peak_rss_bytes() {
#if defined(__APPLE__) || defined(__linux__)
    rusage usage{};
    if (getrusage(RUSAGE_SELF, &usage) != 0 || usage.ru_maxrss < 0) return 0;
#if defined(__APPLE__)
    return static_cast<std::uint64_t>(usage.ru_maxrss);
#else
    return static_cast<std::uint64_t>(usage.ru_maxrss) * 1024;
#endif
#else
    return 0;
#endif
}

void print_measurement(const Measurement& measurement, int index) {
    const double duration_ms = static_cast<double>(measurement.audio_samples) / 24.0;
    const double rtf = measurement.completion_ms / duration_ms;
    std::cout << "    {\"index\":" << index
              << ",\"first_audio_ms\":" << measurement.first_audio_ms
              << ",\"completion_ms\":" << measurement.completion_ms
              << ",\"audio_duration_ms\":" << duration_ms
              << ",\"real_time_factor\":" << rtf
              << ",\"audio_samples\":" << measurement.audio_samples
              << ",\"audio_frames\":" << measurement.audio_frames << "}";
}

}  // namespace

int main(int argc, char** argv) {
    try {
        const Options options = parse_options(argc, argv);
        pocket_tts::Config config;
        config.models_dir = options.models.string();
        config.tokenizer_path = (options.models / "tokenizer.model").string();
        config.voices_dir = options.voice.parent_path().string();
        config.precision = options.precision;
        config.num_threads = options.threads;
        config.voice_cache = true;
        config.verbose = false;

        const auto initialize_started = Clock::now();
        pocket_tts::PocketTTS engine(config);
        const double initialize_ms = milliseconds(Clock::now() - initialize_started);

        for (int index = 0; index < options.warmups; ++index) {
            (void)synthesize(engine, options);
        }

        std::vector<Measurement> measurements;
        measurements.reserve(static_cast<std::size_t>(options.iterations));
        std::vector<float> retained_audio;
        for (int index = 0; index < options.iterations; ++index) {
            measurements.push_back(synthesize(
                engine,
                options,
                options.output && index + 1 == options.iterations ? &retained_audio : nullptr
            ));
        }

        const auto cancel_started = Clock::now();
        std::optional<Clock::time_point> cancel_first_audio;
        std::size_t cancel_frames = 0;
        pocket_tts::rng::seed(options.seed);
        engine.stream(options.text, options.voice.string(), [&](const float*, std::size_t count) {
            if (count == 0) return true;
            if (!cancel_first_audio) cancel_first_audio = Clock::now();
            ++cancel_frames;
            return false;
        });
        const auto cancel_completed = Clock::now();
        if (!cancel_first_audio || cancel_frames != 1) {
            throw std::runtime_error("cancellation callback contract failed");
        }

        if (options.output) {
            pocket_tts::PocketTTS::save_audio(
                pocket_tts::AudioData{std::move(retained_audio), pocket_tts::PocketTTS::SR},
                options.output->string()
            );
        }

        std::cout << std::fixed << std::setprecision(6);
        std::cout << "{\n"
                  << "  \"schema\":\"pockettts_cpp.evaluation/1\",\n"
                  << "  \"upstream_commit\":\"e801e7d6c2692121a39e80ae525cb5265174a495\",\n"
                  << "  \"engine_source_sha256\":\"8c7cc2207d1147dcea1cc42a69a90bfa7830952f295194e7186d63dbcf0a6445\",\n"
                  << "  \"patches\":[\"mixed_precision\"],\n"
                  << "  \"precision\":\"" << options.precision << "\",\n"
                  << "  \"seed\":" << options.seed << ",\n"
                  << "  \"threads\":" << options.threads << ",\n"
                  << "  \"warmups\":" << options.warmups << ",\n"
                  << "  \"initialize_ms\":" << initialize_ms << ",\n"
                  << "  \"iterations\":[\n";
        for (std::size_t index = 0; index < measurements.size(); ++index) {
            print_measurement(measurements[index], static_cast<int>(index));
            std::cout << (index + 1 == measurements.size() ? "\n" : ",\n");
        }
        std::cout << "  ],\n"
                  << "  \"cancellation\":{\"trigger\":\"after_first_audio\","
                  << "\"first_audio_ms\":" << milliseconds(*cancel_first_audio - cancel_started) << ","
                  << "\"callback_to_return_ms\":" << milliseconds(cancel_completed - *cancel_first_audio) << ","
                  << "\"audio_frames\":" << cancel_frames << "},\n"
                  << "  \"peak_rss\":{\"bytes\":" << peak_rss_bytes()
                  << ",\"method\":\"getrusage_maxrss\"}\n"
                  << "}\n";
        return 0;
    } catch (...) {
        std::cerr << "PocketTTS.cpp evaluation failed\n";
        return 1;
    }
}
