// Persistent local Whisper worker. Protocol on stdin/stdout only, no server.
#include "whisper.h"
#include "ggml-backend.h"
#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
#include <string>
#include <vector>
#include <sys/prctl.h>
#include <signal.h>
#include <unistd.h>

namespace {
std::atomic<bool> selected{false}, failed{false};
void backend_log(enum ggml_log_level, const char *s, void *) {
    if (strstr(s, "using Vulkan")) selected = true;
    if (strstr(s, "failed to initialize Vulkan")) failed = true;
}
int select_gpu(std::string &device) {
    int index=0, best=-1, score=0;
    for (size_t i=0;i<ggml_backend_dev_count();++i) {
        auto dev=ggml_backend_dev_get(i);
        auto type=ggml_backend_dev_type(dev);
        if (type!=GGML_BACKEND_DEVICE_TYPE_GPU && type!=GGML_BACKEND_DEVICE_TYPE_IGPU) continue;
        int idx=index++;
        std::string name=ggml_backend_dev_name(dev);
        if (name.find("Vulkan")!=0) continue;
        std::string desc=ggml_backend_dev_description(dev);
        std::string lower=desc;
        for (auto &c:lower) c=static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        if (lower.find("llvmpipe")!=std::string::npos || lower.find("lavapipe")!=std::string::npos ||
            lower.find("swiftshader")!=std::string::npos || lower.find("software")!=std::string::npos) continue;
        int priority=type==GGML_BACKEND_DEVICE_TYPE_GPU?2:1;
        if (priority>score) { score=priority; best=idx; device=name+" "+desc; }
    }
    return best;
}
bool write_frame(const std::string &s) {
    const uint32_t len=static_cast<uint32_t>(s.size());
    return fwrite(&len,1,4,stdout)==4 && fwrite(s.data(),1,len,stdout)==len && fflush(stdout)==0;
}
}
int main(int argc,char **argv) {
    if (argc!=3) return 2;
    const auto parent=getppid();
    if (prctl(PR_SET_PDEATHSIG,SIGTERM)!=0 || getppid()!=parent) return 3;
    whisper_log_set(backend_log,nullptr);
    std::string device;
    auto opts=whisper_context_default_params();
    opts.use_gpu=true;
    opts.gpu_device=select_gpu(device);
    if (opts.gpu_device<0) return 10;
    opts.flash_attn=false;
    std::unique_ptr<whisper_context,decltype(&whisper_free)> ctx(
        whisper_init_from_file_with_params(argv[1],opts),whisper_free);
    if (!ctx || !selected || failed) return 11;
    if (!write_frame(device)) return 12;
    uint32_t size=0;
    while (fread(&size,1,4,stdin)==4) {
        if (size<2 || size%2 || size>480000) return 13;
        std::vector<int16_t> pcm(size/2);
        if (fread(pcm.data(),1,size,stdin)!=size) return 14;
        int peak=1;
        for (int x:pcm) peak=std::max(peak,std::abs(x));
        const float gain=std::clamp(12000.f/peak,1.f,4.f)/32768.f;
        std::vector<float> audio(std::max<size_t>(24000,pcm.size()),0.f);
        for (size_t j=0;j<pcm.size();j++) audio[j]=pcm[j]*gain;
        auto params=whisper_full_default_params(WHISPER_SAMPLING_BEAM_SEARCH);
        params.n_threads=std::clamp<long>(sysconf(_SC_NPROCESSORS_ONLN),1,4);
        params.language=argv[2];
        params.greedy.best_of=3;
        params.beam_search.beam_size=3;
        params.temperature_inc=0;
        params.no_context=true;
        params.no_timestamps=true;
        params.print_realtime=params.print_timestamps=params.print_progress=params.print_special=false;
        if (whisper_full(ctx.get(),params,audio.data(),static_cast<int>(audio.size()))!=0 || failed) return 15;
        std::string result;
        for(int j=0;j<whisper_full_n_segments(ctx.get());j++) {
            const char *segment=whisper_full_get_segment_text(ctx.get(),j);
            if (segment) result+=segment;
        }
        if (result.size()>16384 || !write_frame(result)) return 16;
    }
    return 0;
}
