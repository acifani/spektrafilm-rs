"""Download the public RAW corpus and check it with spektrafilm and LibRaw."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from urllib.request import urlopen


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
CACHE = ROOT / "target" / "raw-corpus"
PATCH_SIZE = 256


def sha256(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def get_sample(sample, cache):
    path = cache / sample["file"]
    if path.is_file():
        if sha256(path) != sample["sha256"]:
            raise ValueError(f"{path}: cached file has the wrong SHA-256")
        return path
    with tempfile.TemporaryDirectory(dir=cache) as directory:
        temporary = Path(directory) / "download"
        with urlopen(sample["url"], timeout=60) as response, temporary.open("wb") as file:
            shutil.copyfileobj(response, file)
        if sha256(temporary) != sample["sha256"]:
            raise ValueError(f"{sample['url']}: download has the wrong SHA-256")
        temporary.replace(path)
    return path


def build_probe():
    command = [
        "cargo", "build", "--locked", "--release", "-p", "spektrafilm-photo",
        "--example", "raw_corpus_probe", "--message-format=json-render-diagnostics",
    ]
    output = subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True)
    for line in output.stdout.splitlines():
        message = json.loads(line)
        if message.get("target", {}).get("name") == "raw_corpus_probe" and message.get("executable"):
            return Path(message["executable"])
    raise RuntimeError("Cargo did not provide the RAW probe executable")


def run_probe(executable, path, threads, *args):
    env = dict(os.environ, RAYON_NUM_THREADS=str(threads))
    command = [executable, path, *map(str, args)]
    return subprocess.check_output(command, env=env, timeout=180)


def check_repeatability(executable, path, sample):
    runs = [
        (threads, run_probe(executable, path, threads).decode().split())
        for threads, count in [(1, 3), (4, 5)] for _ in range(count)
    ]
    width, height, orientation, baseline = runs[0][1]
    shapes = {tuple(result[:3]) for _, result in runs}
    if len(shapes) != 1 or any(
        result[3] != baseline for threads, result in runs if threads == 1
    ):
        raise ValueError(f"{path.name}: dimensions, orientation, or single-thread output changed")
    if any(result[3] != baseline for _, result in runs):
        if sample["sensor"] != "X-Trans":
            raise ValueError(f"{path.name}: output changed with multiple threads")
        print("  Expected failure: X-Trans output changed with multiple threads")
    else:
        print("  Output matched across three one-thread and five four-thread runs")
    print(f"  Decoded input: {width} x {height}, EXIF orientation {orientation}")
    if "orientation" in sample and int(orientation) != sample["orientation"]:
        raise ValueError(f"{path.name}: orientation differs from the published metadata")


def compare_demosaic(executable, path, numpy, rawpy):
    with rawpy.imread(str(path)) as raw:
        sizes = raw.sizes
        left = (sizes.width - PATCH_SIZE) // 2
        top = (sizes.height - PATCH_SIZE) // 2
        x = sizes.left_margin + left
        y = sizes.top_margin + top
        pixels = run_probe(executable, path, 1, x, y, PATCH_SIZE)
        pixels = numpy.frombuffer(pixels, dtype="<f4").reshape(PATCH_SIZE, PATCH_SIZE, 4)
        sensor = raw.raw_image[y:y + PATCH_SIZE, x:x + PATCH_SIZE]
        if not numpy.array_equal(sensor, pixels[..., 0]):
            raise ValueError(f"{path.name}: sensor samples disagree before demosaicing")
        rgb = raw.postprocess(
            output_color=rawpy.ColorSpace.raw,
            output_bps=16,
            gamma=(1, 1),
            user_wb=[1.0] * 4,
            user_flip=0,
            no_auto_bright=True,
            adjust_maximum_thr=0.0,
        )
        if rgb.shape != (sizes.height, sizes.width, 3):
            raise ValueError(f"{path.name}: LibRaw demosaic changed crop or channel count")
        reference = rgb[top:top + PATCH_SIZE, left:left + PATCH_SIZE, :] / 65535
    actual = pixels[..., 1:]
    if not numpy.isfinite(actual).all():
        raise ValueError(f"{path.name}: demosaic produced non-finite samples")
    print("  Sensor samples match. Camera RGB comparison uses the common sensor crop.")
    for name, ours, theirs in zip("RGB", actual.transpose(2, 0, 1), reference.transpose(2, 0, 1)):
        # Exclude clipped reference values. A per-channel fit separates gain
        # and black-level differences from the spatial interpolation error.
        valid = (theirs > 0) & (theirs < 1)
        if valid.sum() < PATCH_SIZE:
            raise ValueError(f"{path.name}: too few unclipped {name} samples to compare")
        ours, theirs = ours[valid], theirs[valid]
        model = numpy.column_stack((theirs, numpy.ones_like(theirs)))
        gain, offset = numpy.linalg.lstsq(model, ours, rcond=None)[0]
        error = numpy.mean(numpy.abs(ours - (gain * theirs + offset)))
        print(f"  {name}: gain {gain:.4g}, offset {offset:.4g}, mean residual {error:.4g}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=CACHE)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--download-only", action="store_true")
    modes.add_argument(
        "--corpus-only", action="store_true", help="skip the synthetic and desktop tests",
    )
    args = parser.parse_args()
    args.cache.mkdir(parents=True, exist_ok=True)
    samples = json.loads((HERE / "samples.json").read_text())
    paths = [get_sample(sample, args.cache) for sample in samples]
    if args.download_only:
        for path in paths:
            print(f"Verified {path}")
        return
    os.environ.setdefault("OMP_NUM_THREADS", "1")
    import numpy
    import rawpy

    if not args.corpus_only:
        for arguments in (
            ["-p", "spektrafilm-photo", "--test", "raw_demosaic", "--test", "raw_calibration"],
            ["-p", "spektrafilm-gui", "photo_loading_tests::raw_file_loads_upright"],
        ):
            subprocess.run(["cargo", "test", "--locked", *arguments], cwd=ROOT, check=True)
    print(f"Independent decoder: LibRaw {rawpy.libraw_version}", flush=True)
    executable = build_probe()
    failures = []
    for path, sample in zip(paths, samples):
        print(f"{sample['camera']} ({path.name})", flush=True)
        for check in (
            lambda: check_repeatability(executable, path, sample),
            lambda: compare_demosaic(executable, path, numpy, rawpy),
        ):
            try:
                check()
            except (ValueError, subprocess.SubprocessError, rawpy.LibRawError) as error:
                message = f"{path.name}: {error}"
                failures.append(message)
                print(f"  FAIL: {message}", flush=True)
    if failures:
        raise SystemExit(f"{len(failures)} RAW checks failed")


if __name__ == "__main__":
    main()
