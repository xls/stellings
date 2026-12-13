# Makes the placeholder iOS app icon (1024x1024, no alpha) from the gate and walker sprites.
# Usage: python3 tools/make-ios-icon.py assets/singles shells/ios/App/Stellings/Assets.xcassets/AppIcon.appiconset/icon-1024.png
import sys
from PIL import Image, ImageDraw, ImageFilter
A = sys.argv[1]; OUT = sys.argv[2]
S = 1024
# Background: the game's night colour (#080a14) with a violet glow behind the gate.
bg = Image.new("RGB", (S, S), (8, 10, 20))
glow = Image.new("L", (S, S), 0)
ImageDraw.Draw(glow).ellipse((150, 120, 874, 844), fill=255)
glow = glow.filter(ImageFilter.GaussianBlur(160))
bg = Image.composite(Image.new("RGB", (S, S), (70, 48, 140)), bg, glow)
# A few stars.
d = ImageDraw.Draw(bg)
for x, y, r in [(120,140,5),(880,180,6),(200,820,4),(900,760,5),(760,90,3),(90,520,3),(950,470,4),(330,70,3)]:
    d.ellipse((x-r, y-r, x+r, y+r), fill=(255, 236, 170))
def frame(path, n, i):
    im = Image.open(path).convert("RGBA"); w = im.width // n
    f = im.crop((i*w, 0, (i+1)*w, im.height))
    return f.crop(f.getbbox())
gate = frame(f"{A}/exit_gate.png", 12, 0)
gh = 700; gate = gate.resize((round(gate.width*gh/gate.height), gh), Image.LANCZOS)
bg.paste(gate, ((S-gate.width)//2, 150), gate)
walker = frame(f"{A}/guide.png", 8, 0)
wh = 400; walker = walker.resize((round(walker.width*wh/walker.height), wh), Image.LANCZOS)
bg.paste(walker, ((S-walker.width)//2 - 20, S - wh - 60), walker)
bg.save(OUT)
