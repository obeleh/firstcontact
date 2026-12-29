"""Paint Waldau's closed casements and recessed shop displays. Run with uv run --with pillow."""
from math import cos, sin
from random import Random

from PIL import Image, ImageChops, ImageDraw, ImageFilter

rng = Random(748)
for shop in (False, True):
    window = Image.new("RGB", (512, 512), "#292325")
    brush = ImageDraw.Draw(window)
    if shop:
        # Brass galleries, pottery and merchandise behind the glass.
        for shelf in (230, 365, 488):
            for x in range(10, 500, 33):
                h = rng.randrange(26, 88)
                color = rng.choice(("#785535", "#b4864f", "#555535", "#75332a", "#b36b37"))
                brush.rounded_rectangle((x, shelf-h, x+23, shelf), 7, color)
                brush.rectangle((x+5, shelf-h-8, x+18, shelf-h+3), color)
                brush.line((x+4, shelf-h+8, x+4, shelf-9), "#ebbd74", 2)
            brush.rectangle((0, shelf, 511, shelf+12), "#473022")
            brush.line((0, shelf, 511, shelf), "#d8aa70", 3)
        for x in (74, 257, 438):
            brush.line((x, 0, x, 94), "#af895e", 4)
            brush.ellipse((x-34, 84, x+34, 127), "#ffd589")
    else:
        # Pulled-back linen with soft vertical gathers.
        for y in range(512):
            for x in range(int(38 + 100*((y-334)/330)**2)):
                c = round(107 + 31*cos(x*.23+y*.015) + 10*sin(x*.53))
                for u in (x, 511-x):
                    brush.point((u,y), (c,c-7,c-16))
    window = window.filter(ImageFilter.GaussianBlur(2))
    sky = Image.new("RGBA", window.size)
    brush = ImageDraw.Draw(sky)
    for y in range(512):
        brush.line((0,y,511,y), (125,165,196, int((1-y/512)*(80 if shop else 162))))
    for x in range(-60,600,104):
        y = rng.randrange(90,240)
        brush.polygon([(x,y),(x+50,y-59),(x+104,y),(x+104,500),(x,500)], (18,29,39,68))
    window.paste(sky, mask=sky.getchannel("A"))
    brush = ImageDraw.Draw(window)
    if not shop:
        for y in (170,341):
            brush.rectangle((0,y-6,511,y+8),"#7e7565")
            brush.rectangle((0,y-5,511,y+3),"#e6decb")
    for inset,color in ((0,"#292522"), (8,"#9c8872"), (15,"#51473f")):
        brush.rectangle((inset,inset,511-inset,511-inset),outline=color,width=8)
    if shop:  # the casements are painted by make-log-textures.py
        window.save("assets/shopfront.png")

# Mineral plaster. Coarse grain and fine sand catch light
# without the stark cracks of the concrete used in the original village.
plaster = Image.new("L", (512, 512), 224)
for scale, spread in ((8, 4), (32, 4), (128, 6), (512, 9)):
    grain = Image.new("L", (scale, scale))
    grain.putdata([round(rng.gauss(128, spread)) for _ in range(scale*scale)])
    # Pad the bicubic filter with neighbouring tiles to wrap the grain at seams.
    tiled = Image.new("L", (3 * scale, 3 * scale))
    for row in range(3):
        for col in range(3):
            tiled.paste(grain, (col * scale, row * scale))
    detail = tiled.resize(plaster.size, Image.Resampling.BICUBIC, box=(scale, scale, 2 * scale, 2 * scale))
    plaster = ImageChops.add(plaster, detail, offset=-128)
plaster.convert("RGB").save("assets/limewash.png")
