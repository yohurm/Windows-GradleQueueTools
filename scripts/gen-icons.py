from pathlib import Path

from PIL import Image, ImageDraw

root = Path(__file__).resolve().parents[1]
icon_dir = root / "app" / "gradle-queue-app" / "icons"
public = root / "ui" / "apps" / "shell" / "public"
icon_dir.mkdir(parents=True, exist_ok=True)
public.mkdir(parents=True, exist_ok=True)


def make(size: int) -> Image.Image:
    img = Image.new("RGBA", (size, size), (10, 89, 247, 255))
    draw = ImageDraw.Draw(img)
    pad = max(3, int(size * 0.18))
    pen = max(2, int(size * 0.08))
    for y in (pad, size // 2, size - pad):
        draw.line([(pad, y), (size - pad, y)], fill=(255, 255, 255, 255), width=pen)
    return img


images = {s: make(s) for s in (16, 32, 48, 64, 128, 256)}
images[32].save(icon_dir / "32x32.png")
images[128].save(icon_dir / "128x128.png")
images[256].save(icon_dir / "128x128@2x.png")
images[256].save(icon_dir / "icon.png")
images[256].save(public / "app-icon.png")
images[256].save(
    icon_dir / "icon.ico",
    format="ICO",
    sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
)
print("icon.ico", (icon_dir / "icon.ico").stat().st_size)
