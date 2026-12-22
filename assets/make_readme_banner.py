"""Generate the README's decorative animation (not an app recording)."""
from pathlib import Path
import math
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).parent
font_path = Path('C:/Windows/Fonts/segoeuib.ttf')
title_font = ImageFont.truetype(str(font_path), 44)
body_font = ImageFont.truetype('C:/Windows/Fonts/segoeui.ttf', 22)
slides = [
    ('YOUR PDF WORKSPACE.', '29 tools. One Windows desktop app.', '#A99BFF'),
    ('BUILT WITH RUST.', 'Organize. Merge. Split. Compress.', '#63E5AE'),
    ('MAKE IT YOURS.', 'MIT licensed. Contributions welcome.', '#68D7F4'),
]
frames = []
for headline, subtitle, accent in slides:
    for step in range(24):
        im = Image.new('RGB', (1000, 260), '#151725')
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((18, 18, 982, 242), radius=24, outline='#353650', width=2)
        d.text((52, 38), 'RUSTPDF  /  OFFLINE PDF STUDIO', font=body_font, fill=accent)
        d.text((52, 86), headline, font=title_font, fill='#F4F3FF')
        d.text((54, 156), subtitle, font=body_font, fill='#B5B7D0')
        for i in range(3):
            x = 805 + i * 44
            y = 108 + int(7 * math.sin(step / 24 * math.tau + i))
            d.rounded_rectangle((x, y, x + 29, y + 40), radius=5, outline=accent, width=2)
        d.rounded_rectangle((54, 211, 54 + int(890 * (step + 1) / 24), 214), radius=1, fill=accent)
        frames.append(im)
frames[0].save(ROOT / 'readme-banner.gif', save_all=True, append_images=frames[1:], duration=125, loop=0, optimize=True)
