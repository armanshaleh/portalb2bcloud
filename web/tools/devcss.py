"""Ubah CSS kanvas (.dev-d/.dev-t/.dev-m, .sb) menjadi CSS responsif dengan media query."""
import re
MQ = {'d': '(min-width: 1024px)', 't': '(min-width: 768px) and (max-width: 1023px)', 'm': '(max-width: 767px)'}

def split_rules(css):
    """Top-level rules: yields ('rule', sel, body) or ('at', text)."""
    i, n, out = 0, len(css), []
    while i < n:
        while i < n and css[i] in ' \n\t\r': i += 1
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
        body = css[j+1:k-1]
        if sel.startswith('@'): out.append(('at', sel, body))
        else: out.append(('rule', sel, body))
        i = k
    return out

def convert(css, sb_desktop=True):
    res = []
    for kind, sel, body in split_rules(css):
        if kind == 'at':
            if sel.startswith('@media') or sel.startswith('@supports') or sel.startswith('@container'):
                res.append(f'{sel}{{{convert(body, sb_desktop)}}}')
            else:
                res.append(f'{sel}{{{body}}}')
            continue
        groups = {}
        for s in [x.strip() for x in sel.split(',') if x.strip()]:
            devs = set(re.findall(r'\.dev-([dtm])\b', s))
            s2 = re.sub(r'\.dev-[dtm]\b\s*', '', s).strip()
            if '.sb' in re.findall(r'\.sb\b', s2) and sb_desktop:
                devs = devs or {'d'}
            if s2.startswith('.wz-root') and not s2.startswith('.wz-root.'):
                pass
            if not s2 or s2 in ('.wz-root',) and devs:
                s2 = '.wz-root'
            key = ''.join(sorted(devs)) if devs else ''
            groups.setdefault(key, []).append(s2)
        for key, sels in groups.items():
            rule = f'{",".join(sels)}{{{body}}}'
            if not key:
                res.append(rule)
            else:
                for d in key:
                    res.append(f'@media {MQ[d]}{{{rule}}}')
    return ''.join(res)

if __name__ == '__main__':
    import sys
    print(convert(open(sys.argv[1]).read()))
