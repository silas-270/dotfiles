../v/bin/python - <<'P' && { resvg moon.svg moon.png & resvg --zoom 3 moon.svg z3.png; wait; }
from ground import *; from lander import LANDER; from flags import SU,POLE,US; from suit import SUIT
open('moon.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080" viewBox="0 200 2560 1440">\n<rect y="200" width="2560" height="1440" fill="{SKY}"/>\n'+GROUND+LANDER+SU+POLE+SUIT+US+'</svg>')
P
