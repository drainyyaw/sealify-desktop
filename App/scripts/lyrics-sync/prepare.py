"""Prepare one reviewed audio/LRC pair locally for train.py and train_phrase.py."""
import argparse
from pathlib import Path
import re

import numpy as np
import soundfile as sf
import soxr

from align import RATE, emissions, symbols
from onsets import envelope


def labels(text, duration):
    lines, starts = [], []
    for row in text.splitlines():
        row = row.strip()
        if not row or re.fullmatch(r'\[(?:ti|ar|al|by|length|re|ve):[^]]*\]',row,re.I):
            continue
        match = re.fullmatch(r'\[(\d+):([0-5]\d)(?:[.:](\d{1,3}))?\](.*)',row)
        if not match or '[' in match[4] or '<' in match[4]:
            raise ValueError('Expected one timestamp per sung line, with no offset or word tags')
        line = match[4].strip()
        if not line:
            continue
        at = (int(match[1])*60+int(match[2]))*1000+int((match[3] or '').ljust(3,'0'))
        if at>=duration or (starts and at<=starts[-1]) or len(symbols(line))<3:
            raise ValueError('Check LRC timing, language and ordering')
        starts.append(at)
        lines.append(line)
    if not 8<=len(lines)<=200 or sum(len(symbols(s)) for s in lines)>5000:
        raise ValueError('Expected 8–200 aligned lines, up to 5000 letters')
    return lines,np.array(starts,dtype=np.int64)


def prepare(audio, lrc, models, out):
    if out.suffix.lower()!='.npz' or out.exists():
        raise ValueError('Choose a new .npz path')
    with sf.SoundFile(audio) as f:
        if not (8000<=f.samplerate<=96000 and 1<=f.channels<=2 and 21<=len(f)/f.samplerate<=360):
            raise ValueError('Use a 21–360 s mono/stereo recording')
        pcm = f.read(dtype='float32',always_2d=True).mean(axis=1)
        samples = soxr.resample(pcm,f.samplerate,RATE)
    if not np.isfinite(samples).all() or not samples.any():
        raise ValueError('Invalid audio')
    lines,reference = labels(lrc.read_text(encoding='utf-8-sig'),len(samples)//16)
    db = None
    def on_voice(voice):
        nonlocal db
        db = envelope(voice)
        return True
    passes = list(emissions(samples,models/'model.int8.onnx',on_voice))
    if db is None or len(passes)!=2 or np.percentile(db,90)<-55:
        raise ValueError('Need both CTC contexts and an audible vocal stem')
    with out.open('xb') as stream:
        np.savez_compressed(stream,lines=lines,reference=reference,db=db,passes=passes)
    print(out.name, len(lines), 'lines')


if __name__=='__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('audio','lrc','models','out'):
        parser.add_argument(name,type=Path)
    args = parser.parse_args()
    prepare(args.audio,args.lrc,args.models,args.out)
