#!/usr/bin/env python3
"""Compares the user guide's images just made again with the former ones (docs/guide.md#images):
a run of guide-shots.sh changes more images than the change at hand does (a pointer's hover, a
few pixels of an edge), and only those it changes are kept.

    guide-shots-diff.py [--base <rev>] [--min <percent>] [name…]

    --base <rev>      what the images are compared with (default HEAD)
    --min <percent>   the share of pixels changed from which an image is worth a look (default 0.05)
    name…             only the images whose path holds one of these

Lists the images changed, the most changed first (the share of pixels that differ, the largest
difference from 0 to 255, the box holding them), and writes those worth a look to
target/guide-shots-diff/, the former on the left, the new on the right. It changes no image.
Needs Pillow (`python3 -m pip install pillow`).
"""
import argparse
import io
import pathlib
import shutil
import subprocess
import sys

try:
    from PIL import Image, ImageChops
except ImportError:
    sys.exit("guide-shots-diff: Pillow is missing: python3 -m pip install pillow")

# A difference of a channel up to this is not seen.
UNSEEN = 3
GAP = 12


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True).stdout


def frames(image):
    """The image's frames (a clip has several), each whole."""
    for i in range(getattr(image, "n_frames", 1)):
        image.seek(i)
        yield image.convert("RGBA").convert("RGB")


def compare(old, new):
    """The frame that differs most: its share of pixels changed (percent), the largest
    difference, the box, the two pictures."""
    worst = None
    for a, b in zip(frames(old), frames(new)):
        r, g, b_ = ImageChops.difference(a, b).split()
        d = ImageChops.lighter(ImageChops.lighter(r, g), b_)
        seen = d.point(lambda v: 255 if v > UNSEEN else 0)
        share = 100 * seen.histogram()[255] / (d.width * d.height)
        if worst is None or share > worst[0]:
            worst = (share, d.getextrema()[1], seen.getbbox(), a, b)
    return worst


def side_by_side(a, b, path):
    sheet = Image.new("RGB", (a.width + GAP + b.width, max(a.height, b.height)), "magenta")
    sheet.paste(a, (0, 0))
    sheet.paste(b, (a.width + GAP, 0))
    sheet.save(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--base", default="HEAD")
    parser.add_argument("--min", type=float, default=0.05)
    parser.add_argument("names", nargs="*")
    args = parser.parse_args()

    root = pathlib.Path(__file__).resolve().parent.parent
    out = root / "target" / "guide-shots-diff"
    if out.exists():
        shutil.rmtree(out)
    try:
        listed = git("-C", str(root), "diff", "--no-renames", "--name-status", "-z", args.base, "--", "guide/images")
    except subprocess.CalledProcessError as e:
        sys.exit(f"guide-shots-diff: {e.stderr.decode().strip()}")
    fields = listed.decode().split("\0")[:-1]
    changed = list(zip(fields[1::2], fields[::2]))
    new = git("-C", str(root), "ls-files", "-z", "--others", "--exclude-standard", "--", "guide/images")
    changed += [(f, "A") for f in new.decode().split("\0")[:-1]]
    changed = [(f, s) for f, s in changed if f.endswith(".png") and (not args.names or any(n in f for n in args.names))]

    rows = []
    for file, status in changed:
        if status != "M":
            rows.append((101, file, "new" if status == "A" else "deleted"))
            continue
        old = Image.open(io.BytesIO(git("-C", str(root), "show", f"{args.base}:{file}")))
        now = Image.open(root / file)
        counts = [getattr(i, "n_frames", 1) for i in (old, now)]
        if old.size != now.size or counts[0] != counts[1]:
            share, a, b = 100, next(frames(old)), next(frames(now))
            told = f"size {old.width}x{old.height}, {counts[0]} frames -> {now.width}x{now.height}, {counts[1]} frames"
        else:
            share, largest, box, a, b = compare(old, now)
            told = f"{share:6.2f} %  max {largest:3}  {box or 'nothing seen'}"
        if share >= args.min:
            # guide/images/<language>/<shot>.png
            out.mkdir(parents=True, exist_ok=True)
            side_by_side(a, b, out / "-".join(pathlib.Path(file).parts[2:]))
        rows.append((share, file, told))

    rows.sort(key=lambda r: (-r[0], r[1]))
    split = [r for r in rows if r[0] >= args.min], [r for r in rows if r[0] < args.min]
    for title, part in zip(("Worth a look", f"Under {args.min} % of the pixels"), split):
        if part:
            print(f"{title} ({len(part)})")
            for _, file, told in part:
                print(f"  {file}  {told}")
    if not rows:
        print("no image changed")
    elif out.exists():
        print(f"side by side: {out}")


if __name__ == "__main__":
    main()
