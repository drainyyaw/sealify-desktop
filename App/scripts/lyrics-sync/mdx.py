"""Stereo source separation for short Flow transitions, at 44.1 kHz."""
import hashlib
import os

import numpy as np
import onnxruntime as ort
import soxr


RATE = 44100
HOP = 1024
WIDTH = 256
VOCAL = 'UVR-MDX-NET-Voc_FT.onnx'
BACKING = 'UVR-MDX-NET-Inst_HQ_4.onnx'
# Original UVR model parameters: https://github.com/Anjok07/ultimatevocalremovergui/blob/master/uvr6/data/mdx_model_data.json
# Voc_FT predicts only the first 3072 bins of a 7680 point transform.
MODELS = {
    VOCAL: ('534b2070fcc7df514b13ef660dc8cbb328679c2374d04354a5c42bb14ecce111', 7680, 3072, 1.021),
    BACKING: ('3c4b5b9b05090fdf238f38ba5046813982d50e2a652e9cb3324ea79720c3c9c8', 5120, 2560, 1.019),
}


def session(path, gpu):
    options = ort.SessionOptions()
    options.inter_op_num_threads = 1
    options.intra_op_num_threads = min(6, max(1, (os.cpu_count() or 4) // 2))
    options.enable_mem_pattern = not gpu
    options.execution_mode = ort.ExecutionMode.ORT_SEQUENTIAL
    options.log_severity_level = 3
    if gpu:
        options.add_free_dimension_override_by_name('batch_size', 1)
    providers = ['CPUExecutionProvider']
    if gpu:
        providers.insert(0, 'DmlExecutionProvider')
    return ort.InferenceSession(str(path), options, providers=providers)


def predict(pcm, model, fft_size, bins, gain, denoise=True, stride=160):
    # Use a single sample grid for both channels and all overlapping MDX
    # windows. Blend complex predictions before one inverse transform.
    half = fft_size // 2
    window = np.hanning(fft_size + 1)[:-1].astype(np.float32)
    context = 24
    count = (len(pcm) + HOP - 1) // HOP + 1
    chunks = max(1, 1 + (count + 2 * context - WIDTH + stride - 1) // stride)
    frames = WIDTH + (chunks - 1) * stride
    before = (frames - count) // 2
    left = half + before * HOP
    length = fft_size + HOP * (frames - 1)
    padded = np.pad(pcm.T, ((0, 0), (left, length - left - len(pcm))))
    view = np.lib.stride_tricks.sliding_window_view(padded, fft_size, axis=1)[:, ::HOP]
    output = np.zeros((2, frames, half + 1), dtype=np.complex64)
    weights = np.zeros(frames, dtype=np.float32)
    envelope = np.hanning(WIDTH + 2)[1:-1].astype(np.float32)
    for start in range(0, frames - WIDTH + 1, stride):
        block = slice(start, start + WIDTH)
        data = np.fft.rfft(view[:, block] * window)[:, :, :bins].transpose(0, 2, 1)
        # Packed channels are L.real, L.imag, R.real, R.imag.
        x = np.empty((1, 4, bins, WIDTH), dtype=np.float32)
        x[0, 0::2] = data.real
        x[0, 1::2] = data.imag
        x[:, :, :3] = 0
        y = model.run(None, {'input': x})[0]
        if denoise:
            y -= model.run(None, {'input': -x})[0]
            y *= 0.5
        if y.shape != x.shape or not np.isfinite(y).all():
            raise ValueError('invalid MDX prediction')
        dest = output[:, block, :bins]
        dest.real += y[0, 0::2].transpose(0, 2, 1) * envelope[:, None]
        dest.imag += y[0, 1::2].transpose(0, 2, 1) * envelope[:, None]
        weights[block] += envelope
    output *= (gain / weights)[None, :, None]
    signal = np.zeros_like(padded)
    norm = np.zeros(length, np.float32)
    square = window * window
    for i in range(0, frames, 32):
        segment = np.fft.irfft(output[:, i:i+32]) * window
        for j, frame in enumerate(segment.transpose(1, 0, 2), i):
            region = slice(j * HOP, j * HOP + fft_size)
            signal[:, region] += frame
            norm[region] += square
    region = slice(left, left + len(pcm))
    return (signal[:, region] / norm[region]).T.copy()


def combine(primary, residual):
    # If the vocal model hears a strong lead that the instrumental model
    # retains, reduce bleed. Share a smooth envelope across the stereo pair.
    hop = RATE // 10
    starts = np.arange(0, len(primary), hop)
    def power(signal):
        return np.add.reduceat(np.sum(signal * signal, axis=1), starts) + 1e-9

    weights = 0.75 * np.minimum(1, 2 * power(residual) / power(primary))
    weight = np.interp(np.arange(len(primary)), starts + hop // 2, weights).astype('f')
    return residual + weight[:, None] * (primary - residual)


def separate(pcm, folder, gpu=True):
    if not pcm.any():
        return np.zeros_like(pcm)
    def estimate(name, accelerated):
        digest, fft_size, bins, gain = MODELS[name]
        path = folder / name
        with path.open('rb') as data:
            if hashlib.file_digest(data, 'sha256').hexdigest() != digest:
                raise ValueError('incorrect MDX weights')
        model = session(path, accelerated)
        if accelerated and 'DmlExecutionProvider' not in model.get_providers():
            raise RuntimeError('DirectML unavailable')
        model.disable_fallback()
        return predict(pcm, model, fft_size, bins, gain, denoise=accelerated,
                       stride=160 if accelerated else 192)

    if gpu and 'DmlExecutionProvider' in ort.get_available_providers():
        try:
            voice = estimate(VOCAL, True)
            instrumental = estimate(BACKING, True)
            return combine(voice, pcm - instrumental)
        except (RuntimeError, ort.capi.onnxruntime_pybind11_state.Fail,
                ort.capi.onnxruntime_pybind11_state.RuntimeException,
                ort.capi.onnxruntime_pybind11_state.EPFail):
            # A driver may reject a graph at session creation or first run.
            pass
    return estimate(VOCAL, False)


def flow_vocals(stream, output, folder, rate, gpu=True):
    if rate not in (44100, 48000):
        raise ValueError('invalid clip rate')
    limit = 18 * rate * 8
    raw = stream.read(limit + 1)
    if not 0 < len(raw) <= limit or len(raw) % 8:
        raise ValueError('invalid stereo clip')
    pcm = np.frombuffer(raw, dtype='<f4').reshape(-1, 2)
    if not np.isfinite(pcm).all():
        raise ValueError('invalid signal')
    signal = pcm if rate == RATE else soxr.resample(pcm, rate, RATE, quality='VHQ')
    voice = separate(signal, folder, gpu)
    if rate != RATE:
        voice = soxr.resample(voice, RATE, rate, quality='VHQ')
        # Compensate only for rounding the final frame on a partial clip.
        if len(voice) == len(pcm) - 1:
            voice = np.pad(voice, ((0, 1), (0, 0)), mode='edge')
        voice = voice[:len(pcm)]
    if voice.shape != pcm.shape or not np.isfinite(voice).all():
        raise ValueError('incomplete stem')
    output.write(voice.astype('<f4', copy=False).tobytes())
    output.flush()
