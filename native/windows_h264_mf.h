#pragma once
// Private Media Foundation utilities shared by the native ABI and validation probe.
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <mfapi.h>
#include <mferror.h>
#include <mfidl.h>
#include <mftransform.h>
#include <codecapi.h>
#include <wmcodecdsp.h>
#include <strmif.h>
#include <wrl/client.h>
#include <algorithm>
#include <charconv>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
#include <vector>

namespace linkloom_mf {
using Microsoft::WRL::ComPtr;
using Clock = std::chrono::steady_clock;
using Sample = ComPtr<IMFSample>;

static void check(HRESULT hr, const char* op) {
    if (FAILED(hr)) {
        char code[16];
        std::snprintf(code, sizeof(code), "0x%08lX", static_cast<unsigned long>(hr));
        throw std::runtime_error(std::string(op) + " " + code);
    }
}
static void require(bool yes, const char* reason) {
    if (!yes) throw std::runtime_error(reason);
}

class Foundation {
  public:
    Foundation() {
        check(CoInitializeEx(nullptr, COINIT_MULTITHREADED), "CoInitializeEx");
        const HRESULT hr = MFStartup(MF_VERSION, MFSTARTUP_FULL);
        if (FAILED(hr)) CoUninitialize();
        check(hr, "MFStartup");
    }
    ~Foundation() {
        MFShutdown();
        CoUninitialize();
    }
};

struct Config {
    bool hardware;
    UINT32 width;
    UINT32 height;
    UINT32 fps;
    UINT32 bitrate; // bits/s
    UINT32 frames;
};

static ComPtr<IMFMediaType> videoType(const Config& c, REFGUID subtype) {
    ComPtr<IMFMediaType> type;
    check(MFCreateMediaType(&type), "MFCreateMediaType");
    check(type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video), "major type");
    check(type->SetGUID(MF_MT_SUBTYPE, subtype), "subtype");
    check(MFSetAttributeSize(type.Get(), MF_MT_FRAME_SIZE, c.width, c.height), "frame size");
    check(MFSetAttributeRatio(type.Get(), MF_MT_FRAME_RATE, c.fps, 1), "frame rate");
    check(MFSetAttributeRatio(type.Get(), MF_MT_PIXEL_ASPECT_RATIO, 1, 1), "aspect");
    check(type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive), "interlace");
    return type;
}

struct Activations {
    IMFActivate** items = nullptr;
    UINT32 count = 0;
    ~Activations() {
        for (UINT32 i = 0; i < count; ++i) items[i]->Release();
        CoTaskMemFree(items);
    }
};

class Codec {
    ComPtr<IMFTransform> mft;
    ComPtr<IMFActivate> activation;
    ComPtr<IMFMediaEventGenerator> events;
    DWORD inId = 0;
    DWORD outId = 0;
    bool decoder;
    UINT32 inputCredits = 0;
    bool started = false;

    void reviseOutput() {
        for (DWORD i = 0; ; ++i) {
            ComPtr<IMFMediaType> type;
            check(mft->GetOutputAvailableType(outId, i, &type), "decoder NV12 output type");
            GUID subtype{};
            if (SUCCEEDED(type->GetGUID(MF_MT_SUBTYPE, &subtype)) && subtype == MFVideoFormat_NV12) {
                check(mft->SetOutputType(outId, type.Get(), 0), "decoder SetOutputType(NV12)");
                return;
            }
        }
    }

    Sample allocateOutput() {
        MFT_OUTPUT_STREAM_INFO info{};
        check(mft->GetOutputStreamInfo(outId, &info), "GetOutputStreamInfo");
        if (info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES)) {
            return {};
        }
        require(info.cbSize > 0 && info.cbSize <= 32u * 1024 * 1024, "invalid output allocation");
        ComPtr<IMFMediaBuffer> buffer;
        // MFCreateAlignedMemoryBuffer uses alignment-1, like MFT stream info.
        check(MFCreateAlignedMemoryBuffer(info.cbSize, info.cbAlignment, &buffer), "allocate output buffer");
        Sample sample;
        check(MFCreateSample(&sample), "allocate output sample");
        check(sample->AddBuffer(buffer.Get()), "attach output data");
        return sample;
    }

    using Receive = std::function<void(IMFSample*)>;
    bool output(const Receive& receive) {
        Sample caller = allocateOutput();
        MFT_OUTPUT_DATA_BUFFER data{};
        data.dwStreamID = outId;
        data.pSample = caller.Get();
        DWORD status = 0;
        const HRESULT hr = mft->ProcessOutput(0, 1, &data, &status);
        if (data.pEvents) data.pEvents->Release();
        Sample result;
        if (data.pSample != caller.Get()) result.Attach(data.pSample);
        else result = std::move(caller);
        if (hr == MF_E_TRANSFORM_NEED_MORE_INPUT) return false;
        if (hr == MF_E_TRANSFORM_STREAM_CHANGE && decoder) {
            reviseOutput();
            return true;
        }
        check(hr, decoder ? "decode ProcessOutput" : "encode ProcessOutput");
        if (result) receive(result.Get());
        return true;
    }

    bool nextEvent(MediaEventType& type) {
        ComPtr<IMFMediaEvent> item;
        const HRESULT hr = events->GetEvent(MF_EVENT_FLAG_NO_WAIT, &item);
        if (hr == MF_E_NO_EVENTS_AVAILABLE) return false;
        check(hr, "MFT GetEvent");
        HRESULT eventResult = S_OK;
        check(item->GetStatus(&eventResult), "event GetStatus");
        check(eventResult, "MFT event status");
        check(item->GetType(&type), "event GetType");
        return true;
    }

    MediaEventType event() {
        const auto expiry = Clock::now() + std::chrono::seconds(5);
        while (Clock::now() < expiry) {
            MediaEventType type{};
            if (nextEvent(type)) return type;
            SwitchToThread();
        }
        throw std::runtime_error("MFT timed out waiting for input or output (5 s)");
    }

    HRESULT property(REFGUID key, VARIANT value) {
        ComPtr<ICodecAPI> api;
        const HRESULT hr = mft.As(&api);
        return FAILED(hr) ? hr : api->SetValue(&key, &value);
    }

  public:
    bool lowLatency = false;
    bool noBFrames = false;
    bool cbr = false;
    std::wstring hardwareName;
    void requestKeyframe() {
        VARIANT value{};
        value.vt = VT_UI4;
        value.ulVal = 1;
        check(property(CODECAPI_AVEncVideoForceKeyFrame, value), "request keyframe");
    }

    Codec(const Config& c, bool decoder) : decoder(decoder) {
        if (!decoder && c.hardware) {
            MFT_REGISTER_TYPE_INFO output{MFMediaType_Video, MFVideoFormat_H264};
            Activations available;
            check(MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
                           nullptr, &output, &available.items, &available.count), "MFTEnumEx(H264/hardware)");
            require(available.count != 0, "no hardware H.264 encoder registered");
            // Never silently substitute the Microsoft software encoder for a hardware request.
            activation = available.items[0];
            WCHAR* label = nullptr;
            UINT32 count = 0;
            if (SUCCEEDED(activation->GetAllocatedString(MFT_FRIENDLY_NAME_Attribute, &label, &count))) {
                hardwareName.assign(label, count);
                CoTaskMemFree(label);
            }
            check(activation->ActivateObject(IID_PPV_ARGS(&mft)), "activate hardware H.264 encoder");
        } else {
            check(CoCreateInstance(decoder ? __uuidof(CMSH264DecoderMFT) : __uuidof(CMSH264EncoderMFT),
                                   nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&mft)),
                  decoder ? "create Microsoft H.264 decoder" : "create Microsoft H.264 encoder");
        }
        ComPtr<IMFAttributes> attrs;
        bool latencyAttribute = false;
        if (SUCCEEDED(mft->GetAttributes(&attrs))) {
            latencyAttribute = SUCCEEDED(attrs->SetUINT32(MF_LOW_LATENCY, TRUE));
            UINT32 async = 0;
            if (SUCCEEDED(attrs->GetUINT32(MF_TRANSFORM_ASYNC, &async)) && async) {
                check(attrs->SetUINT32(MF_TRANSFORM_ASYNC_UNLOCK, TRUE), "unlock asynchronous MFT");
                check(mft.As(&events), "query asynchronous events");
            }
        }
        const HRESULT streams = mft->GetStreamIDs(1, &inId, 1, &outId);
        if (streams != E_NOTIMPL) check(streams, "GetStreamIDs");
        VARIANT low{};
        low.vt = VT_BOOL;
        low.boolVal = VARIANT_TRUE;
        const bool latencyProperty = SUCCEEDED(property(CODECAPI_AVLowLatencyMode, low));
        lowLatency = decoder ? latencyAttribute : latencyProperty;
        auto encoded = videoType(c, MFVideoFormat_H264);
        if (decoder) {
            check(mft->SetInputType(inId, encoded.Get(), 0), "decoder set H.264 input");
            reviseOutput();
        } else {
            VARIANT b{};
            b.vt = VT_UI4;
            b.ulVal = 0;
            noBFrames = SUCCEEDED(property(CODECAPI_AVEncMPVDefaultBPictureCount, b));
            VARIANT mode{};
            mode.vt = VT_UI4;
            mode.ulVal = eAVEncCommonRateControlMode_CBR;
            cbr = SUCCEEDED(property(CODECAPI_AVEncCommonRateControlMode, mode));
            check(encoded->SetUINT32(MF_MT_AVG_BITRATE, c.bitrate), "bitrate");
            check(encoded->SetUINT32(MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base), "H.264 Baseline");
            check(mft->SetOutputType(outId, encoded.Get(), 0), "encoder set H.264 output");
            auto raw = videoType(c, MFVideoFormat_NV12);
            check(mft->SetInputType(inId, raw.Get(), 0), "encoder set NV12 input");
        }
    }

    ~Codec() {
        if (started) mft->ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        if (activation) activation->ShutdownObject();
    }

    // Consume only ready events; do not busy-wait on the calling thread.
    void poll(const Receive& receive) {
        if (!events) return;
        MediaEventType type{};
        for (UINT32 i = 0; i < 32 && nextEvent(type); ++i) {
            switch (type) {
                case METransformNeedInput:
                    require(inputCredits < 1024, "invalid number of MFT input events");
                    ++inputCredits;
                    break;
                case METransformHaveOutput: output(receive); break;
                default: break;
            }
        }
    }

    bool canSubmit() const { return !events || inputCredits != 0; }

    ComPtr<IMFMediaType> currentOutputType() const {
        ComPtr<IMFMediaType> type;
        check(mft->GetOutputCurrentType(outId, &type), "GetOutputCurrentType");
        return type;
    }

    void start() {
        check(mft->ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0), "begin streaming");
        check(mft->ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0), "start stream");
        started = true;
    }

    void process(IMFSample* input, const Receive& receive, bool force = false) {
        if (events) {
            while (!inputCredits) {
                switch (event()) {
                    case METransformNeedInput: ++inputCredits; break;
                    case METransformHaveOutput: output(receive); break;
                    default: break;
                }
            }
        }
        if (force) requestKeyframe();
        HRESULT hr = mft->ProcessInput(inId, input, 0);
        if (hr == MF_E_NOTACCEPTING && !events) {
            while (output(receive)) {}
            hr = mft->ProcessInput(inId, input, 0);
        }
        check(hr, decoder ? "decode ProcessInput" : "encode ProcessInput");
        if (events) --inputCredits;
        if (!events) while (output(receive)) {}
    }

    void drain(const Receive& receive) {
        check(mft->ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, inId), "end stream");
        check(mft->ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0), "drain");
        if (!events) {
            while (output(receive)) {}
            return;
        }
        for (;;) {
            switch (event()) {
                case METransformHaveOutput: output(receive); break;
                case METransformDrainComplete: return;
                default: break;
            }
        }
    }
};

static LONGLONG pts(const Config& c, UINT32 index) {
    return static_cast<LONGLONG>(index) * 10'000'000 / c.fps;
}

} // namespace linkloom_mf
