#!/usr/bin/env python3
# ispcap.py: drive a media-controller camera pipeline with no v4l-utils.
#   ispcap.py graph                       list entities, pads and links
#   ispcap.py link SRC:PAD SINK:PAD 0|1   set up one link (entity name substrings)
#   ispcap.py fmt ENTITY:PAD CODE WxH     set an active subdev format
#   ispcap.py getfmt ENTITY:PAD          print WIDTH HEIGHT CODE
#   ispcap.py cap VIDEO FOURCC WxH N OUT  stream N frames from a video node into OUT-%d.raw
import ctypes as C, fcntl, mmap, os, select, struct, sys, time

def IOC(d, t, nr, size): return (d << 30) | (size << 16) | (ord(t) << 8) | nr
IOWR = lambda t, nr, st: IOC(3, t, nr, C.sizeof(st))
IOW = lambda t, nr, st: IOC(1, t, nr, C.sizeof(st))

class media_entity_desc(C.Structure):
    _fields_ = [('id', C.c_uint32), ('name', C.c_char * 32), ('type', C.c_uint32), ('revision', C.c_uint32),
                ('flags', C.c_uint32), ('group_id', C.c_uint32), ('pads', C.c_uint16), ('links', C.c_uint16),
                ('reserved', C.c_uint32 * 4), ('major', C.c_uint32), ('minor', C.c_uint32), ('raw', C.c_uint8 * 176)]
class media_pad_desc(C.Structure):
    _fields_ = [('entity', C.c_uint32), ('index', C.c_uint16), ('flags', C.c_uint32), ('reserved', C.c_uint32 * 2)]
class media_link_desc(C.Structure):
    _fields_ = [('source', media_pad_desc), ('sink', media_pad_desc), ('flags', C.c_uint32), ('reserved', C.c_uint32 * 2)]
class media_links_enum(C.Structure):
    _fields_ = [('entity', C.c_uint32), ('pads', C.POINTER(media_pad_desc)), ('links', C.POINTER(media_link_desc)),
                ('reserved', C.c_uint32 * 4)]
MEDIA_IOC_ENUM_ENTITIES = IOWR('|', 1, media_entity_desc)
MEDIA_IOC_ENUM_LINKS = IOWR('|', 2, media_links_enum)
MEDIA_IOC_SETUP_LINK = IOWR('|', 3, media_link_desc)

class mbus_fmt(C.Structure):
    _fields_ = [('width', C.c_uint32), ('height', C.c_uint32), ('code', C.c_uint32), ('field', C.c_uint32),
                ('colorspace', C.c_uint32), ('ycbcr_enc', C.c_uint16), ('quantization', C.c_uint16),
                ('xfer_func', C.c_uint16), ('flags', C.c_uint16), ('reserved', C.c_uint16 * 10)]
class subdev_format(C.Structure):
    _fields_ = [('which', C.c_uint32), ('pad', C.c_uint32), ('format', mbus_fmt), ('stream', C.c_uint32),
                ('reserved', C.c_uint32 * 7)]
VIDIOC_SUBDEV_S_FMT = IOWR('V', 5, subdev_format)
VIDIOC_SUBDEV_G_FMT = IOWR('V', 4, subdev_format)

class plane_pix(C.Structure):
    _layout_ = 'ms'
    _pack_ = 1
    _fields_ = [('sizeimage', C.c_uint32), ('bytesperline', C.c_uint32), ('reserved', C.c_uint16 * 6)]
class pix_mp(C.Structure):
    _layout_ = 'ms'
    _pack_ = 1
    _fields_ = [('width', C.c_uint32), ('height', C.c_uint32), ('pixelformat', C.c_uint32), ('field', C.c_uint32),
                ('colorspace', C.c_uint32), ('plane_fmt', plane_pix * 8), ('num_planes', C.c_uint8),
                ('flags', C.c_uint8), ('ycbcr_enc', C.c_uint8), ('quantization', C.c_uint8), ('xfer_func', C.c_uint8),
                ('reserved', C.c_uint8 * 7)]
class v4l2_format(C.Structure):
    _fields_ = [('type', C.c_uint32), ('pad', C.c_uint32), ('fmt', C.c_uint8 * 200)]
VIDIOC_S_FMT = IOWR('V', 5, v4l2_format)
class reqbufs(C.Structure):
    _fields_ = [('count', C.c_uint32), ('type', C.c_uint32), ('memory', C.c_uint32), ('caps', C.c_uint32),
                ('flags', C.c_uint8), ('reserved', C.c_uint8 * 3)]
VIDIOC_REQBUFS = IOWR('V', 8, reqbufs)
class plane(C.Structure):
    _fields_ = [('bytesused', C.c_uint32), ('length', C.c_uint32), ('mem_offset', C.c_uint64),
                ('data_offset', C.c_uint32), ('reserved', C.c_uint32 * 11)]
class timeval(C.Structure):
    _fields_ = [('sec', C.c_long), ('usec', C.c_long)]
class v4l2_buffer(C.Structure):
    _fields_ = [('index', C.c_uint32), ('type', C.c_uint32), ('bytesused', C.c_uint32), ('flags', C.c_uint32),
                ('field', C.c_uint32), ('timestamp', timeval), ('timecode', C.c_uint32 * 4), ('sequence', C.c_uint32),
                ('memory', C.c_uint32), ('planes', C.POINTER(plane)), ('length', C.c_uint32),
                ('reserved2', C.c_uint32), ('request_fd', C.c_int32)]
VIDIOC_QUERYBUF = IOWR('V', 9, v4l2_buffer)
VIDIOC_QBUF = IOWR('V', 15, v4l2_buffer)
VIDIOC_DQBUF = IOWR('V', 17, v4l2_buffer)
VIDIOC_STREAMON = IOW('V', 18, C.c_int)
VIDIOC_STREAMOFF = IOW('V', 19, C.c_int)
CAP_MP = 9

def entities(fd):
    out, i = [], 0
    while True:
        e = media_entity_desc(); e.id = i | 0x80000000
        try: fcntl.ioctl(fd, MEDIA_IOC_ENUM_ENTITIES, e)
        except OSError: return out
        out.append((e.id, e.name.decode(), e.pads, e.links, e.major, e.minor)); i = e.id

def links(fd, ent, npads, nlinks):
    pads = (media_pad_desc * max(npads, 1))(); lks = (media_link_desc * max(nlinks, 1))()
    le = media_links_enum(); le.entity = ent; le.pads = pads; le.links = lks
    fcntl.ioctl(fd, MEDIA_IOC_ENUM_LINKS, le)
    return list(pads)[:npads], list(lks)[:nlinks]

def find(ents, sub):
    m = [e for e in ents if e[1] == sub] or [e for e in ents if sub in e[1]]
    if len(m) != 1: sys.exit('entity %r matches %s' % (sub, [e[1] for e in m]))
    return m[0]

def devnode(e):
    with open('/sys/dev/char/%d:%d/uevent' % (e[4], e[5])) as f:
        return '/dev/' + [l.split('=')[1].strip() for l in f if l.startswith('DEVNAME=')][0]

def fourcc(s): return struct.unpack('<I', s.encode())[0]

def main():
    fd = os.open(os.environ.get('MEDIA', '/dev/media0'), os.O_RDWR)
    ents = entities(fd)
    cmd = sys.argv[1]
    if cmd == 'graph':
        names = {e[0]: e[1] for e in ents}
        for e in ents:
            print('%d %s pads %d %s' % (e[0], e[1], e[2], devnode(e) if e[4] else ''))
            for l in links(fd, e[0], e[2], e[3])[1]:
                if l.source.entity == e[0]:
                    print('   %d -> %s:%d %s' % (l.source.index, names[l.sink.entity], l.sink.index,
                                                'ON' if l.flags & 1 else 'off'))
    elif cmd == 'link':
        (sn, sp), (kn, kp) = [a.rsplit(':', 1) for a in sys.argv[2:4]]
        s, k = find(ents, sn), find(ents, kn)
        for l in links(fd, s[0], s[2], s[3])[1]:
            if l.source.entity == s[0] and l.source.index == int(sp) and l.sink.entity == k[0] and l.sink.index == int(kp):
                l.flags = (l.flags & ~1) | int(sys.argv[4]); fcntl.ioctl(fd, MEDIA_IOC_SETUP_LINK, l); return
        sys.exit('no such link')
    elif cmd == 'fmt':
        n, p = sys.argv[2].rsplit(':', 1); e = find(ents, n)
        w, h = map(int, sys.argv[4].split('x'))
        sf = subdev_format(); sf.which = 1; sf.pad = int(p)
        sd = os.open(devnode(e), os.O_RDWR)
        fcntl.ioctl(sd, VIDIOC_SUBDEV_G_FMT, sf)
        sf.format.width, sf.format.height, sf.format.code = w, h, int(sys.argv[3], 0)
        fcntl.ioctl(sd, VIDIOC_SUBDEV_S_FMT, sf)
        print('%s:%s -> %dx%d 0x%x' % (e[1], p, sf.format.width, sf.format.height, sf.format.code))
    elif cmd == 'getfmt':
        n, p = sys.argv[2].rsplit(':', 1); e = find(ents, n)
        sf = subdev_format(); sf.which = 1; sf.pad = int(p)
        fcntl.ioctl(os.open(devnode(e), os.O_RDWR), VIDIOC_SUBDEV_G_FMT, sf)
        print('%d %d 0x%x' % (sf.format.width, sf.format.height, sf.format.code))
    elif cmd == 'sfmt':
        e = find(ents, sys.argv[2]); w, h = map(int, sys.argv[4].split('x'))
        vd = os.open(devnode(e), os.O_RDWR)
        f = v4l2_format(); f.type = CAP_MP
        pm = pix_mp.from_buffer(f.fmt); pm.width, pm.height, pm.pixelformat, pm.num_planes = w, h, fourcc(sys.argv[3]), 1
        fcntl.ioctl(vd, VIDIOC_S_FMT, f)
        print('%s: %dx%d bpl %d' % (e[1], pm.width, pm.height, pm.plane_fmt[0].bytesperline))
    elif cmd == 'metacap':
        e = find(ents, sys.argv[2]); n = int(sys.argv[3])
        vd = os.open(devnode(e), os.O_RDWR | os.O_NONBLOCK)
        T = 13
        rb = reqbufs(); rb.count, rb.type, rb.memory = 4, T, 1
        fcntl.ioctl(vd, VIDIOC_REQBUFS, rb)
        maps = []
        for i in range(rb.count):
            b = v4l2_buffer(); b.index, b.type, b.memory = i, T, 1
            fcntl.ioctl(vd, VIDIOC_QUERYBUF, b)
            off = b.length  # meta: single-planar, m.offset overlays planes
            maps.append(mmap.mmap(vd, b.length, offset=C.cast(b.planes, C.c_void_p).value or 0))
            fcntl.ioctl(vd, VIDIOC_QBUF, b)
        fcntl.ioctl(vd, VIDIOC_STREAMON, C.c_int(T))
        print('meta streaming', flush=True)
        got = 0
        try:
            while got < n:
                r, _, _ = select.select([vd], [], [], 5)
                if not r: print('meta timeout after %d' % got); break
                b = v4l2_buffer(); b.type, b.memory = T, 1
                fcntl.ioctl(vd, VIDIOC_DQBUF, b)
                print('meta %d seq %d bytes %d' % (got, b.sequence, b.bytesused), flush=True)
                with open('%s-%d.bin' % (sys.argv[4], got), 'wb') as o: o.write(maps[b.index][:b.bytesused])
                got += 1
                fcntl.ioctl(vd, VIDIOC_QBUF, b)
        finally:
            fcntl.ioctl(vd, VIDIOC_STREAMOFF, C.c_int(T))
    elif cmd == 'params':   # params ENTITY SECONDS blc=a,b,c,d wb=r,gr,gb,b: requeue one params buffer
        e = find(ents, sys.argv[2]); secs = float(sys.argv[3])
        data = b''
        for kv in sys.argv[4:]:
            k, v = kv.split('='); vals = [int(x, 0) for x in v.split(',')]
            typ = {'blc': 0, 'wb': 1}[k]
            data += struct.pack('<HHI4H', typ, 2, 16, *vals)   # FL_BLOCK_ENABLE
        blob = struct.pack('<II', 0, len(data)) + data
        vd = os.open(devnode(e), os.O_RDWR | os.O_NONBLOCK)
        T = 14
        rb = reqbufs(); rb.count, rb.type, rb.memory = 2, T, 1
        fcntl.ioctl(vd, VIDIOC_REQBUFS, rb)
        maps = []
        for i in range(rb.count):
            b = v4l2_buffer(); b.index, b.type, b.memory = i, T, 1
            fcntl.ioctl(vd, VIDIOC_QUERYBUF, b)
            m = mmap.mmap(vd, b.length, offset=C.cast(b.planes, C.c_void_p).value or 0)
            m[:len(blob)] = blob; maps.append(m)
            b.bytesused = len(blob)
            fcntl.ioctl(vd, VIDIOC_QBUF, b)
        fcntl.ioctl(vd, VIDIOC_STREAMON, C.c_int(T))
        print('params streaming', len(blob), flush=True)
        end = time.time() + secs; n = 0
        try:
            while time.time() < end:
                b = v4l2_buffer(); b.type, b.memory = T, 1
                try:
                    fcntl.ioctl(vd, VIDIOC_DQBUF, b)
                except BlockingIOError:
                    time.sleep(0.01); continue
                n += 1
                b.bytesused = len(blob)
                fcntl.ioctl(vd, VIDIOC_QBUF, b)
        finally:
            fcntl.ioctl(vd, VIDIOC_STREAMOFF, C.c_int(T))
        print('params applied', n)
    elif cmd == 'cap':
        e = find(ents, sys.argv[2]); w, h = map(int, sys.argv[4].split('x')); n = int(sys.argv[5])
        vd = os.open(devnode(e), os.O_RDWR | os.O_NONBLOCK)
        f = v4l2_format(); f.type = CAP_MP
        pm = pix_mp.from_buffer(f.fmt); pm.width, pm.height, pm.pixelformat, pm.num_planes = w, h, fourcc(sys.argv[3]), 1
        fcntl.ioctl(vd, VIDIOC_S_FMT, f)
        print('format %dx%d bpl %d size %d' % (pm.width, pm.height, pm.plane_fmt[0].bytesperline, pm.plane_fmt[0].sizeimage))
        rb = reqbufs(); rb.count, rb.type, rb.memory = 4, CAP_MP, 1
        fcntl.ioctl(vd, VIDIOC_REQBUFS, rb)
        maps = []
        for i in range(rb.count):
            pl = (plane * 1)(); b = v4l2_buffer(); b.index, b.type, b.memory, b.planes, b.length = i, CAP_MP, 1, pl, 1
            fcntl.ioctl(vd, VIDIOC_QUERYBUF, b)
            maps.append(mmap.mmap(vd, pl[0].length, offset=pl[0].mem_offset))
            fcntl.ioctl(vd, VIDIOC_QBUF, b)
        fcntl.ioctl(vd, VIDIOC_STREAMON, C.c_int(CAP_MP))
        t0 = time.monotonic(); got = 0; last = None
        try:
            while got < n:
                r, _, _ = select.select([vd], [], [], 3)
                if not r: print('timeout after %d frames' % got); break
                pl = (plane * 1)(); b = v4l2_buffer(); b.type, b.memory, b.planes, b.length = CAP_MP, 1, pl, 1
                fcntl.ioctl(vd, VIDIOC_DQBUF, b)
                now = time.monotonic()
                print('frame %d seq %d bytes %d flags 0x%x dt %.1f ms' % (got, b.sequence, pl[0].bytesused, b.flags,
                      (now - last) * 1000 if last else 0))
                last = now
                if got < int(os.environ.get('SAVE', '3')):
                    with open('%s-%d.raw' % (sys.argv[6], got), 'wb') as o: o.write(maps[b.index][:pl[0].bytesused])
                got += 1
                fcntl.ioctl(vd, VIDIOC_QBUF, b)
        finally:
            fcntl.ioctl(vd, VIDIOC_STREAMOFF, C.c_int(CAP_MP))
        if got > 1: print('%.2f fps' % ((got - 1) / (last - t0 - 0)))

main()
