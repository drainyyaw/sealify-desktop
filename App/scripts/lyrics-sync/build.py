"""Build the optional offline aligner next to the Windows player, in a build venv."""
import hashlib
from importlib import metadata
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import urllib.request
import zipfile
from mdx import MODELS as MDX_MODELS

root = Path(__file__).resolve().parents[3]
cache = root/'.tools'
target = Path(sys.argv[1]).resolve() if len(sys.argv)>1 else root/'target'
work = target/'lyrics-sync-build'
release = target/'release'
name = 'sherpa-onnx-nemo-ctc-giga-am-v3-russian-2025-12-16'
archive = cache/'giga-am-v3-ctc-20251216.tar.bz2'
digest = 'e1291d704460cab4a01716081170c86c12f6b15338a1534f71cc5956922adb52'
cache.mkdir(exist_ok=True)
work.mkdir(parents=True, exist_ok=True)
if not archive.exists():
    url = f'https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/{name}.tar.bz2'
    urllib.request.urlretrieve(url, archive)
with archive.open('rb') as data:
    if hashlib.file_digest(data, 'sha256').hexdigest() != digest:
        raise ValueError(f'Check the GigaAM download: {archive}')

separator = cache/'sherpa-onnx-spleeter-2stems-fp16.tar.bz2'
if not separator.exists():
    url = f'https://github.com/k2-fsa/sherpa-onnx/releases/download/source-separation-models/{separator.name}'
    urllib.request.urlretrieve(url, separator)
with separator.open('rb') as data:
    if hashlib.file_digest(data, 'sha256').hexdigest() != 'd54561979bd2e08a51e7dbd99ac36bb47564e089eefd403636dbca93e811bba2':
        raise ValueError(f'Check the Spleeter download: {separator}')

vad = cache/'silero_vad-6.2.0-py3-none-any.whl'
if not vad.exists():
    url = 'https://files.pythonhosted.org/packages/9e/76/12cbd574562511a8914731436b6c584112186bb6bf149e9f952af4940146/'
    urllib.request.urlretrieve(url+vad.name, vad)
if hashlib.sha256(vad.read_bytes()).hexdigest() != '8a31f1e58e73cdc20820d842f757e678e0ae1b0ee1cb7b8aa50f20f8fd7f7638':
    raise ValueError(f'Check the Silero download: {vad}')

subprocess.run([sys.executable, '-m', 'PyInstaller', '--noconfirm', '--onedir', '--noupx',
                '--name', 'LyricsSync', '--specpath', work, '--workpath', work/'build', '--distpath', work/'dist',
                '--collect-binaries', 'kaldi_native_fbank', '--collect-binaries', 'onnxruntime',
                Path(__file__).with_name('align.py')], check=True)
bundle = work/'dist'/'LyricsSync'
licenses = bundle/'Licenses'
licenses.mkdir(exist_ok=True)
with zipfile.ZipFile(vad) as wheel:
    (bundle/'silero.onnx').write_bytes(wheel.read('silero_vad/data/silero_vad_16k_op15.onnx'))
    (licenses/'Silero.txt').write_bytes(wheel.read('silero_vad-6.2.0.dist-info/licenses/LICENSE'))
with tarfile.open(separator, 'r|bz2') as t:
    for member in t:
        if member.isfile() and member.name in ('sherpa-onnx-spleeter-2stems-fp16/vocals.fp16.onnx',
                                               'sherpa-onnx-spleeter-2stems-fp16/accompaniment.fp16.onnx'):
            with t.extractfile(member) as source, (bundle/Path(member.name).name).open('wb') as out:
                shutil.copyfileobj(source, out)
shutil.copyfile(Path(__file__).with_name('Spleeter.txt'), licenses/'Spleeter.txt')
for filename, (expected, *_) in MDX_MODELS.items():
    weights = cache/filename.replace('.onnx', '.original.onnx')
    if not weights.exists():
        url = 'https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/' + filename
        temp = weights.with_suffix('.part')
        urllib.request.urlretrieve(url, temp)
        with temp.open('rb') as data:
            if hashlib.file_digest(data, 'sha256').hexdigest() != expected:
                raise ValueError(f'Check the MDX download: {filename}')
        temp.replace(weights)
    with weights.open('rb') as data:
        if hashlib.file_digest(data, 'sha256').hexdigest() != expected:
            raise ValueError(f'Invalid MDX weights: {weights}')
    shutil.copyfile(weights, bundle/filename)
shutil.copyfile(Path(__file__).with_name('MDX.txt'), licenses/'MDX.txt')
with tarfile.open(archive, 'r|bz2') as t:
    for member in t:
        dest = {name+'/model.int8.onnx':bundle/'model.int8.onnx', name+'/LICENSE':licenses/'GigaAM.txt',
                name+'/test_wavs/example.wav':work/'example.wav'}.get(member.name)
        if dest and member.isfile():
            with t.extractfile(member) as source, dest.open('wb') as out:
                shutil.copyfileobj(source, out)
for package in metadata.distributions():
    for entry in package.files or ():
        if entry.name.lower().startswith(('license', 'notice', 'thirdpartynotices', 'copying')):
            path = Path(package.locate_file(entry))
            if path.is_file() and path.suffix.lower() in ('', '.txt', '.md', '.rst'):
                shutil.copyfile(path, licenses/(package.name+'-'+entry.name))
shutil.copyfile(Path(sys.base_prefix)/'LICENSE.txt', licenses/'Python.txt')
subprocess.run([sys.executable, Path(__file__).with_name('check.py'), bundle, work/'example.wav'], check=True)
shutil.copytree(bundle, release/'LyricsSync', dirs_exist_ok=True)
print(f'Ready: {release / "LyricsSync"}')
