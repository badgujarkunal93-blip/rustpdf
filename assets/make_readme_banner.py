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

# A second, original product-flow loop. The self-contained animated hero
# approach was inspired by MIT-licensed README projects:
# https://github.com/shouvik12/living-canvas
# https://github.com/SuperLogicAI/look-what-i-can-do
flow_frames = []
flow_font = ImageFont.truetype('C:/Windows/Fonts/segoeui.ttf', 20)
flow_small = ImageFont.truetype('C:/Windows/Fonts/segoeui.ttf', 15)
labels = [('01', 'ORGANIZE', '#A99BFF'), ('02', 'SPLIT', '#63E5AE'), ('03', 'COMPRESS', '#68D7F4')]
for step in range(48):
    im = Image.new('RGB', (1000, 190), '#151725')
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((10, 10, 990, 180), radius=22, fill='#1B1D30', outline='#353650', width=2)
    d.text((34, 30), 'A PDF WORKFLOW, ALL ON YOUR DESKTOP', font=flow_small, fill='#B5B7D0')
    for i, (num, label, accent) in enumerate(labels):
        x = 38 + i * 318
        y = 68 + int(3 * math.sin((step / 48 * math.tau) - i * 0.8))
        d.rounded_rectangle((x, y, x + 268, y + 78), radius=15, fill='#24263B', outline=accent, width=2)
        # Page glyph, drawn locally rather than copied from a third-party asset.
        d.rounded_rectangle((x + 17, y + 17, x + 48, y + 59), radius=5, fill=accent)
        d.polygon([(x + 36, y + 17), (x + 48, y + 29), (x + 36, y + 29)], fill='#24263B')
        d.line((x + 24, y + 39, x + 41, y + 39), fill='#151725', width=2)
        d.line((x + 24, y + 46, x + 41, y + 46), fill='#151725', width=2)
        d.text((x + 61, y + 15), num, font=flow_small, fill=accent)
        d.text((x + 61, y + 35), label, font=flow_font, fill='#F4F3FF')
        if i < 2:
            # A traveling pulse makes the connection read as motion.
            pulse = (step * 5 + i * 160) % 318
            d.line((x + 276, y + 39, x + 310, y + 39), fill='#555873', width=2)
            px = x + 278 + pulse % 28
            d.ellipse((px, y + 35, px + 8, y + 43), fill=accent)
    flow_frames.append(im)
flow_frames[0].save(ROOT / 'workflow-loop.gif', save_all=True, append_images=flow_frames[1:], duration=100, loop=0, optimize=True)
