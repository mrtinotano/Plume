#!/usr/bin/env python3
"""La caja del proceso de internet en el Mac, sacada de apple.rs tal cual está, para probar dentro de ella."""
import re
from pathlib import Path
s = (Path(__file__).parents[2] / 'rust/src/plat/nix/apple.rs').read_text(encoding='utf8'); text = lambda m: m[1].replace('\\"', '"')
print(text(re.search(r'format!\("(\(version 1\).*?)"\);', s)).replace('{more}', text(re.search(r'Kind::Net => "(.*?)",\n', s))))
