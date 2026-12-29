"""Acoustic features in the original clock. No song IDs or reference timestamps."""
import re

import numpy as np


def lead_text(line):
    lead = re.sub(r'\([^()\n]{1,32}\)|\[(?:бэки?|backing|ad[- ]?libs?)\s*:[^\]]{1,48}\]',
                  ' ', line, flags=re.I).strip()
    lead = lead if len(re.findall('[а-яё]', lead, re.I)) >= 8 else line
    return re.sub(r'(?<!\w)([аеёиоуыэюя])(?:[-–—]?\1){2,}(?!\w)(?=\W+[а-яё])',
                  r'\1', lead, flags=re.I)


def envelope(voice):
    frames = voice[:len(voice)//320*320].reshape(-1, 320)
    return 10*np.log10(np.mean(frames*frames, axis=1)+1e-10)


def measurements(trace, other, db):
    """Features for a bounded onset correction, independent of line identity."""
    starts = trace['starts']
    gap = np.clip((starts-np.r_[0,trace['ends'][:-1]])/400, 0, 1)
    delta = np.clip((other['starts']-starts)/320, -1, 1)
    windows = np.clip(starts[:,None]//20 + np.arange(-12, 8), 0, len(db)-1)
    levels = db[windows]
    rise = np.clip((levels[:,10:].mean(1)-levels[:,:10].mean(1))/14, -1, 1)
    pace = np.median((trace['ends']-starts)/trace['lengths'])
    tempo = np.full(len(starts), np.clip((pace-100)/40, -1, 1))
    return np.column_stack((gap, delta, trace['prefix'], trace['means'], rise, tempo))


def correction(features, weights):
    w, b, v, c = map(np.asarray, weights)
    return np.rint(200*np.tanh(np.tanh(features@w+b)@v+c)).astype(int)


def intro_start(db, before):
    right = before//20-12
    left = max(15, right-145)
    if right <= left:
        return None
    threshold = max(-48., float(np.percentile(db, 80))-25)
    for i in range(left, right):
        after = np.median(db[i:i+10])
        if after >= threshold and after-np.median(db[i-15:i]) >= 8 and db[i]>=threshold:
            return i*20
    return None


def adjust(trace, other, db, weights):
    starts = trace['starts'].copy()
    delta = correction(measurements(trace, other, db), weights)
    for i, mark in enumerate(starts):
        if i==0 and trace['means'][0]<.08 and other['means'][0]<.08:
            pickup = intro_start(db, int(starts[1]))
            if pickup is None:
                return None
            starts[0] = pickup
            continue
        candidate = max(0, int(mark+delta[i]))
        if (i==0 or candidate>=starts[i-1]+240) and (i+1==len(starts) or candidate<=starts[i+1]-240):
            starts[i] = candidate
    return starts
