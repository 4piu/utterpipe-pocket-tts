cmake_minimum_required(VERSION 3.28)
project(pockettts_cpp_evaluation LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

set(POCKETTTS_CPP_SOURCE_DIR "" CACHE PATH "Pinned PocketTTS.cpp source checkout")
set(POCKETTTS_CPP_BUILD_DIR "" CACHE PATH "Configured PocketTTS.cpp build directory")

if(NOT EXISTS "${POCKETTTS_CPP_SOURCE_DIR}/pocket_tts.cpp")
    message(FATAL_ERROR "POCKETTTS_CPP_SOURCE_DIR must contain pocket_tts.cpp")
endif()
file(SHA256 "${POCKETTTS_CPP_SOURCE_DIR}/pocket_tts.cpp" POCKETTTS_CPP_SOURCE_SHA256)
if(NOT POCKETTTS_CPP_SOURCE_SHA256 STREQUAL
   "c9a844bd66c85d1a2831deb63b1ee61d0ab1c1a4810ce492378cb1c316fa289d")
    message(FATAL_ERROR "pocket_tts.cpp does not match the pinned evaluation source")
endif()
if(NOT EXISTS "${POCKETTTS_CPP_BUILD_DIR}/_deps/onnxruntime-src/include/onnxruntime_cxx_api.h")
    message(FATAL_ERROR "POCKETTTS_CPP_BUILD_DIR must contain the configured upstream dependencies")
endif()

set(ORT_ROOT "${POCKETTTS_CPP_BUILD_DIR}/_deps/onnxruntime-src")
set(SENTENCEPIECE_SOURCE "${POCKETTTS_CPP_BUILD_DIR}/_deps/sentencepiece-src")
set(SENTENCEPIECE_LIBRARY "${POCKETTTS_CPP_BUILD_DIR}/_deps/sentencepiece-build/src/libsentencepiece.a")
set(DR_LIBS_SOURCE "${POCKETTTS_CPP_BUILD_DIR}/_deps/dr_libs-src")

if(WIN32)
    set(ONNXRUNTIME_LIBRARY "${ORT_ROOT}/lib/onnxruntime.lib")
elseif(APPLE)
    set(ONNXRUNTIME_LIBRARY "${ORT_ROOT}/lib/libonnxruntime.dylib")
else()
    set(ONNXRUNTIME_LIBRARY "${ORT_ROOT}/lib/libonnxruntime.so")
endif()

add_executable(pockettts-cpp-evaluation benchmark.cpp)
target_compile_definitions(
    pockettts-cpp-evaluation
    PRIVATE POCKETTTS_CPP_SOURCE_FILE="${POCKETTTS_CPP_SOURCE_DIR}/pocket_tts.cpp"
)
target_include_directories(
    pockettts-cpp-evaluation
    PRIVATE
        "${ORT_ROOT}/include"
        "${SENTENCEPIECE_SOURCE}/src"
        "${DR_LIBS_SOURCE}"
)
target_link_libraries(
    pockettts-cpp-evaluation
    PRIVATE "${ONNXRUNTIME_LIBRARY}" "${SENTENCEPIECE_LIBRARY}"
)
if(MSVC)
    target_compile_options(pockettts-cpp-evaluation PRIVATE /W4)
else()
    target_compile_options(pockettts-cpp-evaluation PRIVATE -Wall -Wextra -Wpedantic)
endif()

if(APPLE)
    set_target_properties(
        pockettts-cpp-evaluation
        PROPERTIES BUILD_RPATH "${ORT_ROOT}/lib"
    )
elseif(UNIX)
    target_link_libraries(pockettts-cpp-evaluation PRIVATE pthread dl)
    set_target_properties(
        pockettts-cpp-evaluation
        PROPERTIES BUILD_RPATH "${ORT_ROOT}/lib"
    )
elseif(WIN32)
    target_link_libraries(pockettts-cpp-evaluation PRIVATE ws2_32)
endif()
