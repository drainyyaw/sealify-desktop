"""Score the words inside one proposed interval, independent of the forced path."""
import numpy as np


def features(passes, parts, starts, ends):
    rows = []
    for part, a, b in zip(parts, starts, ends):
        scores = []
        for logp in passes[:2]:
            region = logp[max(0,int(a)//40-2):int(b)//40+3]
            if not len(region) or not part:
                scores.append(np.zeros(5))
                continue
            posterior = np.exp(region[:,1:33])
            peaks = posterior.max(1)
            mass = peaks.sum()
            alphabet = np.asarray(part)-1
            membership = posterior[:,np.unique(alphabet)].max(1)
            best = np.zeros(len(peaks)+1)
            for k, code in enumerate(alphabet):
                best[1:] = np.maximum.accumulate(np.maximum(best[1:],best[:-1]+posterior[:,code]))
                if k==min(4,len(part)-1):
                    prefix = best[min(len(peaks),26)]/(k+1)
            scores.append([best[-1]/len(part), best[-1]/max(1.,mass), prefix,
                           posterior.max(0)[alphabet].mean(), (membership>.45).sum()/max(1.,mass)])
        rows.append(np.mean(scores,axis=0))
    return np.asarray(rows)


def predict(x, weights):
    w,b,v,c = map(np.asarray, weights)
    return 1/(1+np.exp(-(np.tanh(x@w+b)@v+c)))
