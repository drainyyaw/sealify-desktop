"""Silero VAD: vocal intervals in the original, uninterrupted 16 kHz clock."""
import hashlib
import re

import numpy as np
import onnxruntime as ort

VAD_HASH = '7ed98ddbad84ccac4cd0aeb3099049280713df825c610a8ed34543318f1b2c49'
FRAME_MS = 32


def activity(samples, model):
    if not model.is_file():
        return []
    data = model.read_bytes()
    if hashlib.sha256(data).hexdigest() != VAD_HASH:
        raise ValueError('Silero model')
    config = ort.SessionOptions()
    config.intra_op_num_threads = config.inter_op_num_threads = 1
    session = ort.InferenceSession(data, config, providers=['CPUExecutionProvider'])
    count = (len(samples)+511)//512
    width, warm = min(count, 500), 32
    batch = (count+width-1)//width
    padded = np.pad(samples, (warm*512+64, batch*width*512-len(samples)))
    windows = np.lib.stride_tricks.sliding_window_view(padded, 576)[::512]
    offsets = np.arange(batch)*width
    scores = np.empty((batch, width), dtype=np.float32)
    state = np.zeros((2, batch, 128), dtype=np.float32)
    rate = np.array(16000, dtype=np.int64)
    for i in range(width+warm):
        out, state = session.run(None, {'input': windows[offsets+i], 'state': state, 'sr': rate})
        if i >= warm:
            scores[:, i-warm] = out[:, 0]
    return intervals(scores.ravel()[:count], len(samples)//16)


def intervals(scores, duration):
    spans = []
    start = None
    for i, score in enumerate(np.r_[scores, 0.]):
        if start is None and score >= .55:
            start = i
        elif start is not None and score < .30:
            if i-start >= 5:
                a, b = start*FRAME_MS, min(i*FRAME_MS, duration)
                if spans and a-spans[-1][1] <= 384:
                    a = spans.pop()[0]
                spans.append((a, b))
            start = None
    return spans


def estimate(lines, spans, left, right):
    """Distribute lines over detected voice only, excluding instrumental gaps."""
    clips = [(max(a, left), min(b, right)) for a, b in spans if min(b, right)-max(a, left) >= 240]
    total = sum(b-a for a, b in clips)
    if total < 240*len(lines):
        return None
    weights = [max(2, len(re.findall(r'[^\W_]', line)))**.7 for line in lines]
    unit = (total-240*len(lines))/sum(weights)
    marks = []
    elapsed = 0
    block = 0
    for weight in weights:
        a, b = clips[block]
        while round(elapsed) >= b-a:
            elapsed -= b-a
            block += 1
            a, b = clips[block]
        mark = a+round(elapsed)
        if block+1 < len(clips) and clips[block+1][0]-b >= 2400 and b-mark < 200:
            mark, b = clips[block+1]
        marks.append((mark, b))
        elapsed += 240+weight*unit
    marks[-1] = (marks[-1][0], clips[-1][1])
    return marks


def voice_timeline(lines, spans, duration, anchors=None):
    """Keep CTC matches fixed. Fill foreign/short rows only in real voice gaps."""
    events = []
    left, first = 0, 0
    for row, (start, end, review) in [*(anchors or {}).items(), (len(lines), (duration, duration, False))]:
        if row > first:
            extra = estimate(lines[first:row], spans, left, start)
            if not extra:
                return None
            events.extend((first+i, a, b, True) for i, (a, b) in enumerate(extra))
        if row < len(lines):
            events.append((row, start, end, review))
        left, first = end, row+1
    marks, order, uncertain = [], [], []
    for i, (row, start, end, review) in enumerate(events):
        if marks and start-marks[-1] < 200:
            return None
        if review:
            uncertain.append(len(marks))
        marks.append(start)
        order.append(row)
        following = events[i+1][1] if i+1 < len(events) else duration
        if following-end >= 2400:
            marks.append(end+500)
            order.append(None)
    return {'marks': marks, 'order': order, 'uncertain': uncertain, 'estimated': True}


def refine_onsets(result, spans):
    marks, order = result['marks'], result['order']
    for i, row in enumerate(order):
        if row is None or (i and order[i-1] is not None):
            continue
        for a, _ in spans:
            if abs(a-marks[i]) <= 200 and (not i or a >= marks[i-1]+240) and (
                    i+1 == len(marks) or a <= marks[i+1]-240):
                marks[i] = a
                break
