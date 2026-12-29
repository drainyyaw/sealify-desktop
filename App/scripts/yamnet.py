"""Export the first six YAMNet blocks, folding BatchNorm into each convolution.

Source: https://storage.googleapis.com/audioset/yamnet.h5 (TensorFlow Authors,
Apache-2.0). Offline build tool only. Requires numpy and h5py.
"""
import hashlib
import sys
from pathlib import Path

import h5py
import numpy as np

source = Path(sys.argv[1])
if hashlib.sha256(source.read_bytes()).hexdigest() != '13c3308955bbfaef262f175ac9c40e47b134573a93984f009220dd7cc12a1744':
    raise ValueError('Unexpected YAMNet checkpoint')
target = Path(__file__).resolve().parents[1] / 'src-tauri/src/recommendation_audio/yamnet6.bin'
target.parent.mkdir(exist_ok=True)
with h5py.File(source, 'r') as model, target.open('wb') as out:
    for i in range(1, 7):
        for kind in (['conv'] if i == 1 else ['depthwise_conv', 'pointwise_conv']):
            name = f'layer{i}/{kind}'
            norm = model[f'{name}/bn/{name}/bn']
            scale = 1 / np.sqrt(norm['moving_variance:0'][()] + 1e-4)
            bias = norm['beta:0'][()] - norm['moving_mean:0'][()] * scale
            kernel = 'depthwise_kernel' if kind == 'depthwise_conv' else 'kernel'
            weights = model[f'{name}/{name}/{kernel}:0'][()]
            if kind == 'depthwise_conv':
                weights = weights[..., 0]
            for data in (bias, weights * scale):
                out.write(data.astype('<f4').tobytes())
print(target, target.stat().st_size)
