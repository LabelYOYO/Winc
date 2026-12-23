"""Minimal PE inspector (no third-party deps): header fields + import table."""
import struct
import sys


def rva_to_off(rva, sections):
    for va, vsz, raw, rsz in sections:
        if va <= rva < va + max(vsz, rsz):
            return rva - va + raw
    return None


def read_cstr(data, off):
    end = data.index(b"\0", off)
    return data[off:end].decode("ascii", "replace")


def inspect(path):
    data = open(path, "rb").read()
    if data[:2] != b"MZ":
        print("not a PE:", path)
        return
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    assert data[pe:pe + 4] == b"PE\0\0"
    machine, nsec, _, _, _, optsz, chars = struct.unpack_from("<HHIIIHH", data, pe + 4)
    opt = pe + 24
    magic = struct.unpack_from("<H", data, opt)[0]
    print(f"file        : {path} ({len(data)} bytes)")
    print(f"machine     : 0x{machine:04x} ({'x86' if machine == 0x14c else 'x64/arm64'})")
    print(f"characteristics: 0x{chars:04x} (dll={bool(chars & 0x2000)}, large_address_aware={bool(chars & 0x20)}, dynamicbase={bool(chars & 0x40)}, nx={bool(chars & 0x100)})")
    if magic == 0x10B:
        ep = opt + 16
        subsys, dllchars = struct.unpack_from("<HH", data, opt + 68)
        osmaj, osmin, imgmaj, imgmin, submaj, submin = struct.unpack_from("<HHHHHH", data, opt + 40)
        print(f"os version  : {osmaj}.{osmin}   image version: {imgmaj}.{imgmin}")
        print(f"subsystem   : {subsys} ({ {1:'native',2:'windows-gui',3:'windows-cui'}.get(subsys, subsys) })  version {submaj}.{submin}")
        nrva = struct.unpack_from("<I", data, opt + 92)[0]
        dd = opt + 96
    else:
        subsys, dllchars = struct.unpack_from("<HH", data, opt + 68)
        osmaj, osmin, imgmaj, imgmin, submaj, submin = struct.unpack_from("<HHHHHH", data, opt + 40)
        print(f"os version  : {osmaj}.{osmin}   image version: {imgmaj}.{imgmin}")
        print(f"subsystem   : {subsys} version {submaj}.{submin}")
        nrva = struct.unpack_from("<I", data, opt + 108)[0]
        dd = opt + 112
    secs = []
    for i in range(nsec):
        s = opt + optsz + i * 40
        name = data[s:s + 8].rstrip(b"\0").decode("ascii", "replace")
        vsz, va, rsz, raw = struct.unpack_from("<IIII", data, s + 8)
        secs.append((va, vsz, raw, rsz))
    imp_rva, imp_sz = struct.unpack_from("<II", data, dd + 8)
    print("\nimports:")
    off = rva_to_off(imp_rva, secs)
    total = 0
    while off is not None:
        ilt, ts, fwd, name_rva, iat = struct.unpack_from("<IIIII", data, off)
        if name_rva == 0:
            break
        dll = read_cstr(data, rva_to_off(name_rva, secs))
        thunk_rva = ilt or iat
        toff = rva_to_off(thunk_rva, secs)
        funcs = []
        while True:
            val = struct.unpack_from("<I", data, toff)[0]
            if val == 0:
                break
            if val & 0x80000000:
                funcs.append(f"ord#{val & 0xffff}")
            else:
                funcs.append(read_cstr(data, rva_to_off(val, secs) + 2))
            toff += 4
        total += len(funcs)
        print(f"  {dll} ({len(funcs)})")
        for f in funcs:
            print(f"      {f}")
        off += 20
    print(f"\ntotal imported functions: {total}")


if __name__ == "__main__":
    inspect(sys.argv[1])
