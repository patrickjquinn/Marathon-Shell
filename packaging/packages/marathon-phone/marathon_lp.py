"""Android's dynamic partition metadata (liblp), read from a super partition."""
import os
import struct

GEOMETRY_AT, GEOMETRY_MAGIC, HEADER_MAGIC, SECTOR = 4096, 0x616C4467, 0x414C5030, 512


def partitions(dev, slot):
    """SLOT's logical partitions in DEV's metadata: name -> [(offset, length)]
    in bytes, each None where it is not a plain linear extent on DEV."""
    name = os.path.basename(dev)
    with open(dev, "rb") as f:
        f.seek(GEOMETRY_AT)
        geo = f.read(4096)
        if struct.unpack_from("<I", geo)[0] != GEOMETRY_MAGIC:
            raise ValueError(f"{name} holds no partition metadata")
        metadata_max = struct.unpack_from("<I", geo, 40)[0]
        f.seek(GEOMETRY_AT + 2 * 4096 + slot * metadata_max)
        head = f.read(metadata_max)
    magic, _, _, header_size = struct.unpack_from("<IHHI", head)
    if magic != HEADER_MAGIC:
        raise ValueError(f"{name} has no metadata for slot {'ab'[slot]}")
    parts, extents = (struct.unpack_from("<III", head, 80 + 12 * i) for i in range(2))
    tables = head[header_size:]
    found = {}
    for i in range(parts[1]):
        raw, _, first, count, _ = struct.unpack_from("<36sIIII", tables, parts[0] + i * parts[2])
        runs = []
        for j in range(count):
            sectors, kind, start, device = struct.unpack_from("<QIQI", tables, extents[0] + (first + j) * extents[2])
            runs.append((start * SECTOR, sectors * SECTOR) if kind == 0 and device == 0 else None)
        found[raw.rstrip(b"\0").decode()] = runs
    return found


def slot_of(name):
    """The metadata slot that describes NAME: its A/B suffix's, else the first."""
    return "ab".index(name[-1]) if name[-2:] in ("_a", "_b") else 0
