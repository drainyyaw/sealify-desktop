import argparse
import json
from pathlib import Path

import numpy as np

from align import align
from onsets import adjust, lead_text, measurements


def example(path):
    with np.load(path, allow_pickle=False) as sample:
        lines = [lead_text(s) for s in sample['lines']]
        reference = sample['reference']
        db = sample['db']
        passes = sample['passes']
    if (reference.shape!=(len(lines),) or len(lines)<8 or not np.isfinite(reference).all() or
            np.any(np.diff(reference)<=0) or reference[0]<0 or reference[-1]>=len(db)*20 or
            db.ndim!=1 or not np.isfinite(db).all() or len(passes)<2):
        raise ValueError('Invalid training data')
    traces = []
    for logp in passes[:2]:
        trace = {}
        align(logp, lines, False, trace=trace)
        if not trace or trace['confidence']<.30:
            raise ValueError('Insufficient acoustic support')
        traces.append(trace)
    return traces[1], traces[0], db, reference


def train(songs):
    x = np.vstack([measurements(t,u,db) for t,u,db,_ in songs])
    y = np.concatenate([(ref-t['starts'])/200 for t,u,db,ref in songs])
    rng = np.random.default_rng(17)
    params = [rng.normal(0,.16,(x.shape[1],3)), np.zeros(3), rng.normal(0,.16,3), np.zeros(())]
    for _ in range(800):
        w,b,v,c = params
        h = np.tanh(x@w+b)
        pred = np.tanh(h@v+c)
        error = np.clip(pred-y,-.45,.45)*(1-pred*pred)/len(x)
        hidden = (error[:,None]*v)*(1-h*h)
        grads = [x.T@hidden, hidden.sum(0), h.T@error, error.sum()]
        for i,(p,g) in enumerate(zip(params,grads)):
            p -= .08*(g + (.012*p if i in (0,2) else 0))
    return [p.round(8).tolist() for p in params]


def main():
    parser = argparse.ArgumentParser(description='Fit a small residual timing network on locally supplied, time-aligned songs.\n\nPass one .npz per recording. Each contains two sets of CTC log probabilities\n(passes), a 20 ms vocal envelope (db), lyrics (lines) and LRC times in ms\n(reference). Only the final numeric parameters belong in the helper.\n')
    parser.add_argument('songs', nargs='+', type=Path)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    songs = [example(p) for p in args.songs]
    if len(songs)<2 or len({db.tobytes() for t,u,db,ref in songs})!=len(songs):
        parser.error('Supply distinct recordings')
    errors = []
    for i,(t,u,db,ref) in enumerate(songs):
        weights = train(songs[:i]+songs[i+1:])
        before = adjust(t,u,db,[np.zeros_like(p) for p in weights])
        after = adjust(t,u,db,weights)
        if after is None or before is None:
            raise ValueError('No vocal pickup')
        errors.append(np.abs(np.stack([before,after])-ref))
        print(args.songs[i].stem, 'held out, MAE before/after:', errors[-1].mean(1).round(1))
    diff = np.hstack(errors)
    print('Held-out rows:',diff.shape[1], 'MAE:', diff.mean(1).round(1),
          'median:', np.median(diff,axis=1), 'p90:', np.quantile(diff,.9,axis=1).round(1),
          'max:', diff.max(1), 'within 250ms:', (diff<=250).sum(1))
    if diff[1].mean()>=diff[0].mean():
        raise ValueError('No improvement on held-out songs')
    weights = train(songs)
    args.out.write_text('WEIGHTS = '+
                        json.dumps(weights)+'\n',encoding='utf8')


if __name__=='__main__':
    main()
