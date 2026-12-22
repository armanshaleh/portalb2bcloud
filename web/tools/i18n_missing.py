"""Daftar teks t('…') di web/src yang belum ada di i18n/id.json. Pakai: python3 web/tools/i18n_missing.py [file …]"""
import re, json, glob, sys
d = json.load(open('i18n/id.json'))
files = sys.argv[1:] or glob.glob('web/src/**/*.svelte', recursive=True) + glob.glob('web/src/**/*.ts', recursive=True)
miss = {}
for f in files:
    s = open(f).read()
    for m in re.finditer(r"\bt\(\s*'((?:[^'\\]|\\.)*)'\s*\)|\bt\(\s*\"((?:[^\"\\]|\\.)*)\"\s*\)", s):
        v = (m.group(1) or m.group(2)).replace("\\'", "'")
        if v.strip() and v.strip() not in d: miss.setdefault(v, f.split('/')[-2])
for k, f in miss.items(): print(f'{f}\t{k}')
