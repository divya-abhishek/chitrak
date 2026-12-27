"""Asks HarfBuzz itself where every letter of the samples goes.

python suites/text/make_reference.py PATH_TO_HARFBUZZ_LIBRARY

Writes reference.json, which the test in crates/chitrak-draw/src/text.rs reads.
Any build of the HarfBuzz C library works, such as libHarfBuzzSharp.dll.
"""
import ctypes
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FONTS = HERE.parent / "assets" / "fonts"
WINDOWS = Path("C:/Windows/Fonts")

SAMPLES = [
    ("Latin", FONTS / "Inter.ttf", 400, ["Fresh Press", "AVATAR To Ty We. LT", "office fluffy file", "naïve café Ångström", "x\u0301e\u0323\u0302", "1,234.50 (100%) -> ok"]),
    ("Latin bold", FONTS / "Inter.ttf", 700, ["Fresh Press", "AVATAR To Ty We. LT"]),
    ("Devanagari", FONTS / "NotoSansDevanagari.ttf", 400, ["ताज़ी कॉफ़ी, हर सुबह", "क्षत्रिय ज्ञान श्री", "र्कि हिन्दी द्ध्य", "ट्रॉफ़ी र्‍य कृष्ण १२३"]),
    ("Devanagari bold", FONTS / "NotoSansDevanagari.ttf", 700, ["ताज़ी कॉफ़ी, हर सुबह"]),
    ("Bengali", FONTS / "NotoSansBengali.ttf", 400, ["তাজা কফি, প্রতিদিন সকালে", "ক্ষুদ্র জ্ঞান স্ত্রী", "র্ক কো কৌ ন্ত্র ১২৩", "বাংলাদেশ দুঃখ চাঁদ"]),
    ("Arabic", FONTS / "NotoSansArabic.ttf", 400, ["قهوة طازجة كل صباح", "لا إله الأول", "مُحَمَّدٌ بِسْمِ", "پنج گچ ژرف ٹھیک"]),
    ("Arabic bold", FONTS / "NotoSansArabic.ttf", 700, ["قهوة طازجة كل صباح"]),
    ("Japanese", WINDOWS / "YuGothR.ttc", 400, ["新鮮なコーヒー", "毎朝、一杯。「東京」", "がぎぐげご パピプペポ", "ヴィ・カ\u3099"]),
    ("Emoji", WINDOWS / "seguiemj.ttf", 400, ["😀☕🎉", "👍🏽👩🏾", "👩‍💻👨‍👩‍👧", "❤️⭐️", "🏳️‍🌈1️⃣"]),
]


class Info(ctypes.Structure):
    _fields_ = [(n, ctypes.c_uint32) for n in ("glyph", "mask", "cluster", "a", "b")]


class Position(ctypes.Structure):
    _fields_ = [(n, ctypes.c_int32) for n in ("advance_x", "advance_y", "x", "y", "a")]


class Variation(ctypes.Structure):
    _fields_ = [("tag", ctypes.c_uint32), ("value", ctypes.c_float)]


hb = ctypes.CDLL(sys.argv[1])
P = ctypes.c_void_p
for name, result in {
    "hb_version_string": ctypes.c_char_p, "hb_blob_create_from_file": P, "hb_face_create": P, "hb_font_create": P, "hb_buffer_create": P,
    "hb_face_get_upem": ctypes.c_uint, "hb_buffer_get_glyph_infos": ctypes.POINTER(Info), "hb_buffer_get_glyph_positions": ctypes.POINTER(Position),
}.items():
    getattr(hb, name).restype = result


def shape(path, weight, text):
    face = P(hb.hb_face_create(P(hb.hb_blob_create_from_file(str(path).encode())), 0))
    font = P(hb.hb_font_create(face))
    hb.hb_font_set_variations(font, ctypes.byref(Variation(int.from_bytes(b"wght", "big"), weight)), 1)
    buffer = P(hb.hb_buffer_create())
    data = text.encode()
    hb.hb_buffer_add_utf8(buffer, data, len(data), 0, len(data))
    hb.hb_buffer_guess_segment_properties(buffer)
    hb.hb_shape(font, buffer, None, 0)
    count = ctypes.c_uint()
    infos = hb.hb_buffer_get_glyph_infos(buffer, ctypes.byref(count))
    places = hb.hb_buffer_get_glyph_positions(buffer, ctypes.byref(count))
    em, x, glyphs = hb.hb_face_get_upem(face), 0, []
    for i in range(count.value):
        glyphs.append([infos[i].glyph, x + places[i].x, places[i].y])
        x += places[i].advance_x
    return {"em": em, "width": x, "glyphs": glyphs}


out = []
for script, path, weight, texts in SAMPLES:
    shown = path.name if path.parent == WINDOWS else f"fonts/{path.name}"
    for text in texts:
        out.append({"script": script, "font": shown, "weight": weight, "text": text, **shape(path, weight, text)})
version = hb.hb_version_string().decode()
lines = ",\n".join("  " + json.dumps(s, ensure_ascii=False) for s in out)
(HERE / "reference.json").write_text(f'{{"harfbuzz": "{version}", "samples": [\n{lines}\n]}}\n', encoding="utf8", newline="\n")
print(f"HarfBuzz {version}: {len(out)} samples, {sum(len(s['glyphs']) for s in out)} glyphs, {sum(g[0] == 0 for s in out for g in s['glyphs'])} missing")
