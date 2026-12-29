"""Check for a returning vocal under a tempo change or a different mix."""
import numpy as np
from phrase import features as phrase_features, predict
from phrase_weights import PHRASE


def bands(samples):
    frames = samples[:len(samples)//640*640].reshape(-1,640)
    spec = np.abs(np.fft.rfft(frames*np.hanning(640).astype('f'), axis=1))[:,4:244]
    data = np.log(.001+spec.reshape(len(frames),40,6).mean(-1))
    data -= data.mean(1,keepdims=True)
    data -= data.mean(0)
    return data/(np.linalg.norm(data,axis=1,keepdims=True)+.01)


def match_window(features, start, length, offsets, rates):
    if not len(offsets) or length<6 or start+length>len(features):
        return None
    x = np.arange(length)
    best = None
    for speed in rates:
        relative = np.rint(x*speed).astype(int)
        valid = offsets[(offsets>=0) & (offsets+relative[-1]<len(features))]
        if not len(valid):
            continue
        y = valid[:,None]+relative
        scores = (features[y]*features[start+x]).sum(2).mean(1)
        k = int(scores.argmax())
        if best is None or scores[k]>best[0]:
            best = (float(scores[k]), speed, y[k])
    return best


def trace_block(features, greedy, starts, ends, first, insert, prediction, speed):
    block, votes, count, distinct = [], 0, 0, set()
    for i in range(first, min(first+24,insert)):
        lo, hi = int(starts[i]), int(ends[i])
        if hi-lo>160 or hi>prediction:
            break
        best = match_window(features,lo,hi-lo,np.arange(prediction-5,prediction+6),
                            (rate for rate in (speed-.04,speed,speed+.04) if .87<=rate<=1.13))
        if not best or best[0]<.16:
            break
        strength,rate,y = best
        local, total = 0, 0
        for labels in greedy:
            codes = labels[lo:hi]
            peaks = (codes>0) & (codes<33)
            distinct.update(codes[peaks])
            nearby = labels[(y[peaks,None]+np.arange(-2,3)).clip(0,len(labels)-1)]
            total += int(peaks.sum())
            local += int(np.any(nearby==codes[peaks,None],axis=1).sum())
        if total<4 or local<2 or local/total<.16:
            break
        block.append((i,int(y[0]),strength))
        votes += local
        count += total
        if i+1<len(starts):
            prediction = int(y[0])+int((starts[i+1]-lo)*rate)
    if (len(block)<3 or len(distinct)<8 or votes<24 or votes/count<.30 or
            np.mean([s for _,_,s in block])<.23):
        return None
    return block


def find_return(samples, passes, trace, lines):
    """Propose at most one missing passage. The caller rechecks the full text."""
    starts, ends = trace['starts']//40, trace['ends']//40
    greedy = [p.argmax(1) for p in passes[:2]]
    targets = [j for j in range(3,len(lines)) if ends[j]-starts[j]>=145 and starts[j]-ends[j-1]>=15]
    if len(greedy[0])-ends[-1]>=120:
        targets.append(len(lines))
    features = None
    for j in targets[-4:]:
        at = int(ends[j-1])
        if np.count_nonzero((greedy[0][at:at+200]>0)&(greedy[0][at:at+200]<33))<24:
            continue
        if features is None:
            features = bands(samples)
        candidates = []
        for i in range(min(j-2,64)):
            if starts[i]+75>=at or trace['means'][i]<.16:
                continue
            hit = match_window(features, int(starts[i]),75,np.arange(at-3,at+48), (1.,.96,1.04,.92,1.08))
            if hit and hit[0]>=.27:
                candidates.append((hit[0],i,int(hit[2][0]),hit[1]))
        for _,i,start,speed in sorted(candidates,reverse=True)[:3]:
            block = trace_block(features,greedy,starts,ends,i,j,start,speed)
            if not block or len(block)+len(lines)>200:
                continue
            ids = [row for row,_,_ in block]
            if len({lines[k] for k in ids})<3 or lines[j:j+len(ids)]==[lines[k] for k in ids]:
                continue
            return j, ids, np.array([time*40 for _,time,_ in block])
    return None


def fading_return(samples, passes, trace, lines):
    """A fading repeat may preserve the phrase rhythm but lose individual peaks."""
    starts, ends = trace['starts']//40, trace['ends']//40
    at = int(ends[-1])
    remaining = len(samples)//640-at
    if remaining<120:
        return None
    spectrum = None
    for size in range(min(24,len(lines)//2,200-len(lines)),3,-1):
        start = int(starts[-size])
        length = at-start
        if not .70*remaining<=length<=remaining+5 or len(set(lines[-size:]))<3:
            continue
        if not any(lines[i:i+size]==lines[-size:] for i in range(len(lines)-2*size+1)):
            continue
        if spectrum is None:
            spectrum = bands(samples)
        hit = match_window(spectrum,start,length,np.arange(at-4,at+21),[1.])
        if not hit or hit[0]<.16:
            continue
        for p in passes[:2]:
            codes = p.argmax(1)
            src = codes[start:at]
            peaks = np.flatnonzero((src>0)&(src<33))
            if len(peaks)<40 or len(set(src[peaks]))<10:
                break
            near = codes[(hit[2][peaks,None]+np.arange(-2,3)).clip(0,len(codes)-1)]
            votes = np.any(near==src[peaks,None],axis=1)
            if votes.mean()<.28 or min(x.sum() for x in np.array_split(votes,2))<6:
                break
        else:
            return len(lines), list(range(len(lines)-size,len(lines))), (starts[-size:]+hit[2][0]-start)*40
    return None


def refine_refrains(samples, lines, starts, confidence, review, passes=None, parts=None):
    features = None
    for j in range(3,len(lines)-2):
        if confidence[j]>.4:
            continue
        for i in range(j-2):
            if lines[i:i+3]!=lines[j:j+3] or len(set(lines[i:i+3]))<2:
                continue
            offsets = starts[j+1:j+3]-starts[i+1:i+3]
            if abs(int(offsets[0]-offsets[1]))>180:
                continue
            target = int(round((starts[i]+offsets.mean())/40))
            shift = target*40-starts[j]
            stretched = 1400<shift<=9000 and passes is not None and parts is not None
            if stretched:
                if (j+3>=len(lines) or lines[i+3]!=lines[j+3] or confidence[i]<.28 or
                        abs(starts[j+3]-starts[i+3]-offsets.mean())>240):
                    continue
            elif confidence[i]<.48 or not 400<=abs(shift)<=1400:
                continue
            if features is None:
                features = bands(samples)
            match = match_window(features,int(starts[i]//40),75,np.arange(target-4,target+5),[1.])
            if not match or match[0]<(.35 if stretched else .20):
                continue
            candidate = int(match[2][0])*40+int(starts[i]%40)
            if stretched:
                x = phrase_features(passes,[parts[j]]*2,[starts[j],candidate],[starts[j+1]]*2)
                old,new = predict(x,PHRASE)
                if new<.80 or new-old<.08:
                    continue
            if starts[j-1]+240<=candidate<=starts[j+1]-240:
                starts[j] = candidate
                review.add(j)
                break
