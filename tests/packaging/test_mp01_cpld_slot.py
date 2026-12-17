#!/usr/bin/python3 -I
"""mp01-cpld-slot against a simulated CPLD bridge and a synthetic stock slot.
Usage: test_mp01_cpld_slot.py <path to mp01-cpld-slot>"""
import hashlib, importlib.machinery, importlib.util, os, random, shutil, stat, sys, tempfile

loader = importlib.machinery.SourceFileLoader("slot", sys.argv[1])
spec = importlib.util.spec_from_loader("slot", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
sha = lambda b: hashlib.sha256(b).hexdigest()

rng = random.Random(1)
P, FIRST = m.PAGE, m.SLOT[0]
stock = bytearray(rng.randbytes(len(m.SLOT) * P))
pages = {}
for p in m.PAGES:
    k = (p - FIRST) * P
    edits = [(o, stock[k + o], stock[k + o] ^ 0x5A) for o in rng.sample(range(P), 3)]
    e2 = bytearray(stock[k:k + P])
    for o, _, n in edits:
        e2[o] = n
    pages[p] = (sha(bytes(stock[k:k + P])), sha(bytes(e2)), edits)
m.PAGES, m.SLOT_STOCK = pages, sha(bytes(stock))


class Bus:
    def __init__(self, slot, fw=0x37, status=None):
        self.slot, self.fw, self.wren, self.programs = bytearray(slot), fw, False, []
        self.status = status or m.IDLE
        self.tear_at = None

    def user(self, reg):
        return {0x80: self.fw, 0x84: 16}[reg]

    def xfer(self, w, rlen):
        op = w[0]
        if op == 0x51:
            self.wren = True
        elif op == 0x52:
            self.wren = False
        elif op == 0xA3:
            return self.status
        elif op in (0x30, 0x20):
            ad = w[1] << 16 | w[2] << 8 | w[3]
            k = ((ad >> 17) * m.PAGES_PER_HEAP + (ad >> 8 & 0x1FF) - FIRST) * P
            if op == 0x30:
                return bytes(self.slot[k:k + P]) if self.wren else b"\xff" * P
            assert self.wren
            p = k // P + FIRST
            self.programs.append(p)
            if self.tear_at is not None and len(self.programs) == self.tear_at:
                self.slot[k:k + P // 2] = w[4:4 + P // 2]
                raise OSError("power lost")
            self.slot[k:k + P] = w[4:]
            self.wren = False
        return b""


class Power:
    def check(self):
        pass


def run(bus, cmd, state):
    m.STATE = state
    return m.run(cmd, m.Bridge(bus, Power()))


def kinds(bus):
    return {m.kind(p, bytes(bus.slot[(p - FIRST) * P:(p - FIRST + 1) * P])) for p in m.PAGES}


m.log = lambda msg: None
with tempfile.TemporaryDirectory() as d:
    bus = Bus(stock)
    assert run(bus, "status", d) == "stock" and not bus.programs
    assert run(bus, "e2", d) == "e2" and kinds(bus) == {"e2"}
    assert bus.programs[:3] == list(m.CRC_PAGES), bus.programs
    assert sorted(os.listdir(d)) == sorted(f"{p}.stock" for p in m.PAGES)
    bus.programs.clear()
    assert run(bus, "e2", d) == "e2" and not bus.programs
    assert run(bus, "stock", d) == "stock" and bytes(bus.slot) == bytes(stock)
    assert bus.programs[-3:] == list(m.CRC_PAGES), bus.programs

    # A power loss mid-page: the torn page comes back from the kept stock copy.
    bus.programs.clear()
    bus.tear_at = 5
    try:
        run(bus, "e2", d)
        raise AssertionError("no tear")
    except OSError:
        pass
    bus.tear_at = None
    slot = m.Slot(m.Bridge(bus, Power()), d)
    assert slot.summary() == "torn"
    assert run(bus, "e2", d) == "e2" and kinds(bus) == {"e2"}
    assert run(bus, "stock", d) == "stock" and bytes(bus.slot) == bytes(stock)

# A torn page with no kept copy, a foreign slot and a non-v37 design are refused, unwritten.
with tempfile.TemporaryDirectory() as d:
    bus = Bus(stock)
    p = next(iter(m.PAGES))
    k = (p - FIRST) * P
    bus.slot[k] ^= 0xFF
    try:
        run(bus, "e2", d)
        raise AssertionError("torn page without a copy was written")
    except m.Stop:
        assert not bus.programs
with tempfile.TemporaryDirectory() as d:
    other = bytearray(stock)
    other[5] ^= 1
    bus = Bus(other)
    try:
        run(bus, "e2", d)
        raise AssertionError("foreign slot was written")
    except m.Stop:
        assert not bus.programs and not os.listdir(d)
with tempfile.TemporaryDirectory() as d:
    bus = Bus(stock, fw=0x36)
    try:
        run(bus, "e2", d)
        raise AssertionError("v36 design was written")
    except m.Stop:
        assert not bus.programs
# Golden fallback (fw unknown, fallback and CRC-error bits set): only stock goes back.
GOLDEN = (int.from_bytes(m.IDLE, "little") | 1 << 17 | 1 << 1).to_bytes(4, "little")
with tempfile.TemporaryDirectory() as d:
    bus = Bus(stock)
    assert run(bus, "e2", d) == "e2"
    bus.tear_at, bus.programs = 1, []
    try:
        run(bus, "stock", d)
    except OSError:
        pass
    bus.tear_at, bus.fw, bus.status = None, 0x30, GOLDEN
    assert m.Slot(m.Bridge(bus, Power()), d).summary() == "torn"
    try:
        run(bus, "status", d)
        raise AssertionError("status under golden")
    except m.Stop:
        pass
    assert run(bus, "ensure", d) == "stock" and bytes(bus.slot) == bytes(stock)
    bus.programs.clear()
    try:
        run(bus, "e2", d)
        raise AssertionError("golden with a stock slot was written")
    except m.Stop:
        assert not bus.programs
    bus.status = (int.from_bytes(GOLDEN, "little") | 1 << 20).to_bytes(4, "little")
    try:
        run(bus, "stock", d)
        raise AssertionError("a locked golden was accepted")
    except m.Stop:
        assert not bus.programs
with tempfile.TemporaryDirectory() as d:
    bus = Bus(stock, fw=0x30, status=GOLDEN)
    bus.slot[(next(iter(m.PAGES)) - FIRST) * P] ^= 0xFF
    try:
        run(bus, "stock", d)
        raise AssertionError("golden with a torn page and no copy was written")
    except m.Stop:
        assert not bus.programs
# A power cut while the stock pages are kept. A new name survives it only once its
# directory is synced; the CPLD is never written before every copy would survive.
class Disk:
    def __init__(self, cut_at=None):
        self.pending, self.renames, self.cut_at = set(), 0, cut_at

    def __getattr__(self, name):
        return getattr(os, name)

    def makedirs(self, path, mode=0o777, exist_ok=False):
        if not os.path.isdir(path):
            self.pending.add(path)
        os.makedirs(path, mode, exist_ok)

    def replace(self, src, dst):
        if self.renames == self.cut_at:
            raise OSError("power lost")
        os.replace(src, dst)
        self.renames += 1
        self.pending.add(dst)

    def fsync(self, fd):
        os.fsync(fd)
        if stat.S_ISDIR(os.fstat(fd).st_mode):
            d = os.readlink(f"/proc/self/fd/{fd}")
            self.pending = {f for f in self.pending if os.path.dirname(f) != d}

    def cut(self):
        for f in sorted(self.pending, key=len, reverse=True):
            shutil.rmtree(f) if os.path.isdir(f) else os.unlink(f)
        self.pending.clear()


class CheckedBus(Bus):
    def __init__(self, slot, state):
        super().__init__(slot)
        self.state = state

    def xfer(self, w, rlen):
        if w[0] == 0x20:
            assert not m.os.pending, f"CPLD written before {sorted(m.os.pending)} were synced"
            for p, (s, _, _) in m.PAGES.items():
                with open(os.path.join(self.state, f"{p}.stock"), "rb") as f:
                    assert sha(f.read()) == s, p
        return super().xfer(w, rlen)


for cut_at in [*range(len(m.PAGES)), None]:
    with tempfile.TemporaryDirectory() as d:
        state = os.path.join(d, "state")
        bus = CheckedBus(stock, state)
        m.os = Disk(cut_at)
        try:
            assert run(bus, "e2", state) == "e2" and cut_at is None
        except OSError:
            assert cut_at is not None and not bus.programs
        m.os.cut()
        m.os.cut_at = None
        assert run(bus, "e2", state) == "e2" and kinds(bus) == {"e2"}
        m.os = os

# A kept copy that no longer reads back: rewritten from a clean slot, refused for a torn page.
with tempfile.TemporaryDirectory() as d:
    bus = Bus(stock)
    assert run(bus, "e2", d) == "e2"
    p = next(iter(m.PAGES))
    with open(os.path.join(d, f"{p}.stock"), "r+b") as f:
        f.write(b"\0")
    assert run(bus, "stock", d) == "stock"
    assert m.Slot.kept(m.Slot(m.Bridge(bus, Power()), d), p)
    with open(os.path.join(d, f"{p}.stock"), "r+b") as f:
        f.write(b"\0")
    bus.slot[(p - FIRST) * P] ^= 0xFF
    bus.programs.clear()
    try:
        run(bus, "e2", d)
        raise AssertionError("torn page with a bad copy was written")
    except m.Stop:
        assert not bus.programs

# Only pinned page data reaches PROGRAM.
try:
    m.Bridge(Bus(stock), Power()).program(573 if 573 in m.PAGES else next(iter(m.PAGES)), b"\0" * P)
    raise AssertionError("unpinned data was programmed")
except AssertionError as e:
    assert "unpinned" not in str(e)
print("mp01-cpld-slot: all passed")
