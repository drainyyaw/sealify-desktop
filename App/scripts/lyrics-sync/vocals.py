"""In-memory Spleeter 2stems fallback for vocals obscured by the backing track."""
import hashlib

import numpy as np
import onnxruntime as ort
import soxr

MODELS = {
    'vocals.fp16.onnx': '24cef84aedcd1fe87c0b743ef3370ad34dc1fabf6c9014d6128a75a538c7b668',
    'accompaniment.fp16.onnx': 'd14cea55793cc531a5875f5f4da08207d1c5ab9292e8e0099a104eecb014fcc0',
}


def _models(folder, config):
    models = []
    for name, digest in MODELS.items():
        path = folder/name
        with path.open('rb') as data:
            if hashlib.file_digest(data, 'sha256').hexdigest() != digest:
                raise ValueError('separation model')
        models.append(ort.InferenceSession(str(path), config, providers=['CPUExecutionProvider']))
    return models


def isolate(samples, rate, folder, config):
    models = _models(folder, config)
    signal = soxr.resample(samples, rate, 44100)
    size, hop, context = 4096, 1024, 16
    stride = 512 - 2*context
    pad = context*hop + size//2
    padded = np.pad(signal, (pad, pad+size))
    frames = np.lib.stride_tricks.sliding_window_view(padded, size)[::hop]
    window = np.hanning(size+1)[:-1].astype(np.float32)
    output = np.zeros_like(padded)
    norm = np.zeros_like(padded)
    for start in range(0, len(frames)-2*context, stride):
        spectrum = np.fft.rfft(frames[start:start+512]*window)
        batch = np.zeros((2, 1, 512, 1024), dtype=np.float32)
        batch[:, 0, :len(spectrum)] = np.abs(spectrum[:, :1024])
        voice, backing = (np.square(m.run(None, {'x': batch})[0][:, 0, :len(spectrum)]).mean(axis=0)
                          for m in models)
        spectrum[:, :1024] *= voice/(voice + backing + 1e-10)
        spectrum[:, 1024:] = 0
        keep = spectrum[context:-context]
        for j, frame in enumerate(np.fft.irfft(keep)):
            offset = (start+context+j)*hop
            output[offset:offset+size] += frame*window
            norm[offset:offset+size] += window*window
    out = output[pad:pad+len(signal)] / np.maximum(norm[pad:pad+len(signal)], 1e-6)
    return soxr.resample(out, 44100, rate)[:len(samples)]


def flow_vocals(stream, output, folder):
    """One stereo flow clip, f32le at 24 kHz, in and out through private pipes."""
    limit = 18 * 24000 * 2 * 4
    raw = stream.read(limit + 1)
    if not 0 < len(raw) <= limit or len(raw) % 8:
        raise ValueError('invalid stereo clip')
    pcm = np.frombuffer(raw, dtype='<f4').reshape(-1, 2)
    if not np.isfinite(pcm).all():
        raise ValueError('invalid signal')
    config = ort.SessionOptions()
    config.intra_op_num_threads = 3
    config.inter_op_num_threads = 1
    config.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_EXTENDED
    models = _models(folder, config)
    signal = soxr.resample(pcm, 24000, 44100)
    size, hop, context = 4096, 1024, 16
    stride = 512 - 2 * context
    pad = context * hop + size // 2
    padded = np.pad(signal.T, ((0, 0), (pad, pad + size)))
    frames = np.lib.stride_tricks.sliding_window_view(padded, size, axis=1)[:, ::hop]
    window = np.hanning(size + 1)[:-1].astype(np.float32)
    voice = np.zeros_like(padded)
    norm = np.zeros(padded.shape[1], dtype=np.float32)
    for start in range(0, frames.shape[1] - 2 * context, stride):
        spectrum = np.fft.rfft(frames[:, start:start+512] * window)
        count = spectrum.shape[1]
        batch = np.zeros((2, 1, 512, 1024), dtype=np.float32)
        batch[:, 0, :count] = np.abs(spectrum[:, :, :1024])
        vocal, backing = (np.square(model.run(None, {'x': batch})[0][:, 0, :count]) for model in models)
        spectrum[:, :, :1024] *= vocal / (vocal + backing + 1e-10)
        spectrum[:, :, 1024:] = 0
        for j, frame in enumerate(np.fft.irfft(spectrum[:, context:-context]).transpose(1, 0, 2)):
            pos = (start + context + j) * hop
            voice[:, pos:pos+size] += frame * window
            norm[pos:pos+size] += window * window
    region = slice(pad, pad + len(signal))
    separated = voice[:, region] / np.maximum(norm[region], 1e-6)
    result = soxr.resample(separated.T, 44100, 24000)[:len(pcm)]
    if result.shape != pcm.shape or not np.isfinite(result).all():
        raise ValueError('incomplete stem')
    output.write(result.astype('<f4', copy=False).tobytes())
    output.flush()
