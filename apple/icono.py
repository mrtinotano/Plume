"""Dibuja el icono de Mac y el del iPhone: la pluma sobre papel. Los PNG que escribe ya están en el repositorio. python apple/icono.py (necesita Pillow)"""
import sys
from pathlib import Path
from PIL import Image, ImageDraw
HERE = Path(__file__).resolve().parent
src = (HERE.parent / 'rust/icono.py').read_text(encoding='utf8').split('\nim=dibujo();')[0]; g = {}; exec(src, g); pluma = g['dibujo']()


def sobre(papel, lado):
    x = (papel.width - lado) // 2; p = pluma.resize((lado, lado), Image.LANCZOS); papel.paste(p, (x, x), p); return papel


sobre(Image.new('RGB', (1024, 1024), 'white'), 660).save(HERE / 'icono_ios.png', optimize=True)
n = 4; hoja = Image.new('L', (1024 * n, 1024 * n), 0); ImageDraw.Draw(hoja).rounded_rectangle([100 * n, 100 * n, 924 * n, 924 * n], 185 * n, fill=255); hoja = hoja.resize((1024, 1024), Image.LANCZOS)
mac = Image.new('RGBA', (1024, 1024), (255, 255, 255, 0)); mac.putalpha(hoja); sobre(mac, 560).save(HERE / 'icono_mac.png', optimize=True)
