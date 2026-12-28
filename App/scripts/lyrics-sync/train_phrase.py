import argparse
import json
from pathlib import Path

import numpy as np

from align import symbols
from onsets import lead_text
from phrase import features, predict


def pairs(path):
    with np.load(path, allow_pickle=False) as sample:
        parts = [symbols(lead_text(line)) for line in sample['lines']]
        starts = sample['reference']
        passes = sample['passes'][:2]
    if (starts.shape!=(len(parts),) or len(parts)<8 or not all(parts) or
            np.any(np.diff(starts)<=0) or not np.isfinite(starts).all() or
            passes.ndim!=3 or passes.shape[0]!=2 or passes.shape[2]!=34 or
            not np.isfinite(passes).all() or starts[0]<0 or starts[-1]>=passes.shape[1]*40):
        raise ValueError('Invalid phrase training example')
    ends = np.minimum(np.r_[starts[1:],passes.shape[1]*40], starts+6000)
    negatives = []
    for i,p in enumerate(parts):
        choices = sorted((abs(len(q)-len(p)),abs(j-i),j) for j,q in enumerate(parts)
                         if q!=p and q[:6]!=p[:6] and q[-6:]!=p[-6:])
        if not choices:
            raise ValueError('No distinct phrases')
        negatives.append(parts[choices[0][-1]])
    return np.stack([features(passes,seq,starts,ends) for seq in (parts,negatives)])


def train(groups):
    x = np.concatenate(groups,axis=1).reshape(-1,5)
    y = np.repeat([1.,0.],len(x)//2)
    rng = np.random.default_rng(17)
    params = [rng.normal(0,.3,(5,4)),np.zeros(4),rng.normal(0,.3,4),np.zeros(())]
    for _ in range(1400):
        w,b,v,c = params
        h = np.tanh(x@w+b)
        error = (predict(x,params)-y)/len(x)
        hidden = (error[:,None]*v)*(1-h*h)
        grads = [x.T@hidden, hidden.sum(0), h.T@error, error.sum()]
        for i,(p,g) in enumerate(zip(params,grads)):
            p -= .18*(g+(.003*p if i in (0,2) else 0))
    return [p.round(8).tolist() for p in params]


def main():
    parser = argparse.ArgumentParser(description='Train the phrase verifier from the same independent LRC recordings as train.py.')
    parser.add_argument('songs',nargs='+',type=Path)
    parser.add_argument('--out',type=Path,required=True)
    args = parser.parse_args()
    songs = [pairs(p) for p in args.songs]
    if len(songs)<2 or len({x.tobytes() for x in songs})!=len(songs):
        parser.error('Supply distinct recordings')
    scores = []
    for i,x in enumerate(songs):
        pos,neg = predict(x,train(songs[:i]+songs[i+1:]))
        scores.append((pos,neg))
        print(args.songs[i].stem,'held out:',len(pos),'pairs, correct ranking:',int((pos>neg).sum()))
    pos,neg = np.hstack(scores)
    print(len(pos),'pairs, ranked correctly:',int((pos>neg).sum()),'accepted at .50:',
          int((pos>=.5).sum()),'true,',int((neg>=.5).sum()),'false')
    if (pos>neg).mean()<.8 or (pos>=.5).mean()-(neg>=.5).mean()<.4:
        raise ValueError('Insufficient held-out separation')
    args.out.write_text('PHRASE = '+json.dumps(train(songs))+'\n',encoding='utf8')


if __name__=='__main__':
    main()
