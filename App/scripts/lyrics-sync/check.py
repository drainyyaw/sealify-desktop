"""Exercise the packaged model on its public-domain speech example and unrelated words."""
import json
from pathlib import Path
import subprocess
import sys
import time
import wave
import numpy as np
import soxr
from align import BLANK, closing_note, compare_passes, infer, partial_timeline, repeated_body, symbols, vocal_alignment
from onsets import correction, lead_text
from onset_weights import WEIGHTS
from passages import fading_return, find_return
from phrase import features, predict
from phrase_weights import PHRASE
from activity import intervals, refine_onsets, voice_timeline

bundle, sample = map(Path, sys.argv[1:])
expected = ['Ничьих не требуя похвал', 'Счастлив уж я надеждой сладкой',
            'Что дева с трепетом любви', 'Посмотрит может быть украдкой',
            'На песни грешные мои', 'У лукоморья дуб зелёный']


with wave.open(str(sample)) as wav:
    assert (wav.getnchannels(), wav.getsampwidth(), wav.getframerate()) == (1, 2, 16000)
    audio = np.frombuffer(wav.readframes(wav.getnframes()), dtype='<i2').astype('float32')/32768


def check_flow_stems(rate):
    speech = soxr.resample(audio, 16000, rate)
    speech = speech / np.std(speech) * .06
    t = np.arange(len(speech)) / rate
    beat = .23*np.cos(2*np.pi*77*t)*np.exp(-7*(t % .5)) + .065*np.sin(2*np.pi*110*t)
    air = .012 * np.sin(2*np.pi*15000*t)
    mix = np.stack([speech + beat + air, speech + .86*beat - air], axis=1).astype('<f4')
    start = time.perf_counter()
    result = subprocess.run([bundle/'LyricsSync.exe', '--flow-mdx', str(rate)], input=mix.tobytes(),
                            stdout=subprocess.PIPE, check=True, timeout=120)
    voice = np.frombuffer(result.stdout, '<f4').reshape(mix.shape)
    assert np.isfinite(voice).all()
    backing = mix - voice
    assert np.max(np.abs(mix - (voice + backing))) < 2e-7
    assert np.dot(backing[:, 0] - backing[:, 1], air) / np.dot(air, air) > 1.6
    for v, backing in zip(voice.T, (mix-voice).T):
        assert np.dot(v, speech)/np.dot(speech, speech) > .65
        assert abs(np.dot(v, beat)/np.dot(beat, beat)) < .1
        assert np.dot(backing, beat)/np.dot(beat, beat) > .7
        assert abs(np.dot(backing, speech)/np.dot(speech, speech)) < .35
    print(f'Flow MDX {rate}: stereo voice, beat, 15 kHz and reconstruction OK in {time.perf_counter()-start:.2f}s', flush=True)


for rate in (44100, 48000):
    check_flow_stems(rate)


class FrameNumbers:
    """Check the four-frame subsampling, batch padding and overlap boundaries."""
    def run(self, _, data):
        frames = data['features'][:, 0, ::4, None]
        return [np.repeat(frames, BLANK+1, axis=2)]


for count in (18001, 19203, 35998, 36000):
    x = np.broadcast_to(np.arange(count, dtype=np.float32)[:, None], (count, 64))
    assert np.array_equal(infer(FrameNumbers(), x, (count+3)//4, 400)[:, 0], np.arange(0, count, 4))


def control(lines, weak, delay=0):
    """Synthetic CTC peaks, with two adjacent weak lines between clear vocals."""
    blank = np.full(BLANK+1, -20, dtype=np.float32)
    blank[BLANK] = 0
    frames = [blank]*delay
    for i, line in enumerate(lines):
        probability = .125 if i in weak else .95
        for code in symbols(line):
            peak = blank.copy()
            peak[code], peak[BLANK] = np.log(probability), np.log(1-probability)
            frames.extend([peak, blank])
    return np.stack(frames)


short = ['Новое утро', 'Улыбнись мне', 'Солнце над городом', 'Птицы у дома', 'Крики за окном',
         'Кто-то танцует', 'Слышу прибой', 'Сказочный лес', 'Море синее', 'Люди поют']
for repeats in (False, True):
    for weak in ([3, 4], [1, 2, 3, 4], list(range(10))):
        a = control(short, weak)
        assert compare_passes([a], short, repeats) is None
        assert compare_passes([a, control(short, weak, 5)], short, repeats) is None
        assert compare_passes([a, control(short, weak, 40)], short, repeats) is None
        agreed = compare_passes([a, control(short, weak, 1)], short, repeats)
        if len(weak) == 2:
            assert agreed and agreed['uncertain'] == weak and len(agreed['marks']) == len(short)
        else:
            assert agreed is None
print('Complete timeline and cross-pass confidence controls OK')

assert lead_text('Тихий город (эй)') == 'Тихий город'
assert lead_text('(Только ты)') == '(Только ты)'
assert lead_text('Первая фраза [бэки: угу]') == 'Первая фраза'
assert lead_text('У-у-у, белый свет') == 'У, белый свет'
assert lead_text('Ууууууу') == 'Ууууууу'
assert lead_text('Я, я, я, я') == 'Я, я, я, я'
assert np.all(np.abs(correction(np.eye(6), WEIGHTS)) <= 200)
song = control(short, [], 100)
music = np.zeros(len(song)*640, dtype=np.float32)
voice = music.copy()
voice[100*640:] = .1
silent_lead = vocal_alignment(music, ['Intro tag']+short, [song,song], voice, [], True, None)
assert silent_lead and silent_lead['skipped']==[0] and silent_lead['order']==list(range(len(short)))
assert vocal_alignment(music, ['Intro tag']+short, [song,song], voice, [(800,1600)], True, None) is None
assert vocal_alignment(music, ['Intro tag']+short, [song,song], voice, [], False, None) is None
assert vocal_alignment(music, short, [song,song], music, [], True, None) is None
assert vocal_alignment(music, short, [song,control(short,[],140)], voice, [], True, None) is None
loop = np.random.default_rng(1).normal(size=300*640).astype('f')
instrumental = np.full((600,BLANK+1),-20.,dtype='f')
instrumental[:,BLANK] = 0
trace = {'starts':np.arange(10)*1200,'ends':np.arange(1,11)*1200,'means':np.ones(10)}
assert find_return(np.tile(loop,2),[instrumental]*2,trace,short) is None
assert fading_return(np.tile(loop,2),[instrumental]*2,trace,short[:5]*2) is None
print('Vocal network, conflicting starts, blank stem, backing tags and instrumental loop OK')

calls = short[:3]+['Ай']+short[3:6]+['Уууууууу']+short[6:]
spoken = [s if i!=7 else 'У' for i,s in enumerate(calls)]
blank = np.full((12,BLANK+1),-20.,dtype='f')
blank[:,BLANK] = 0
clips = [np.concatenate([control([s],[]),blank]) for s in spoken]
audio_calls = np.concatenate(clips)
voice_calls = np.full(len(audio_calls)*640,.1,dtype='f')
times = np.cumsum([0]+[len(c)*40 for c in clips[:-1]])
for restore in (False, True):
    found = vocal_alignment(voice_calls,calls,[audio_calls]*2,voice_calls,[],restore,None)
    assert found and found['order']==list(range(len(calls))) and not found.get('estimated'), found
    assert all(i in found['uncertain'] and abs(found['marks'][i]-times[i])<200 for i in (3,7))
    assert not vocal_alignment(voice_calls,calls,[instrumental]*2,voice_calls,[],restore,None)
    silent = voice_calls.copy()
    silent[times[3]*16-3200:times[4]*16] = 0
    assert not vocal_alignment(voice_calls,calls,[audio_calls]*2,silent,[],restore,None)
    no_peak = audio_calls.copy()
    no_peak[times[7]//40:times[8]//40] = blank[0]
    assert not vocal_alignment(voice_calls,calls,[audio_calls,no_peak],voice_calls,[],restore,None)
words = [symbols(s) for s in short]
onsets = 4000+np.cumsum([0]+[len(p)*80 for p in words[:-1]])
stops = np.r_[onsets[1:],len(song)*40]
correct,wrong = [predict(features([song,song],seq,onsets,stops),PHRASE) for seq in (words,words[::-1])]
assert correct.mean()>.8 and correct.mean()>wrong.mean()+.3
sung_note = short+['Я пою про аутро']
assert not closing_note([control(sung_note,[])]*2,sung_note,[])
print('Short and sustained calls, conflicting phonemes, silent gaps and phrase ranking OK')

obscured = control(expected, [2], 75)
starts = [3000+80*sum(len(symbols(line)) for line in expected[:i]) for i in range(len(expected))]
duration = len(obscured)*40
partial = partial_timeline([obscured], expected, [(3000, duration)], duration)
assert partial and partial['estimated'] and partial['uncertain'] == [2], partial
assert partial['order'] == list(range(6))
assert all(partial['marks'][i] == starts[i] for i in [0, 1, 3, 4, 5])
assert partial_timeline([obscured], expected, [(3000, starts[2]), (starts[3], duration)], duration) is None
assert partial_timeline([obscured], expected, [], duration) is None
print('Partial timing: fixed independent matches, one estimated start, no guessed lyrics in silence OK')

preface = 'Это сообщение для слушателей о нашем следующем концерте и новых песнях'
syllables = control(['Ля ля ля или ля ля ля ля ля ля ля ля'], [])
pause = np.full((110, BLANK+1), -20, dtype=np.float32)
pause[:, BLANK] = 0
body = control(expected, [])
twice = np.concatenate([syllables, pause, body, pause, body, pause])
for restore in (False, True):
    result = compare_passes([twice], [preface]+expected, restore)
    assert result and result['skipped'] == [0]
    assert result['order'] == (list(range(6))+[None])*(2 if restore else 1)
    assert result['marks'][0] == (len(syllables)+len(pause))*40
    if restore:
        assert result['marks'][7] == (len(syllables)+2*len(pause)+len(body))*40
        assert result['uncertain'] == list(range(7, 13))
assert repeated_body(np.concatenate([control([preface], []), pause, body, pause, body]), [preface]+expected, True) is None
assert repeated_body(np.concatenate([syllables, pause, body, pause]), [preface]+expected, True) is None
print('Intro syllables, full repeated performance, opt-out and genuine first line OK')

assert not intervals(np.tile([.1, .99, .8, 0], 40), 5120)
intro = {'marks': [13500, 17000, 18000, 23000], 'order': [0, 1, None, 2]}
refine_onsets(intro, [(600, 1900), (13440, 17700), (23100, 24000)])
assert intro['marks'] == [13440, 17000, 18000, 23100]
assert voice_timeline(['One', 'Two'], [], 10000) is None
assert voice_timeline(['One', 'Two'], [(600, 800)], 10000) is None
assert voice_timeline(['One', 'Two'], [(2000, 4000), (10000, 12000)], 12000)['marks'] == [2000, 4500, 10000]


def run(lines, pcm=audio, *flags):
    payload = json.dumps(lines).encode()+b'\n'+pcm.astype('<f4').tobytes()
    result = subprocess.run([bundle/'LyricsSync.exe', '16000', *flags], input=payload,
                            stdout=subprocess.PIPE, check=True, timeout=45)
    return json.loads(result.stdout)


result = run(expected)
marks = result['marks']
assert not result['uncertain']
print('Russian speech line starts, ms:', marks)
assert len(marks) == len(expected) and all(abs(mark-ms) < 450 for mark, ms in
                                            zip(marks, [0, 1640, 3600, 5280, 7080, 9120]))
assert run(['За окном взошла луна', 'Задержись со мной до лета']*3) is None
assert run(expected, np.zeros_like(audio)) is None
print('Mismatched text declined')

voice = np.concatenate([np.zeros(17*16000), audio[:5280*16], np.zeros(6*16000), audio[5280*16:]])
t = np.arange(len(voice))/16000
backing = (np.sin(2*np.pi*68*t)*np.exp(-17*(t % .5)) + .2*np.sin(2*np.pi*330*t))*np.std(audio)
start = time.perf_counter()
long_intro = run(expected, voice+backing)
print('17 s intro, 6 s break: %.2f s' % (time.perf_counter()-start), long_intro, flush=True)
assert long_intro['order'] == [0, 1, 2, None, 3, 4, 5]
assert abs(long_intro['marks'][0]-17000) < 250 and abs(long_intro['marks'][4]-28280) < 350
assert 22000 <= long_intro['marks'][3] < 23500
assert not long_intro.get('estimated')
start = time.perf_counter()
approx = run(['One', 'Two', 'Three', 'Four', 'Five', 'Six'], voice+backing)
print('Voice-only estimate: %.2f s' % (time.perf_counter()-start), approx, flush=True)
assert approx['estimated'] and abs(approx['marks'][0]-17000) < 250
assert None in approx['order'] and len(approx['uncertain']) == 6
assert not any(23500 < mark < 28200 for mark in approx['marks'])
quick = run(expected, voice+backing, '--quick')
assert quick['estimated'] and quick['marks'][0] == approx['marks'][0]
assert len(quick['uncertain']) == len(expected) and None in quick['order']
assert run(expected, backing, '--quick') is None
assert run(['One', 'Two'], backing) is None
mixed_text = run([*expected[:2], 'Hey', *expected[3:]], voice+backing)
assert mixed_text and mixed_text['estimated'] and mixed_text['uncertain'] == [2], mixed_text
assert mixed_text['order'] == long_intro['order'] and abs(mixed_text['marks'][2]-20600) < 450
with wave.open(str(sample.with_name('intro.wav')), 'wb') as output:
    output.setparams((1, 2, 16000, 0, 'NONE', ''))
    output.writeframes(((voice+backing).clip(-1, .9999)*32768).astype('<i2').tobytes())

note = 'Это сообщение для слушателей о нашем следующем концерте и новых песнях'
for at in [0, 3, len(expected)]:
    extra = run(expected[:at]+[note]+expected[at:])
    assert extra and extra.get('skipped') == [at], (at, extra)
    assert extra['marks'] == marks and extra['order'] == list(range(6))
assert run([note]*3+expected) is None
assert run(expected[:2]+['Здесь напечатана совсем другая история про новый журнал и комментарии']+expected[3:]) is None
print('Unperformed introduction, interjection and closing note skipped; vocal starts unchanged')

repeat = np.tile(np.pad(audio, (0, 16000)), 2)
voice = np.pad(repeat, (32000, 0))
t = np.arange(len(voice))/16000
beat = (np.sin(2*np.pi*68*t)*np.exp(-17*(t % .5)) + .2*np.sin(2*np.pi*330*t))
mix = voice + beat * np.std(audio)
mixed = run(expected*2, mix)['marks']
print('Speech with a beat and two-second intro, ms:', mixed)
assert len(mixed) == 12 and all(abs(mark-(marks[i%6]+2000+12290*(i//6))) < 450
                               for i, mark in enumerate(mixed))
recovered = run(expected, mix)
assert recovered['order'] == list(range(6))*2 and recovered['marks'] == mixed
assert not recovered.get('skipped')
assert run(expected, mix, '--no-repeats')['order'].count(0) == 1

cuts = [0, 1640, 3600, 5280, 7080, 9120, 11290]
clips = {str(i): audio[a*16:b*16] for i, (a,b) in enumerate(zip(cuts,cuts[1:]), 1)}
cases = [('123456','123456'), ('1223456','123456'), ('12323456','123456'),
         ('12342356','123456'), ('12345623','123456'), ('123456123456','123456'),
         ('1234235623','123456'), ('12323456','12323456'), ('1232345623','12323456'),
         ('12323456','123456','fast'), ('123456','123456','tail'),
         ('123456','1256','reject'), ('123456','12323456','reject')]
for sung, written, *mode in cases:
    pieces = [clips[n] for n in sung]
    if 'fast' in mode:
        for i in (3, 4):
            v = pieces[i]
            pieces[i] = np.interp(np.arange(0,len(v),1.045), np.arange(len(v)), v)
    times = np.cumsum([0]+[len(p) for p in pieces[:-1]])/16
    pcm = np.concatenate(pieces)
    if 'tail' in mode:
        pcm = np.pad(pcm, (0, 8*16000))
    if 'tail' in mode or 'fast' in mode:
        pcm = pcm + beat[:len(pcm)] * np.std(audio)
    result = run([expected[int(n)-1] for n in written], pcm)
    if 'reject' in mode:
        assert result is None, (sung, written, result)
        continue
    assert result, (sung, written, mode)
    ids = result['order']
    assert ''.join(written[i] for i in ids if i is not None) == sung, (sung, ids)
    starts = [ms for i, ms in zip(ids, result['marks']) if i is not None]
    assert max(abs(times-starts)) < 450, (sung, times, starts)
    if 'tail' in mode:
        assert ids[-1] is None and result['marks'][-1] < 13000
    if sung == '12342356':
        with wave.open(str(sample.with_name('repeat.wav')), 'wb') as output:
            output.setparams((1, 2, 16000, 0, 'NONE', ''))
            output.writeframes((pcm*32768).astype('<i2').tobytes())
print('Repeat recovery: all', len(cases), 'arrangements, explicit repeats, beat-only tail and conflicts OK')
