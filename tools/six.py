import sys
from PIL import Image
o=sys.argv[1]; n=sys.argv[2:]
r=(len(n)+1)//2
s=Image.new("RGB",(1920,540*r))
for i,x in enumerate(n): s.paste(Image.open(f"shots/work/{x}.png").convert("RGB").resize((960,540),Image.LANCZOS),(i%2*960,i//2*540))
s.save(o,quality=92)
