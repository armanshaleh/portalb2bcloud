"""Buat static/wz-page.css: sistem desain kanvas (static/wz.css + CSS lokal halaman kanvas) di-scope ke .wz-page,
agar template server bisa memakai markup kanvas tanpa bentrok dengan static/app.css.
Pakai: python3 web/tools/scopecss.py <folder board kanvas *.dc.html> > static/wz-page.css"""
import re, sys, os, glob
MQ = {'d': '(min-width: 1024px)', 't': '(min-width: 768px) and (max-width: 1023px)', 'm': '(max-width: 767px)'}

def split_rules(css):
    i, n, out = 0, len(css), []
    while i < n:
        while i < n and css[i] in ' \n\t\r;': i += 1
        if i >= n: break
        if css.startswith('/*', i):
            j = css.find('*/', i); i = j + 2 if j >= 0 else n; continue
        j = css.find('{', i)
        if j < 0: break
        sel = css[i:j].strip()
        depth, k = 1, j + 1
        while k < n and depth:
            if css[k] == '{': depth += 1
            elif css[k] == '}': depth -= 1
            k += 1
        out.append((sel, css[j+1:k-1]))
        i = k
    return out

def split_sel(sel):
    parts, depth, cur, q = [], 0, '', None
    for ch in sel:
        if q:
            cur += ch
            if ch == q: q = None
            continue
        if ch in '"\'': q = ch; cur += ch; continue
        if ch in '([': depth += 1
        elif ch in ')]': depth -= 1
        if ch == ',' and depth == 0:
            parts.append(cur.strip()); cur = ''
        else:
            cur += ch
    if cur.strip(): parts.append(cur.strip())
    return parts

def devs_of(s):
    """(set of devices, selector without device classes)."""
    devs = set()
    m = re.match(r':is\(((?:\.dev-[dtm]\s*,?\s*)+)\)\s*', s)
    if m:
        devs |= set(re.findall(r'\.dev-([dtm])', m.group(1))); s = s[m.end():]
    devs |= set(re.findall(r'\.dev-([dtm])\b', s))
    s = re.sub(r'\.dev-[dtm]\b\s*', '', s).strip()
    return devs, s

def scope(s):
    if s in (':root', '[data-theme="light"]', 'html', 'body', 'html,body', '.wz-root'): return '.wz-page'
    if s.startswith('[data-theme="dark"]'):
        rest = s[len('[data-theme="dark"]'):]
        return 'html.dark .wz-page' + (rest if rest.startswith(' ') or not rest else ' ' + rest)
    if s.startswith('.wz-root '): s = s[len('.wz-root '):]
    if s.startswith('*'): return '.wz-page ' + s
    return '.wz-page ' + s

SKIP = re.compile(r'(^|\s|,)(\.sb\b|\.wz-side|\.wz-head\b|\.wz-bottombar|\.has-shell|\.wz-col\b|\.sb-toggle|\.wz-shell|\.wz-phone)')

def convert(css, out, seen, ctx=''):
    for sel, body in split_rules(css):
        if sel.startswith('@'):
            if sel.startswith('@media') or sel.startswith('@supports') or sel.startswith('@container'):
                inner = []
                convert(body, inner, seen, ctx + sel)
                if inner: out.append(f'{sel}{{{"".join(inner)}}}')
            elif sel.startswith('@keyframes') or sel.startswith('@font-face'):
                if sel not in seen: seen.add(sel); out.append(f'{sel}{{{body}}}')
            continue
        groups = {}
        for s in split_sel(sel):
            devs, s2 = devs_of(s)
            if not s2 or SKIP.search(s2): continue
            groups.setdefault(''.join(sorted(devs)), []).append(scope(s2))
        for key, sels in groups.items():
            rule = f'{",".join(sels)}{{{body.strip()}}}'
            k = (ctx, key, rule)
            if k in seen: continue
            seen.add(k)
            if not key: out.append(rule)
            else:
                for d in key: out.append(f'@media {MQ[d]}{{{rule}}}')

def page_styles(folder):
    css = []
    for f in sorted(glob.glob(os.path.join(folder, '*.dc.html'))):
        name = os.path.basename(f)
        if name.startswith(('p-', 'auth-', 'mail-', 'e-')): continue
        h = open(f).read()
        h = re.sub(r'<helmet>.*?</helmet>', '', h, flags=re.S)
        css += re.findall(r'<style>(.*?)</style>', h, flags=re.S)
    return css

if __name__ == '__main__':
    here = os.path.dirname(os.path.abspath(__file__))
    base = open(os.path.join(here, '..', '..', 'static', 'wz.css')).read()
    out, seen = [], set()
    convert(base, out, seen)
    for c in page_styles(sys.argv[1]):
        convert(c, out, seen)
    print('/* Dibuat otomatis oleh web/tools/scopecss.py dari static/wz.css + CSS lokal halaman kanvas; jangan edit manual. */')
    print('\n'.join(out))
    print(open(os.path.join(here, 'wz-compat.css')).read())
