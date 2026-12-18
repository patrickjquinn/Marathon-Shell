#!/usr/bin/env python3
"""Turns ft93xx-capture's touches into strip-bench records.

  captures-to-bench.py CAPTURE_DIR OUT_PREFIX [--finger NAME] [--enrol N]

The first N touches (default 20) are enrolled, the rest probe. Append the
output to a synthetic set (cat A.bin B.bin; cat A.labels B.labels) to
score the owner's touches against other fingers.
"""
import argparse
import glob
import os


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('dir')
    ap.add_argument('prefix')
    ap.add_argument('--finger', default='owner')
    ap.add_argument('--enrol', type=int, default=20)
    a = ap.parse_args()
    touches = sorted(p for p in glob.glob(os.path.join(a.dir, 'touch-[0-9][0-9].u16')))
    with open(a.prefix + '.bin', 'wb') as out, open(a.prefix + '.labels', 'w') as labels:
        for k, path in enumerate(touches):
            out.write(open(path, 'rb').read())
            out.write(open(path[:-4] + '-bg.u16', 'rb').read())
            labels.write('%s %s\n' % (a.finger, 'e' if k < a.enrol else 'p'))
    print('%d touches, %d enrolled' % (len(touches), min(a.enrol, len(touches))))


if __name__ == '__main__':
    main()
