import sys
from PIL import Image
# crop.py out scale name:x0,y0,x1,y1 ... -> rows of before|after for each (theme) crop
out, scale = sys.argv[1], int(sys.argv[2]); rows=[]
for spec in sys.argv[3:]:
    name, box = spec.split(":"); box = tuple(map(int, box.split(",")))
    for theme in ("light","dark"):
        b = Image.open(f"target/snapshots/before/{name}-{theme}.png").convert("RGB").crop(box)
        a = Image.open(f"target/snapshots/after/{name}-{theme}.png").convert("RGB").crop(box)
        rows.append((b,a))
W = max(r[0].size[0] for r in rows)*scale; H = sum(r[0].size[1]*scale+6 for r in rows)
im = Image.new("RGB", (W*2+10, H), (255,0,255)); y=0
for b,a in rows:
    b=b.resize((b.size[0]*scale,b.size[1]*scale),Image.NEAREST); a=a.resize(b.size,Image.NEAREST)
    im.paste(b,(0,y)); im.paste(a,(W+10,y)); y+=b.size[1]+6
im.save(out)
