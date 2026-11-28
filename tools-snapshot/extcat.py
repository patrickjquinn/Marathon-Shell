import sys, subprocess
src, extfile, size = sys.argv[1], sys.argv[2], int(sys.argv[3])
ext = [tuple(map(int, l.split())) for l in open(extfile)]
ext.sort(key=lambda e: e[1])
p = subprocess.Popen(['zstd', '-dc', src], stdout=subprocess.PIPE)
pos = 0; out = sys.stdout.buffer; written = 0
def skip(n):
    global pos
    while n:
        d = p.stdout.read(min(n, 1 << 22)); n -= len(d); pos += len(d)
for lstart, ps, pe in ext:
    skip(ps * 4096 - pos)
    n = (pe - ps + 1) * 4096
    while n and written < size:
        d = p.stdout.read(min(n, 1 << 22)); pos += len(d); n -= len(d)
        d = d[:size - written]; out.write(d); written += len(d)
p.kill()
