"""Ambil isi <main> dan CSS lokal satu halaman kanvas (desktop/tablet/hp) sebagai bahan halaman Svelte.

python3 tools/board.py c-dash            → markup desktop + CSS gabungan (media query per perangkat)
python3 tools/board.py c-dash --dev hp   → markup HP saja
"""
import re, sys, html
sys.path.insert(0, __file__.rsplit('/', 1)[0])
from devcss import split_rules, convert, MQ
from scopecss import split_sel, devs_of

P = '/home/claude/cv/out/project/'
DEV = {'desktop': 'd', 'tablet': 't', 'hp': 'm'}
SHELL = re.compile(r'(^|[\s>,])\.(sb|wz-side|wz-col|wz-head|wz-bottombar|wz-logo|sb-toggle|sb-collapse|wz-wrap)\b|^body|^a\b|^a:hover')

def load(name, dev):
    try:
        return open(f'{P}{name}-{dev}.dc.html').read()
    except FileNotFoundError:
        return None

def main_html(s):
    i = s.find('<main')
    if i < 0:
        i = s.find('class="wz-main')
        i = s.rfind('<', 0, i)
    j = s.find('>', i) + 1
    depth, k = 1, j
    tag = re.match(r'<(\w+)', s[i:]).group(1)
    for m in re.finditer(rf'<(/?){tag}\b[^>]*>', s[j:]):
        depth += -1 if m.group(1) else 1
        if depth == 0:
            k = j + m.start(); break
    return s[j:k]

def scoped(sel, page):
    sel = sel.strip()
    if sel.startswith('.wz-root '): sel = sel[len('.wz-root '):]
    return f'.{page} {sel}'

def local_css(s, dev, page):
    """Board CSS (helmet + inline <style> in <main>), scoped to .page; rules of a device-specific board apply only there."""
    blocks = re.findall(r'<helmet>\s*<style>(.*?)</style>', s, re.S) + re.findall(r'<style>(.*?)</style>', main_html(s), re.S)
    out = []
    def walk(css, wrap):
        for kind, sel, body in split_rules(css):
            if kind == 'at':
                if sel.startswith('@media') or sel.startswith('@container') or sel.startswith('@supports'):
                    walk(body, wrap + [sel])
                continue
            for x in split_sel(sel):
                if SHELL.search(x): continue
                devs, x2 = devs_of(x)
                devs = devs or {DEV[dev]}
                x2 = x2 or '&'
                rule = f'{scoped(x2, page)}{{{body}}}'.replace(f'.{page} &', f'.{page}')
                for w in reversed(wrap): rule = f'{w}{{{rule}}}'
                for d in devs: out.append(f'@media {MQ[d]}{{{rule}}}')
    for b in blocks: walk(b, [])
    return '\n'.join(dict.fromkeys(out))

def strip_style(h):
    return re.sub(r'<style>.*?</style>', '', h, flags=re.S)

if __name__ == '__main__':
    name = sys.argv[1]
    page = 'pg-' + name
    if '--css' in sys.argv:
        css = [local_css(s, dev, page) for dev in ['desktop', 'tablet', 'hp'] if (s := load(name, dev))]
        out = sys.argv[sys.argv.index('--css') + 1]
        open(out, 'w').write(f'/* Dibuat dari board kanvas {name} (web/tools/board.py). Jangan diedit manual. */\n' + '\n'.join(css) + '\n')
    else:
        dev = sys.argv[sys.argv.index('--dev') + 1] if '--dev' in sys.argv else 'desktop'
        print(strip_style(main_html(load(name, dev))))
