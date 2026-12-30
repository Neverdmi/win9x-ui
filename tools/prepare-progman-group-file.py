#!/usr/bin/env python3
"""Create a new PMCC group with explicit item IDs and no legacy executable commands."""
import argparse
import struct
from pathlib import Path

ap=argparse.ArgumentParser(description=__doc__)
ap.add_argument("output", type=Path)
ap.add_argument("title")
ap.add_argument("--item", nargs=3, metavar=("ID","LABEL","ICO_PATH"), action="append", default=[])
ap.add_argument("--replace", action="store_true", help="explicitly replace an existing generated file")
args=ap.parse_args()
path=args.output.resolve()
repo=Path(__file__).resolve().parents[1]
if path==repo or repo in path.parents:
    ap.error("write new local GRP files outside the Git repository")
if path.suffix.lower()!=".grp":
    ap.error("output must be a .grp file")
items={}
for raw_id,label,icon in args.item:
    try:
        ident=int(raw_id)
    except ValueError:
        ap.error("invalid item ID")
    if ident in items or not 0<=ident<512 or not label:
        ap.error("item IDs must be unique, 0..511, and labels nonempty")
    items[ident]=(label,icon)
slots=max(items,default=-1)+1
b=bytearray(34+2*slots+24*len(items))
b[:4]=b"PMCC"
def word(off,n):
    struct.pack_into("<H",b,off,n)
def string(s):
    try:
        data=s.encode("latin-1")
    except UnicodeEncodeError:
        ap.error("group text must be representable in the current Latin-1 host encoding")
    if len(data)>255 or b"\0" in data:
        ap.error("group strings must be <=255 bytes without NUL")
    pos=len(b)
    if pos+len(data)+1>65534:
        ap.error("group segment exceeds 16-bit size")
    b.extend(data+b"\0")
    return pos
word(24,32);word(26,32);word(28,0x0104);word(32,slots)
word(22,string(args.title))
for j,(ident,(label,icon)) in enumerate(sorted(items.items())):
    off=34+2*slots+j*24
    word(34+2*ident,off)
    word(off,0xffff) # automatic native icon placement
    word(off+18,string(label))
    word(off+20,string("")) # no legacy executable, explicit launch map separately
    word(off+22,string(icon))
if len(b)%2:
    b.append(0)
word(6,len(b))
word(4,(-sum(struct.unpack_from("<H",b,k)[0] for k in range(0,len(b),2)))&0xffff)
assert sum(struct.unpack_from("<H",b,k)[0] for k in range(0,len(b),2))&0xffff==0
path.parent.mkdir(parents=True, exist_ok=True)
with path.open("wb" if args.replace else "xb") as f:
    f.write(b)
print(f"PMCC_GROUP_WRITTEN slots={slots} items={len(items)} bytes={len(b)} checksum=0")
