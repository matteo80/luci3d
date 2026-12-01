"""Disegna l'icona di Luci3D: testa mobile con tre fasci RGB che si sommano in bianco.

Uso:  python packaging/icona/genera.py
Produce, nella stessa cartella: icon-1024.png, icon-256.png, luci3d.ico (16-256 px).
Serve solo Pillow.
"""
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

QUI = Path(__file__).resolve().parent
S = 1024          # lato finale
K = 2             # sovracampionamento per bordi morbidi
N = S * K


def px(v):
    return int(v * N)


def disegna():
    # Fondo: quadrato arrotondato blu notte con leggera sfumatura verticale
    fondo = Image.new("RGB", (N, N))
    d = ImageDraw.Draw(fondo)
    for y in range(N):
        t = y / N
        d.line([(0, y), (N, y)], fill=(int(22 + 10 * t), int(24 + 6 * t), int(40 + 14 * t)))

    # Fasci: tre coni colorati che partono dalla lente, sommati (additivo -> centro bianco)
    lente = (px(0.5), px(0.40))
    fasci = Image.new("RGB", (N, N), (0, 0, 0))
    for colore, dx in (((235, 40, 60), -0.13), ((40, 220, 90), 0.0), ((50, 110, 255), 0.13)):
        cono = Image.new("RGB", (N, N), (0, 0, 0))
        c = ImageDraw.Draw(cono)
        cx = 0.5 + dx
        c.polygon([lente, (px(cx - 0.20), px(0.97)), (px(cx + 0.20), px(0.97))], fill=colore)
        c.ellipse([px(cx - 0.20), px(0.90), px(cx + 0.20), px(1.04)], fill=colore)
        fasci = ImageChops.add(fasci, cono)
    fasci = fasci.filter(ImageFilter.GaussianBlur(px(0.012)))
    # Il fascio si attenua allontanandosi dalla lente
    sfuma = Image.new("L", (N, N))
    ds = ImageDraw.Draw(sfuma)
    for y in range(N):
        t = max(0.0, (y - lente[1]) / (N - lente[1]))
        ds.line([(0, y), (N, y)], fill=int(255 * (1.0 - 0.45 * t)))
    fasci = Image.composite(fasci, Image.new("RGB", (N, N)), sfuma)
    img = ImageChops.add(fondo, fasci)

    d = ImageDraw.Draw(img)
    grigio, scuro = (205, 210, 222), (70, 74, 90)
    # Base e giogo (forcella a U)
    d.rounded_rectangle([px(0.30), px(0.06), px(0.70), px(0.14)], radius=px(0.03), fill=grigio)
    d.rectangle([px(0.47), px(0.13), px(0.53), px(0.18)], fill=grigio)
    d.rounded_rectangle([px(0.24), px(0.17), px(0.76), px(0.22)], radius=px(0.025), fill=grigio)
    d.rounded_rectangle([px(0.24), px(0.17), px(0.30), px(0.36)], radius=px(0.025), fill=grigio)
    d.rounded_rectangle([px(0.70), px(0.17), px(0.76), px(0.36)], radius=px(0.025), fill=grigio)
    # Testa
    d.rounded_rectangle([px(0.32), px(0.20), px(0.68), px(0.40)], radius=px(0.07), fill=scuro,
                        outline=grigio, width=px(0.018))
    # Lente luminosa
    d.ellipse([px(0.40), px(0.33), px(0.60), px(0.45)], fill=(255, 250, 235), outline=grigio, width=px(0.012))

    # Angoli arrotondati (stile icona di app)
    maschera = Image.new("L", (N, N), 0)
    ImageDraw.Draw(maschera).rounded_rectangle([0, 0, N - 1, N - 1], radius=px(0.20), fill=255)
    out = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    out.paste(img, (0, 0), maschera)
    return out.resize((S, S), Image.LANCZOS)


def main():
    icona = disegna()
    icona.save(QUI / "icon-1024.png")
    icona.resize((256, 256), Image.LANCZOS).save(QUI / "icon-256.png")
    icona.save(QUI / "luci3d.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    print("icone scritte in", QUI)


if __name__ == "__main__":
    main()
