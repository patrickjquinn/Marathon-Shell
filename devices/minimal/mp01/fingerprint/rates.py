#!/usr/bin/env python3
"""FRR and FAR from strip-bench's output.

  rates.py BENCH_OUTPUT [THRESHOLD ...]

Each probe is one verify attempt against each template: its own finger's
(genuine) and every other finger's (impostor). A probe below the
driver's minimum contact is a failure to acquire and counts in neither.
"""
import math
import sys


def main():
    gen, imp, fta = [], [], 0
    for line in open(sys.argv[1]):
        f = line.split()
        if f[0] == 'gen':
            gen.append(float(f[1]))
        elif f[0] == 'imp':
            imp.append(float(f[1]))
        elif f[0] == 'fta':
            fta += 1
    ts = [float(t) for t in sys.argv[2:]] or [14, 16, 18, 19.1, 20, 22, 25]
    print('%d genuine, %d impostor attempts; %d probes failed to acquire' % (len(gen), len(imp), fta))
    print('%9s %8s %10s' % ('threshold', 'FRR', 'FAR'))
    for t in ts:
        frr = sum(g < t for g in gen) / len(gen)
        far = sum(i >= t for i in imp) / len(imp)
        print('%9.1f %7.1f%% %9.3f%%' % (t, 100 * frr, 100 * far))
    top = max(imp)
    print('highest impostor score %.2f; FRR above it (no impostor accepted, FAR < %.3f%%): %.1f%%'
          % (top, 100 / len(imp), 100 * sum(g <= top for g in gen) / len(gen)))
    # an exponential fitted to the impostors' top 1% (excess over its floor)
    tail = sorted(imp)[-max(len(imp) // 100, 10):]
    floor = tail[0]
    rate = 1 / (sum(x - floor for x in tail) / len(tail))
    for far in (1e-3, 1e-4, 2e-5):
        t = floor + math.log(len(tail) / len(imp) / far) / rate
        print('tail fit: FAR %g at %.2f, where FRR is %.1f%%' % (far, t, 100 * sum(g < t for g in gen) / len(gen)))
    best = min(((abs(sum(g < t for g in gen) / len(gen) - sum(i >= t for i in imp) / len(imp)), t)
                for t in sorted(gen + imp)))
    t = best[1]
    print('equal error rate about %.1f%% at %.2f' % (100 * sum(g < t for g in gen) / len(gen), t))


if __name__ == '__main__':
    main()
