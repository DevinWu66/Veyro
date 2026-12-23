#!/usr/bin/env python3
"""Build Veyro's metal-V brand tile from the supplied illustration.

Only image resources are generated. Crop is centered on the emblem, then each
target is resampled independently with Lanczos and a supersampled rounded mask.
"""
from __future__ import annotations

import argparse
import shutil
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
BRAND = ROOT / "docs" / "brand"
SOURCE = BRAND / "veyro-metal-v-source.png"
MASTER = BRAND / "veyro-metal-v-tile-1024.png"

# The illustration is 1536 x 1024. The metallic V occupies x410..1108,
# y276..715; this square keeps that emblem centered with breathing room.
CROP = (309, 46, 1209, 946)  # 900 x 900
CORNER_RADIUS = 0.225


def rounded_tile(square: Image.Image, size: int) -> Image.Image:
    scaled = square.resize((size, size), Image.Resampling.LANCZOS).convert("RGBA")
    # Draw the mask at 4x for clean antialiased corners at every target size.
    ss = 4
    mask = Image.new("L", (size * ss, size * ss), 0)
    radius = round(size * ss * CORNER_RADIUS)
    ImageDraw.Draw(mask).rounded_rectangle(
        (0, 0, size * ss - 1, size * ss - 1), radius=radius, fill=255
    )
    scaled.putalpha(mask.resize((size, size), Image.Resampling.LANCZOS))
    return scaled


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, default=SOURCE)
    args = parser.parse_args()
    source = args.source.resolve()
    BRAND.mkdir(parents=True, exist_ok=True)
    if source != SOURCE.resolve():
        shutil.copyfile(source, SOURCE)
    original = Image.open(SOURCE).convert("RGB")
    if original.size != (1536, 1024):
        raise SystemExit(f"Unexpected source size: {original.size}")
    square = original.crop(CROP)

    master = rounded_tile(square, 1024)
    master.save(MASTER, format="PNG", optimize=True)

    targets = {
        ROOT / "ui" / "brand-icon.png": 256,
        ROOT / "src-tauri" / "icons" / "32x32.png": 32,
        ROOT / "src-tauri" / "icons" / "128x128.png": 128,
        ROOT / "src-tauri" / "icons" / "128x128@2x.png": 256,
        ROOT / "src-tauri" / "icons" / "icon.png": 512,
        ROOT / "src-tauri" / "icons" / "icon-512.png": 512,
    }
    for path, size in targets.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        rounded_tile(square, size).save(path, format="PNG", optimize=True)

    ico_path = ROOT / "src-tauri" / "icons" / "icon.ico"
    rounded_tile(square, 256).save(
        ico_path,
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    shutil.copyfile(ico_path, ROOT / "dist" / "Veyro" / "Veyro.ico")

    for path in [SOURCE, MASTER, *targets, ico_path, ROOT / "dist" / "Veyro" / "Veyro.ico"]:
        with Image.open(path) as im:
            print(f"{path.relative_to(ROOT)}  {im.format} {im.size} {im.mode} {path.stat().st_size} bytes")


if __name__ == "__main__":
    main()
