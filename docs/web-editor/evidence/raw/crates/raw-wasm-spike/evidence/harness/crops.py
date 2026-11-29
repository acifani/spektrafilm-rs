import sys, numpy as np, rawpy
from PIL import Image
raf, dump, w, h, out = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
ours = np.memmap(dump, np.float32, 'r', shape=(h, w, 3))
with rawpy.imread(raf) as r:
    print('libraw', rawpy.libraw_version, 'pattern', None if r.raw_pattern is None else r.raw_pattern.shape, 'sizes', r.sizes)
    ref = r.postprocess(gamma=(1, 1), no_auto_bright=True, use_camera_wb=True, output_bps=16,
                        user_flip=0, output_color=rawpy.ColorSpace.sRGB, highlight_mode=rawpy.HighlightMode.Clip)
print('ours', ours.shape, 'ref', ref.shape)
H, W = ref.shape[:2]
S = 256
gr = ref[..., 1]
def ours_g(y, x, s): return np.asarray(ours[y:y+s, x:x+s, 1], dtype=np.float32)
def norm(a):
    a = a - a.mean(); return a / (a.std() + 1e-9)
# Rank tiles on the LibRaw green channel so selection does not depend on our output.
tiles = []
for y in range(300, min(H, h) - 700, 384):
    for x in range(300, min(W, w) - 700, 384):
        t = gr[y:y+S, x:x+S].astype(np.float32) / 65535
        m = float(t.mean())
        if 0.03 < m < 0.6: tiles.append((float(t.std()) / m, y, x, m))
tiles.sort()
print('candidate tiles', len(tiles))
def srgb(a):
    a = np.clip(a, 0, 1); return np.where(a <= .0031308, a * 12.92, 1.055 * a ** (1/2.4) - .055)
def hf_chroma(a):
    # std of adjacent-pixel steps in log R/G and log B/G; invariant to per-channel gain.
    a = np.maximum(a, 1e-4); l = np.log(a)
    return [float((np.diff(l[..., k] - l[..., 1], axis=1)).std()) for k in (0, 2)]
def zero_pct(a): return [round(float((a[..., k] <= 0).mean() * 100), 2) for k in range(3)]
for name, (cv, y, x, m) in (('flat', tiles[len(tiles)//50]), ('detail', tiles[-max(1, len(tiles)//50)])):
    rg = norm(ref[y:y+S, x:x+S, 1].astype(np.float32)); best = (-9, 0, 0)
    for dy in range(-24, 25):
        for dx in range(-24, 25):
            c = float((norm(ours_g(y+dy, x+dx, S)) * rg).mean())
            if c > best[0]: best = (c, dy, dx)
    print('  correlation search found', best)
    # Exact offset from sensor margins: libraw (0,6); rawler crop origin (12,21).
    dy, dx = -15, -12
    c = float((norm(ours_g(y+dy, x+dx, S)) * rg).mean())
    a = np.array(ours[y+dy:y+dy+S, x+dx:x+dx+S], dtype=np.float32)
    b = ref[y:y+S, x:x+S].astype(np.float32) / 65535
    print(name, 'ref_xy', (x, y), 'mean', round(m, 4), 'relstd', round(cv, 4), 'offset', (dx, dy), 'green_corr', round(c, 4))
    print('  chroma_hf_std [R/G,B/G] rawler', hf_chroma(a), 'libraw', hf_chroma(b))
    print('  zero_pct rawler', zero_pct(a), 'libraw', zero_pct(b), 'mean_rgb rawler', a.mean((0,1)).tolist(), 'libraw', b.mean((0,1)).tolist())
    # One exposure gain per image (green mean matched); colour differences are left alone.
    a2 = a * (b[..., 1].mean() / max(a[..., 1].mean(), 1e-9))
    for tag, im in (('rawler', a2), ('libraw', b)):
        Image.fromarray((srgb(im) * 255 + .5).astype(np.uint8)).resize((768, 768), Image.NEAREST).save(f'{out}/xt5_{name}_{tag}.png')
