"""Offline Russian line alignment. Input is one JSON line followed by mono f32le."""
import hashlib
import json
import os
from pathlib import Path
import re
import sys

import kaldi_native_fbank as kaldi
import numpy as np
import onnxruntime as ort
import soxr
from vocals import isolate, MODELS
from activity import activity, refine_onsets, voice_timeline
from onsets import adjust, envelope, lead_text
from onset_weights import WEIGHTS
from passages import fading_return, find_return, refine_refrains
from phrase import features as phrase_features, predict
from phrase_weights import PHRASE

MODEL_HASH = 'f86ebfa0429ced91be6054fc344827e9c6c2572f3c318416cd974b06f66437ec'
RATE = 16000
BLANK = 33
STEP_MS = 40


def read_samples(stream, rate):
    if not 8000 <= rate <= 96000:
        raise ValueError('rate')
    resampler = soxr.ResampleStream(rate, RATE, 1, dtype='float32')
    chunks, frames = [], 0
    while block := stream.read(rate*4):
        samples = np.frombuffer(block, dtype='<f4')
        frames += len(samples)
        if frames > rate*360:
            raise ValueError('recording')
        chunks.append(resampler.resample_chunk(samples))
    if frames < rate:
        raise ValueError('recording')
    chunks.append(resampler.resample_chunk(np.empty(0, dtype='float32'), last=True))
    samples = np.concatenate(chunks)
    if not np.isfinite(samples).all():
        raise ValueError('samples')
    return samples


def emissions(samples, model, stem=None):
    with model.open('rb') as data:
        if hashlib.file_digest(data, 'sha256').hexdigest() != MODEL_HASH:
            raise ValueError('model')
    config = ort.SessionOptions()
    config.intra_op_num_threads = max(1, min(4, (os.cpu_count() or 4)//2))
    config.inter_op_num_threads = 1
    config.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_EXTENDED
    session = ort.InferenceSession(str(model), config, providers=['CPUExecutionProvider'])
    opts = kaldi.FbankOptions()
    frame = opts.frame_opts
    frame.dither = frame.preemph_coeff = 0
    frame.remove_dc_offset = frame.round_to_power_of_two = False
    frame.window_type = 'hann'
    opts.mel_opts.low_freq, opts.mel_opts.high_freq = 0, 8000
    opts.mel_opts.num_bins = 64
    def banks(pcm):
        features = kaldi.OnlineFbank(opts)
        features.accept_waveform(RATE, pcm)
        return np.stack([features.get_frame(i) for i in range(features.num_frames_ready)])

    x = banks(samples)
    if '--diagnostics' in sys.argv:
        print('Full recording: %.3f s' % (len(samples)/RATE), file=sys.stderr)
    total = (len(x)+3)//4
    regions = (total+599)//600
    width = (total+regions-1)//regions
    yield infer(session, x, total, width)
    if total > 500:
        yield infer(session, x, total, 400 if width != 400 else 500)
    if samples.any() and all((model.parent/name).is_file() for name in MODELS):
        voice = isolate(samples, RATE, model.parent, config)
        if len(voice) == len(samples) and np.isfinite(voice).all():
            if stem is not None and stem(voice):
                return
            if '--diagnostics' in sys.argv:
                print('Spleeter: isolated vocals, %.3f s' % (len(voice)/RATE), file=sys.stderr)
            yield infer(session, banks(voice), total, 400)
    if 600 < total <= 4500:
        yield infer(session, x, total, total)


def infer(session, x, total, width):
    regions = [(max(0, i-75), i, min(total, i+width)) for i in range(0, total, width)]
    blocks = [x[left*4:(end+75)*4] for left, _, end in regions]
    lengths = np.array([len(b) for b in blocks], dtype=np.int64)
    batch = np.zeros((len(blocks), 64, lengths.max()), dtype=np.float32)
    for i, block in enumerate(blocks):
        batch[i, :, :len(block)] = block.T
    probs = session.run(None, {'features': batch, 'feature_lengths': lengths})[0]
    timeline = np.concatenate([p[start-left:end-left] for p, (left, start, end) in zip(probs, regions)])
    if timeline.shape != (total, BLANK+1):
        raise ValueError('incomplete timeline')
    if '--diagnostics' in sys.argv:
        print('%d regions in one call, %d CTC frames, %d recognized letters' %
              (len(regions), len(timeline), len(letters(timeline)[0])), file=sys.stderr)
    return timeline


def symbols(text):
    return [ord(c)-ord('а')+1 for c in re.findall('[а-я]', text.lower().replace('ё', 'е'))]


def occurrences(transcript, target, tolerance=.20):
    """Approximate substring matches with free start, returning letter offsets.

    Pack (edit distance, start) so ties keep the earliest start. A prefix
    minimum handles insertions without allocating a rows × frames matrix.
    """
    stride = 16384
    positions = np.arange(len(transcript)+1, dtype=np.int64)
    columns = positions*stride
    cost = positions.copy()
    for letter in target:
        step = cost + stride
        step[1:] = np.minimum(step[1:], cost[:-1] + (transcript != letter)*stride)
        cost = np.minimum.accumulate(step-columns) + columns
    distances = cost//stride
    for end in np.flatnonzero((distances <= len(target)*tolerance) &
                              (distances <= np.r_[distances[1:], len(target)]) &
                              (distances < np.r_[len(target), distances[:-1]])):
        yield float(distances[end])/len(target), int(cost[end] % stride), int(end)


def letters(logp):
    greedy = logp.argmax(axis=1)
    frames = np.flatnonzero((greedy != 0) & (greedy != BLANK) &
                            np.r_[True, greedy[1:] != greedy[:-1]])
    return frames, greedy[frames]


def performance(logp, parts):
    """Find repeated lines independently of the forced path, including its free ends.

    None means insufficient evidence to change the ordinary alignment. An
    empty list means a *conflict*: don't stretch unrelated or missing words.
    """
    frames, transcript = letters(logp)
    keys = [tuple(p) for p in parts]
    candidates = []
    for key in dict.fromkeys(keys):
        if len(key) < 10:
            continue
        for error, start, end in occurrences(transcript, key):
            if frames[end-1]-frames[start] > max(100, len(key)*7):
                continue
            candidates.append((error, -len(key), start, end, key))
            if len(candidates) > 4000:
                return []
    busy = np.zeros(len(transcript), dtype=bool)
    hits = []
    for _, _, start, end, key in sorted(candidates):
        if busy[start:end].any():
            continue
        busy[start:end] = True
        hits.append((start, end, key))
    if not hits:
        return None
    hits.sort()
    order, prior = [], {}
    required = 0
    for start, end, key in hits:
        if required < len(keys) and keys[required] == key:
            prior[key] = required
            required += 1
        elif key not in prior:
            break
        order.append((prior[key], int(frames[start])))
    if required != len(keys):
        from collections import Counter
        counts = Counter(key for _, _, key in hits)
        if counts - Counter(keys) or (len(hits) >= 2 and busy.mean() > .90):
            return []
        return None
    if (len(order) > 200 or hits[0][0] > 10 or len(frames)-hits[-1][1] > 10 or
            any(b[0]-a[1] > 10 for a, b in zip(hits, hits[1:]))):
        return []
    return order if len(order) > len(keys) else None


def repeated_passage(logp, first, last, a, b, limit):
    """Look for a stable time offset supported by multiple distinct vocal lines.

    A reproduced vocal can be heard over a different mix. Compare distributions
    over the 32 letters at the original vocal peaks, allowing 80 ms of jitter.
    Silence, word separators and waveform amplitude never count as evidence.
    """
    probs = np.exp(logp[:, 1:BLANK])
    peaks = probs.max(axis=1) > .45
    padded = np.pad(probs[a:b], ((2, 2), (0, 0)))
    nearby = np.maximum.reduce([padded[k:k+b-a] for k in range(5)])
    votes = np.zeros((limit+1, b), dtype=np.float32)
    for row in range(limit+1):
        lo, hi = int(first[row]), int(last[row])
        active = np.flatnonzero(peaks[lo:hi])+lo
        if len(active) < 6 or hi-lo > b-a+4:
            continue
        codes = probs[active].argmax(axis=1)
        if len(np.unique(codes)) < 5:
            continue
        start, stop = max(1, a-lo-2), b-hi+3
        offsets = np.arange(start, stop)
        scores = votes[row, start:stop]
        for frame, code in zip(active,codes):
            idx = offsets+frame-a
            scores += np.where((idx>=0) & (idx<b-a), nearby[idx.clip(0, b-a-1),code], 0)
        scores /= len(active)
    strength = np.maximum(votes-.22, 0).sum(axis=0)
    shift = int(strength.argmax())
    scores = votes[:,shift]
    if '--diagnostics' in sys.argv:
        print('Vocal shift %d ms: %s' % (shift*STEP_MS, scores.round(2).tolist()), file=sys.stderr)
    solid = np.flatnonzero(scores >= .42)
    if len(solid)<2 or strength[shift]<.62:
        return []
    left, right = int(solid[0]), int(solid[-1])
    if scores[left:right+1].mean()<.35 or np.diff(solid).max()>4:
        return []
    while left>0 and scores[left-1]>.23:
        left-=1
    while right<limit and scores[right+1]>.23:
        right+=1
    return [(r,int(first[r])+shift) for r in range(left,right+1)]


def chorus_in_gap(logp, starts, ends, boundaries):
    """Match the recorded pronunciation when a loud backing obscures the words.

    Compare the actual letter sequences from two passages, not their beats.
    Only expand runs of consecutive rows in a long gap. The expanded path is
    independently checked against the written lyrics before it can be shown.
    """
    frames, transcript = letters(logp)
    first = starts[boundaries[:-1]]
    last = ends[boundaries[1:]-1]+1
    gaps = [(i, a, b) for i, (a, b) in enumerate(zip(last, [*first[1:], len(logp)]))
            if b-a >= 75 and np.searchsorted(frames,b)-np.searchsorted(frames,a) >= 18]
    if not gaps:
        return None
    insertions = {}
    for i, a, b in gaps:
        left, right = np.searchsorted(frames,[a,b])
        sequence = transcript[left:right]
        candidates = []
        for row in range(i+1):
            u, v = np.searchsorted(frames,[first[row],last[row]])
            if v-u < 8 or last[row]-first[row] < 12:
                continue
            for error, start, end in occurrences(sequence, transcript[u:v], .38):
                begin = int(frames[left+start])
                finish = int(frames[left+end-1])
                ratio = (finish-begin+1)/(last[row]-first[row])
                if .68 <= ratio <= 1.4:
                    candidates.append((error,start,end,row,begin))
        used = np.zeros(len(sequence),dtype=bool)
        picked = []
        for error, start, end, row, begin in sorted(candidates):
            if not used[start:end].any():
                picked.append((begin,row))
                used[start:end] = True
        picked.sort()
        if '--diagnostics' in sys.argv:
            print('Gap after row %d: %d phonetic symbols, matched %.2f, candidates %s' %
                  (i+1,len(sequence),used.mean(),[(t*STEP_MS,r+1) for t,r in picked]),file=sys.stderr)
        if (len(picked)>=2 and used.sum()>=24 and used.mean()>=.72 and
                all(y[1]==x[1]+1 for x,y in zip(picked,picked[1:]))):
            insertions[i] = [(r,t) for t,r in picked]
        else:
            block = repeated_passage(logp,first,last,a,b,i)
            if block:
                insertions[i] = block
    if not insertions:
        return None
    plan = []
    for i,t in enumerate(first):
        plan.append((i,int(t)))
        plan.extend(insertions.get(i,[]))
    return plan if len(plan)<=200 else None


def unperformed(logp, lines):
    """Find an extra written passage between independently recognized lyrics.

    Require strong anchors and almost no unaccounted vocal letters in the
    corresponding interval. Never remove a repeated phrase, a short ad-lib,
    or a line that could be heard elsewhere in the full recording.
    """
    if not 4 <= len(lines) <= 200:
        return []
    parts = [tuple(symbols(line)) for line in lines]
    if sum(map(len, parts)) > 6000 or min(map(len, parts)) < 3:
        return []
    _, transcript = letters(logp)
    if len(transcript) < 35:
        return []
    anchors = [list(occurrences(transcript, p, .27)) if len(p) >= 10 else [] for p in parts]
    if sum(bool(a) for a in anchors) < max(3, len(parts)*.55):
        return []
    missing = []
    for i, (part, line) in enumerate(zip(parts, lines)):
        if (anchors[i] or len(part) < 24 or len(line.split()) < 5 or parts.count(part) != 1
                or next(occurrences(transcript, part, .60), None) is not None):
            continue
        missing.append(i)
    if not missing:
        return []
    if len(missing) > min(3, len(lines)//4):
        return None
    for i in missing:
        if i-1 in missing:
            continue
        j = i+1
        while j in missing:
            j += 1
        left = [0] if i == 0 else [end for _, _, end in anchors[i-1]]
        right = [len(transcript)] if j == len(lines) else [start for _, start, _ in anchors[j]]
        if len(left) != 1 or len(right) != 1 or not 0 <= right[0]-left[0] <= 5:
            return None
    return missing


def synchronize(logp, lines, restore=True, evidence=None, gaps=()):
    if gaps:
        return align(logp, lines, False, evidence=evidence, gaps=gaps)
    skipped = unperformed(logp, lines)
    if skipped is None:
        return None
    if skipped:
        retained = [line for i, line in enumerate(lines) if i not in skipped]
        result = align(logp, retained, restore)
        if result:
            result['skipped'] = skipped
        return result
    return align(logp, lines, restore, evidence=evidence)


def align(logp, lines, restore=True, gap_plan=None, evidence=None, confirmed=None, gaps=(), trace=None):
    parts = [symbols(line) for line in lines]
    if not (2 <= len(parts) <= 200 and all(len(p) >= 3 for p in parts)):
        return None
    target = np.concatenate(parts)
    frames = len(logp)
    if not (len(target) <= min(frames, 5000) and 0 < frames <= 9100 and np.isfinite(logp).all()):
        return None
    plan = gap_plan or (performance(logp, parts) if restore else None)
    if plan == []:
        return None
    order = [i for i, _ in plan] if plan else list(range(len(parts)))
    if plan:
        if sum(len(parts[i]) for i in order) > min(frames, 5000):
            return None
        parts = [parts[i] for i in order]
        target = np.concatenate(parts)
    boundaries = np.cumsum([0] + [len(part) for part in parts])
    free = 2*boundaries[list(gaps)]
    states = np.full(len(target)*2+1, BLANK, dtype=np.int32)
    states[1::2] = target
    score = np.full(len(states), -np.inf, dtype=np.float32)
    score[0] = 0
    back = np.empty((frames, len(states)), dtype=np.uint8)
    paths = np.full((3, len(states)), -np.inf, dtype=np.float32)
    skip = np.zeros(len(states), dtype=bool)
    skip[3::2] = target[1:] != target[:-1]
    original = logp
    logp = logp.copy()
    logp[:, BLANK] = np.logaddexp(logp[:, BLANK], logp[:, 0])
    for t, row in enumerate(logp):
        paths[0] = score
        paths[1, 1:] = score[:-1]
        paths[2, 2:] = score[:-2]
        paths[2, ~skip] = -np.inf
        back[t] = paths.argmax(axis=0)
        score = paths.max(axis=0) + row[states]
        score[0] = 0
        score[-1] = paths[:, -1].max()
        if gaps:
            score[free] = paths[:2, free].max(axis=0)
    state = len(states)-2 + int(score[-1] > score[-2])
    if not np.isfinite(score[state]):
        return None
    starts = np.full(len(target), -1, dtype=np.int32)
    ends = starts.copy()
    for t in range(frames-1, -1, -1):
        if state % 2:
            starts[state//2] = t
            if ends[state//2] < 0:
                ends[state//2] = t
        state -= int(back[t, state])
    if (starts < 0).any():
        return None
    del back
    support = np.exp(logp[starts, target])
    if trace is not None:
        trace.update(starts=starts[boundaries[:-1]]*STEP_MS,
                     ends=(ends[boundaries[1:]-1]+1)*STEP_MS,
                     lengths=np.diff(boundaries),
                     means=np.array([s.mean() for s in np.split(support, boundaries[1:-1])]),
                     prefix=np.array([support[i:min(i+5,j)].max() for i,j in zip(boundaries,boundaries[1:])]),
                     confidence=float(support.mean()))
    if '--diagnostics' in sys.argv:
        print('Alignment: average letter probability %.3f' % support.mean(), file=sys.stderr)
        pos = 0
        for part in parts:
            span = support[pos:pos+len(part)]
            print('Line at %d ms: mean %.3f, first five max %.3f, matches %d/%d' % (
                starts[pos]*STEP_MS, span.mean(), span[:5].max(), (span > .5).sum(), len(part)), file=sys.stderr)
            pos += len(part)
    if evidence is not None and not plan and support.mean() >= .18:
        evidence.append((float(support.mean()), original, starts[boundaries[:-1]]))
    if support.mean() < .32:
        return None
    spans = np.split(support, boundaries[1:-1])
    means = [span.mean() for span in spans]
    marks, uncertain, rows = [], [], []
    seen = set()
    for i, span in enumerate(spans):
        pos = boundaries[i]
        if means[i] < .16:
            isolated = (0 < i < len(spans)-1 and min(means[i-1], means[i+1]) >= .32
                        and (span > .5).sum() >= 2)
            agreed = confirmed is not None and confirmed[i] <= 160 and means[i] >= .08
            if support.mean() < .35 or span[:5].max() < .1 or not (isolated or agreed):
                return None
        if plan and abs(int(starts[pos])-plan[i][1])*STEP_MS > 450:
            return None
        repeat = order[i] in seen
        seen.add(order[i])
        if repeat and not gap_plan and (means[i] < .45 or span[:5].max() < .25 or span[-5:].max() < .25):
            return None
        if (repeat or (confirmed is not None and confirmed[i] > 320)
                or span[:5].max() < .25 or span.mean() < .28 or (span > .5).sum() < 2
                or re.match(r'^[\W_]*[0-9A-Za-z]', lines[order[i]])):
            uncertain.append(len(marks))
        mark = int(starts[pos])*STEP_MS
        if marks and mark-marks[-1] < 240:
            return None
        marks.append(mark)
        rows.append(order[i])
        last = int(ends[boundaries[i+1]-1])+1
        following = int(starts[boundaries[i+1]]) if i+1 < len(parts) else frames
        if (following-last)*STEP_MS >= 2400:
            marks.append(last*STEP_MS+500)
            rows.append(None)
    if confirmed is not None:
        if (sum(m < .16 for m in means) > len(lines)//5 or
                sum(m >= .30 for m in means) < len(lines)/2 or
                sum(m >= .30 and d <= 320 for m, d in zip(means, confirmed)) < len(lines)*.40):
            return None
    elif (len(uncertain)-(len(order)-len(lines)))*2 > len(lines):
        return None
    if restore and not plan and confirmed is None:
        proposal = chorus_in_gap(original, starts, ends, boundaries)
        if proposal:
            expanded = align(original, lines, False, proposal)
            if expanded:
                return expanded
    if '--diagnostics' in sys.argv:
        print('Performance:', rows, 'review:', uncertain, file=sys.stderr)
    return {'marks': marks, 'order': rows, 'uncertain': uncertain,
            'ends': ((ends[boundaries[1:]-1]+1)*STEP_MS).tolist()}


def repeated_body(logp, lines, restore):
    """Check a recording with two performances and a possible written preface.

    Repetitions can make the best match for the opening line occur halfway
    through the recording. Verify each passage against the whole body before
    accepting either an omission or an extra performance.
    """
    if not 4 <= len(lines) <= 101:
        return None
    frames, transcript = letters(logp)
    if len(frames) < 60:
        return None
    parts = [symbols(line) for line in lines]
    if sum(map(len, parts)) > 5000:
        return None
    for skip in (0, 1):
        first = parts[skip]
        body = lines[skip:]
        if len(first) < 12 or len(body)*2 > 200 or len(set(body)) < 4:
            continue
        if skip and (len(parts[0]) < 24 or len(lines[0].split()) < 5 or
                     next(occurrences(transcript, parts[0], .60), None) is not None):
            continue
        hits = [a for _, a, _ in occurrences(transcript, first, .30)]
        if len(hits) < 2:
            continue
        start = hits[0]
        if skip and (len(set(transcript[:start])) > 5 or len(set(parts[0])) < 8):
            continue
        first_frame = int(frames[start])
        second = next((int(frames[a]) for a in hits if frames[a]-first_frame > 100), None)
        if second is None:
            continue
        before = align(logp[:second], body, False)
        if not before or abs(before['marks'][0]-first_frame*STEP_MS) > 450:
            continue
        vocal = [t for t, row in zip(before['marks'], before['order']) if row is not None]
        starts = np.asarray(vocal, dtype=np.int32)//STEP_MS
        ends = np.asarray(before['ends'], dtype=np.int32)//STEP_MS
        block = repeated_passage(logp, starts, ends, int(ends[-1]), len(logp), len(body)-1)
        if len(block) != len(body) or abs(block[0][1]-second)*STEP_MS > 450:
            continue
        plan = list(enumerate(starts)) + block
        full = align(logp, body, False, plan)
        if not full:
            continue
        result = full if restore else before
        if skip:
            result['skipped'] = [0]
        if '--diagnostics' in sys.argv:
            print('Repeated body:', len(body), 'rows; skipped:', skip, 'marks:', result['marks'], file=sys.stderr)
        return result
    return None


def compare_passes(passes, lines, restore, gaps=()):
    evidence = []
    for logp in passes:
        previous = len(evidence)
        result = synchronize(logp, lines, restore, evidence, gaps)
        if result:
            return result
        if not gaps:
            result = repeated_body(logp, lines, restore)
            if result:
                return result
        if len(evidence) > previous and previous:
            result = agreed_onsets(evidence, lines, restore, gaps)
            if result:
                return result
    return None


def agreed_onsets(evidence, lines, restore, gaps):
    if len(evidence) < 2 or len(lines) < 8:
        return None
    evidence = sorted(evidence, key=lambda entry: entry[0], reverse=True)
    score, best, starts = evidence[0]
    if score < .35:
        return None
    for _, _, other in evidence[1:]:
        delta_ms = np.abs(starts-other)*STEP_MS
        if (delta_ms <= 320).mean() >= .75:
            if '--diagnostics' in sys.argv:
                print('Onsets within 320 ms: %d/%d' % ((delta_ms <= 320).sum(), len(lines)), file=sys.stderr)
            result = align(best, lines, restore, confirmed=delta_ms, gaps=gaps)
            if result:
                return result
    return None


def partial_timeline(passes, lines, spans, duration):
    """Recover independent phrase matches when one global path was rejected.

    Only estimate missing starts inside detected vocal regions. Never infer
    repetitions or omit source rows on a partial match.
    """
    if len(lines) < 4 or not passes:
        return None
    parts = [tuple(symbols(line)) for line in lines]
    if sum(map(len, parts)) > 5000:
        return None
    candidates = {}
    for logp in passes:
        frames, transcript = letters(logp)
        if len(frames) < 24:
            continue
        if unperformed(logp, lines) != []:
            continue
        for i, part in enumerate(parts):
            if len(part) < 10:
                continue
            for error, a, b in occurrences(transcript, part, .43 if len(part) >= 18 else .30):
                start = int(frames[a])*STEP_MS
                end = min(duration, (int(frames[b-1])+1)*STEP_MS)
                if not 320 <= end-start <= max(4000, len(part)*230):
                    continue
                hit = (i, start, end)
                candidates[hit] = min(error, candidates.get(hit, 1.))
                if len(candidates) > 1500:
                    return None
    chain = []
    for (i, start, end), error in sorted(candidates.items()):
        if start < 240*i or duration-end < 240*(len(lines)-i-1):
            continue
        score, prior = max(((score, k) for k, (j, _, stop, _, score, _) in enumerate(chain)
                            if j < i and start >= stop+240*(i-j-1)), default=(0., -1))
        chain.append((i, start, end, error, score+(1-error)**2, prior))
    if not chain:
        return None
    best = max(range(len(chain)), key=lambda k: chain[k][4])
    hits = []
    while best >= 0:
        i, start, end, error, _, best = chain[best]
        hits.append((i, start, end, error))
    hits.reverse()
    if '--diagnostics' in sys.argv:
        print('Independent matches (row, start, end, error):',
              [(i+1, a, b, round(err, 2)) for i, a, b, err in hits], file=sys.stderr)
    if len(hits) < max(3, len(lines)*.20) or len(hits) == len(lines):
        return None
    if sum(error <= .32 for _, _, _, error in hits) < 2:
        return None
    anchors = {i: (a, b, error > .28) for i, a, b, error in hits}
    if any(i not in anchors and parts.count(part)>1 for i, part in enumerate(parts) if part):
        return None
    return voice_timeline(lines, spans, duration, anchors)


def corroborated(passes, lines, gaps=()):
    traces = []
    for p in passes[:2]:
        t = {}
        align(p, lines, False, gaps=gaps, trace=t)
        if not t or t['confidence']<.30 or np.any(np.diff(t['starts'])<240):
            return None
        traces.append(t)
    other, main = traces
    delta = abs(main['starts']-other['starts'])
    strong = (main['means']>=.28) & (delta<=320)
    if (main['confidence']<.35 or strong.mean()<.50 or (delta<=320).mean()<.75 or
            np.any(np.maximum(main['means'],other['means'])[1:]<.08)):
        return None
    return main, other


def call_mark(passes, db, part, left, end, right):
    a = (max(left+240,end-480,0)+STEP_MS-1)//STEP_MS
    b = min(end+1800,right-240)//STEP_MS
    if b<=a or a>=min(len(p) for p in passes[:2]):
        return None
    scores = np.exp(np.minimum(passes[0][a:b,part[0]],passes[1][a:b,part[0]]))
    for k in np.argsort(-scores):
        if scores[k]<.03:
            break
        at = int(a+k)*STEP_MS
        if at<end and scores[k]>=.15:
            continue
        q = at//20
        level = np.median(db[q-2:q+4])
        if level<-36:
            continue
        if scores[k]<.15 and (len(set(part))!=1 or level<-30):
            continue
        earliest = max((left+259)//20,q-8)
        threshold = max(-40.,float(level)-9)
        while q>earliest and db[q-1]>=threshold:
            q -= 1
        return q*20
    return None


def closing_note(passes, body, gaps):
    if not re.fullmatch(r'(?:[\w,–—-]+\s+){1,6}(?:аутро|outro|проигрыш|инструментал)[.!…)]*',
                        body[-1].strip(),re.I):
        return False
    part = symbols(body[-1])
    if len(part)<8 or body.count(body[-1])!=1:
        return False
    for p in passes[:2]:
        if next(occurrences(letters(p)[1],part,.45),None) is not None:
            return False
        t = {}
        align(p,body,False,gaps=gaps,trace=t)
        if not t or t['means'][-1]>=.28:
            return False
        x = phrase_features(passes,[part],t['starts'][-1:],t['ends'][-1:])
        if predict(x,PHRASE)[0]>=.35:
            return False
    return True


def vocal_alignment(samples, lines, passes, stem, spans, restore, strict):
    supported = [i for i,line in enumerate(lines) if len(symbols(line))>=3]
    if strict and strict.get('skipped'):
        return None
    if not supported or len(passes)<2:
        return None
    skip = supported[0]
    if skip and (not restore or skip>min(3,len(lines)//4)):
        return None
    body = [lead_text(line) for line in lines[skip:]]
    skipped = list(range(skip))
    calls = {}
    keep = []
    for i,line in enumerate(body):
        part = symbols(line)
        if len(part)<3 or (0<i<len(body)-1 and re.fullmatch(r'([аеёиоуыэюя])(?:[-–—]?\1){2,}[!.…]*',line,re.I)):
            if (not part or not keep or i==len(body)-1 or len(keep) in calls or
                    not re.fullmatch(r'[а-яё!?.…–—-]+',line,re.I)):
                return None
            calls[len(keep)] = (i,part)
        else:
            keep.append(i)
    if len(calls)>min(8,len(body)//4):
        return None
    anchors = [body[i] for i in keep]
    gaps = list(calls)
    if (restore and not strict and len(skipped)<min(3,len(lines)//4) and
            len(anchors)-1 not in calls and closing_note(passes,anchors,gaps)):
        skipped.append(len(lines)-1)
        anchors.pop()
        keep.pop()
    if strict and calls and [i for i in strict['order'] if i is not None]!=list(range(len(supported))):
        return None
    order = ([i for i in strict['order'] if i is not None] if strict and not calls else list(range(len(anchors))))
    if len(order)<8:
        return None
    performed = [anchors[i] for i in order]
    if not any(unperformed(p,performed)==[] for p in passes[:2]):
        return None
    pair = corroborated(passes,performed,gaps)
    if pair is None:
        return None
    main,other = pair
    duration = len(samples)//16
    db = envelope(stem)
    if len(db)<10 or np.percentile(db,90)<-55:
        return None
    if skip:
        before = int(main['starts'][0])-500
        if (before<800 or any(a<before for a,b in spans) or
                np.percentile(db[:before//20],95)>-48 or
                any(len(letters(p[:before//40])[0])>3 for p in passes[:2])):
            return None
    inserted = {i for i,row in enumerate(order) if row in order[:i]}
    proposal = None
    fading = False
    if restore and not inserted:
        proposal = find_return(samples,passes,main,anchors)
        if not proposal:
            proposal = fading_return(samples,passes,main,anchors)
            fading = bool(proposal)
    if proposal and calls and (proposal[0]<=max(calls) or any(i in calls for i in proposal[1])):
        proposal = None
    if proposal:
        j, ids, times = proposal
        expanded = order[:j]+ids+order[j:]
        candidate = corroborated(passes,[anchors[k] for k in expanded],gaps)
        if candidate:
            t = candidate[0]
            block = slice(j,j+len(ids))
            error = abs(t['starts'][block]-times)
            score = predict(phrase_features(passes,[symbols(anchors[k]) for k in ids],
                                            t['starts'][block],t['ends'][block]),PHRASE)
            if (np.median(error)<=240 and error.max()<=680 and t['means'][block].mean()>=.25
                    and np.min(t['means'][block])>=.09 and score.mean()>=(.68 if fading else .50)
                    and (not fading or (score>=.5).mean()>=.60)):
                main,other = candidate
                order = expanded
                inserted.update(range(j,j+len(ids)))
    parts = [symbols(anchors[k]) for k in order]
    scores = predict(phrase_features(passes,parts,main['starts'],main['ends']),PHRASE)
    if calls and (scores.mean()<.65 or (scores>=.5).mean()<.65):
        return None
    starts = adjust(main,other,db,WEIGHTS)
    if starts is None:
        return None
    review = set(np.flatnonzero((scores<.5) | (main['means']<.28) | (main['prefix']<.25) |
                                (abs(main['starts']-other['starts'])>240))) | inserted
    if main['means'][0]<.08 and len(symbols(body[0]))>22:
        return None
    if not inserted:
        refine_refrains(samples,anchors,starts,main['means'],review,passes,parts)
    if np.any(np.diff(starts)<240) or starts[-1]>=duration:
        return None
    events = []
    for i,(row,mark) in enumerate(zip(order,starts)):
        mark = int(mark)
        end = int(main['ends'][i])
        if mark>=end or db[mark//20:min(len(db),mark//20+24)].max(initial=-100)<-48:
            return None
        if i in calls:
            source,part = calls[i]
            onset = call_mark(passes,db,part,int(starts[i-1]),int(main['ends'][i-1]),mark)
            if onset is None:
                return None
            events.append((source,onset,min(mark,onset+400),True))
        events.append((keep[row],mark,end,i in review))
    if len(events)>200:
        return None
    marks, rows, uncertain = [], [], []
    for i,(row,mark,end,weak) in enumerate(events):
        following = events[i+1][1] if i+1<len(events) else duration
        if weak or re.match(r'^[\W_]*[0-9A-Za-z]',body[row]):
            uncertain.append(len(rows))
        rows.append(row)
        marks.append(mark)
        if following-end>=2400:
            rows.append(None)
            marks.append(end+500)
    if '--diagnostics' in sys.argv:
        print('Vocal timing: %d lines, %d recovered, %d for review' %
              (len(events),len(inserted),len(uncertain)),file=sys.stderr)
    result = {'marks':marks,'order':rows,'uncertain':uncertain}
    if skipped:
        result['skipped'] = skipped
    return result


def analyze(samples, lines, folder, restore, quick=False):
    if not 2 <= len(lines) <= 200 or not samples.any():
        return None
    duration = len(samples)//16
    spans = activity(samples, folder/'silero.onnx')
    if '--diagnostics' in sys.argv:
        print('Silero voice intervals (ms):', spans, file=sys.stderr)
    supported = [i for i, line in enumerate(lines) if len(symbols(line)) >= 3]
    if quick or len(supported) < 2:
        return voice_timeline(lines, spans, duration)
    mixed = len(supported) != len(lines)
    recorded, vocal_spans = [], []
    result = refined = None
    def on_stem(voice):
        nonlocal refined
        vocal_spans.extend(activity(voice,folder/'silero.onnx'))
        if len(recorded)>=2:
            refined = vocal_alignment(samples,lines,recorded,voice,spans+vocal_spans,restore,result)
        return bool(refined or result)

    stream = emissions(samples, folder/'model.int8.onnx',on_stem)
    def passes():
        for logp in stream:
            recorded.append(logp)
            yield logp
    gaps = [i for i in range(1, len(supported)) if supported[i] > supported[i-1]+1]
    result = compare_passes(passes(), [lines[i] for i in supported], restore and not mixed, gaps)
    if (result and duration>20100 and len(result['ends'])>=8 and not result.get('skipped') and
            all((folder/name).is_file() for name in MODELS)):
        for _ in passes():
            if len(recorded)>2:
                break
    if refined:
        return refined
    if sum(b-a for a,b in vocal_spans)>sum(b-a for a,b in spans):
        spans = vocal_spans
    if not result:
        result = partial_timeline(recorded, lines, spans, duration)
        if '--diagnostics' in sys.argv:
            print('Partial vocal timeline:', result, file=sys.stderr)
        return result
    ends = result.pop('ends')
    if mixed:
        if result.get('skipped'):
            return None
        anchors = {supported[row]: (result['marks'][i], ends[row], i in result['uncertain'])
                   for i, row in enumerate(result['order']) if row is not None}
        return voice_timeline(lines, spans, duration, anchors)
    refine_onsets(result, spans)
    return result


def main():
    folder = Path(sys.executable if getattr(sys, 'frozen', False) else __file__).parent
    if len(sys.argv) == 3 and sys.argv[1] == '--flow-mdx':
        from contextlib import redirect_stdout
        from mdx import flow_vocals
        # ONNX Runtime may print driver diagnostics during provider fallback.
        data = sys.stdout.buffer
        with redirect_stdout(sys.stderr):
            flow_vocals(sys.stdin.buffer, data, folder, int(sys.argv[2]))
        return
    if sys.argv[1:] == ['--flow-stems']:
        from vocals import flow_vocals
        flow_vocals(sys.stdin.buffer, sys.stdout.buffer, folder)
        return
    lines = json.loads(sys.stdin.buffer.readline(65536))
    samples = read_samples(sys.stdin.buffer, int(sys.argv[1]))
    result = analyze(samples, lines, folder, '--no-repeats' not in sys.argv, '--quick' in sys.argv)
    print(json.dumps(result))


if __name__ == '__main__':
    main()
