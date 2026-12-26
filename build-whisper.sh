#!/usr/bin/env bash
# Build the upstream CPU-only engine for the AppImage, without host-specific instructions.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
git clone --depth 1 --branch v1.8.4 https://github.com/ggml-org/whisper.cpp.git "$work/whisper"
[[ "$(git -C "$work/whisper" rev-parse HEAD)" == 9386f239401074690479731c1e41683fbbeac557 ]]
cmake -S "$work/whisper" -B "$work/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF -DGGML_SSE42=OFF -DGGML_BMI2=OFF -DGGML_CPU_REPACK=OFF -DGGML_OPENMP=OFF -DGGML_AVX=OFF -DGGML_AVX2=OFF -DGGML_FMA=OFF -DGGML_F16C=OFF -DWHISPER_BUILD_TESTS=OFF -DWHISPER_BUILD_EXAMPLES=ON -DWHISPER_BUILD_SERVER=OFF
cmake --build "$work/build" --target whisper-cli --parallel 2
mkdir -p voice-bin
install -m 755 "$work/build/bin/whisper-cli" voice-bin/whisper-cli
install -m 644 "$work/whisper/LICENSE" voice-bin/LICENSE
voice-bin/whisper-cli --help >/dev/null 2>&1
