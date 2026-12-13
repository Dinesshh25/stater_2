"""Run with Python and Pillow after editing valley.png."""
from pathlib import Path
from PIL import Image

source = Path(__file__).with_name("valley.png")
with Image.open(source) as sheet:
    if sheet.size != (16, 480):
        raise SystemExit("Ukuran harus 16 x 480 piksel (30 frame vertikal).")
    rgba = sheet.convert("RGBA")
    if set(rgba.getchannel("A").getdata()) - {0, 255}:
        raise SystemExit("Gunakan piksel transparan atau solid tanpa antialiasing.")
    source.with_suffix(".rgba").write_bytes(rgba.tobytes())
