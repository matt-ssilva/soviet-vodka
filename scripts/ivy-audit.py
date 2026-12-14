#!/usr/bin/env python3
"""Lists the instructions in a Windows x64 executable that an Intel Ivy Bridge
CPU cannot run (AVX2, FMA, BMI1/2, LZCNT, MOVBE, AVX-512), grouped by the
function that holds them (from the PDB beside the executable).

usage: scripts/ivy-audit.py vodka.exe   (needs llvm-objdump and llvm-symbolizer; reads vodka.pdb)

Every hit should be inside a function that runs only after a CPU check
(names ending in _avx2, _avx512, ::avx2::, ...): see docs/soviet-vodka.md.
"""
import collections
import re
import subprocess
import sys

exe = sys.argv[1]

FMA = re.compile(r"^vf(n)?m(add|sub)")
BMI = {"andn", "bextr", "blsi", "blsmsk", "blsr", "tzcnt", "bzhi", "mulx", "pdep", "pext",
       "rorx", "sarx", "shlx", "shrx", "lzcnt", "movbe"}
# AVX (Sandy/Ivy Bridge) instructions that start with "vp" and take ymm.
AVX1_VP_YMM = {"vptest", "vpermilps", "vpermilpd", "vperm2f128"}
AVX2_OTHER = {"vinserti128", "vextracti128", "vperm2i128", "vpermq", "vpermd", "vpermps",
              "vpermpd", "vgatherdps", "vgatherqps", "vgatherdpd", "vgatherqpd", "vpblendd",
              "vpbroadcastb", "vpbroadcastw", "vpbroadcastd", "vpbroadcastq", "vbroadcasti128",
              "vpmaskmovd", "vpmaskmovq", "vpsllvd", "vpsllvq", "vpsrlvd", "vpsrlvq", "vpsravd"}


EVEX_ONLY = re.compile(r"^(vpternlog|vpermt2|vpermi2|vpcompress|vpexpand|vprol|vpror|vpopcnt|vpconflict|vplzcnt|"
                       r"vrndscale|vgetexp|vgetmant|vscalef|vfixupimm|vrange|vreduce|vpmullq|vmovdqu(8|16|32|64)|"
                       r"vmovdqa(32|64)|vp(and|andn|or|xor)[dq]$|vpabsq|vp(max|min)[su]q|vpsraq|vpsravq|vblendm|vpblendm|"
                       r"v(extract|insert)[if](32x4|64x2|32x8|64x4)|vshuf[if](32x4|64x2)|valign[dq]|vpermw|vpermb|"
                       r"vpmultishift|vrcp14|vrsqrt14|vcompress|vexpand|vps[lr]lvw|vpsravw|vdbpsadbw|vcvt\w*qq|"
                       r"vcvt\w*2u|vpmov(db|dw|qb|qw|qd|wb|sdb|sdw|sqb|sqw|sqd|swb|usdb|usdw|usqb|usqw|usqd|uswb|m2|b2m|w2m|d2m|q2m))")
NEWER = {"adcx": "ADX", "adox": "ADX", "rdseed": "RDSEED", "clflushopt": "CLFLUSHOPT", "clwb": "CLWB",
         "xsavec": "XSAVEC", "xsaves": "XSAVES", "xrstors": "XSAVES", "rdpid": "RDPID", "movdiri": "MOVDIRI",
         "sha1rnds4": "SHA", "sha1nexte": "SHA", "sha1msg1": "SHA", "sha1msg2": "SHA", "sha256rnds2": "SHA",
         "sha256msg1": "SHA", "sha256msg2": "SHA", "prefetchw": "PREFETCHW (NOP on Ivy Bridge)"}


def needs(mnemonic, operands):
    if mnemonic in BMI:
        return mnemonic.upper()
    if mnemonic in NEWER:
        return NEWER[mnemonic]
    if EVEX_ONLY.match(mnemonic):
        return "AVX-512"
    if mnemonic.startswith("vpdp"):
        return "VNNI"
    if mnemonic.startswith("vgf2p8") or mnemonic.startswith("gf2p8"):
        return "GFNI"
    if mnemonic.startswith("vaes") and "%ymm" in operands:
        return "VAES"
    if FMA.match(mnemonic):
        return "FMA"
    if "%zmm" in operands or re.search(r"%k[0-7]\b", operands) or re.search(r"%[xy]mm(1[6-9]|2\d|3[01])\b", operands):
        return "AVX-512"
    if mnemonic in AVX2_OTHER:
        return "AVX2"
    if mnemonic in ("vbroadcastss", "vbroadcastsd") and re.match(r"%xmm", operands.strip()):
        return "AVX2"  # the register-source forms
    if mnemonic.startswith("vp") and "%ymm" in operands and mnemonic not in AVX1_VP_YMM:
        return "AVX2"
    if mnemonic in ("vmovntdqa", "vmpsadbw") and "%ymm" in operands:
        return "AVX2"
    return None


proc = subprocess.Popen(["llvm-objdump", "-d", "--no-show-raw-insn", exe],
                        stdout=subprocess.PIPE, text=True, bufsize=1 << 20)
line_re = re.compile(r"^\s*([0-9a-f]+):\s+(\S+)\s*(.*)$")
hits = []
for line in proc.stdout:
    m = line_re.match(line)
    if not m:
        continue
    addr, mnem, ops = m.groups()
    what = needs(mnem, ops)
    if what:
        hits.append((int(addr, 16), what, mnem))
proc.wait()

if not hits:
    print("no instructions beyond Ivy Bridge")
    sys.exit(0)

# Name the function of every hit (one symbolizer run for all of them).
sym = subprocess.run(["llvm-symbolizer", "--obj", exe, "--no-inlines", "--functions=linkage", "--demangle"],
                     input="".join(f"0x{a:x}\n" for a, _, _ in hits), capture_output=True, text=True)
names = [block.split("\n")[0] for block in sym.stdout.strip().split("\n\n")]
if len(names) != len(hits):
    print(f"symbolizer gave {len(names)} names for {len(hits)} addresses", file=sys.stderr)
    names = (names + ["??"] * len(hits))[: len(hits)]

per_fn = collections.OrderedDict()
for (addr, what, mnem), name in zip(hits, names):
    entry = per_fn.setdefault(name, [collections.Counter(), addr])
    entry[0][what] += 1

kinds = collections.Counter(w for _, w, _ in hits)
print(f"{len(hits)} instructions beyond Ivy Bridge in {len(per_fn)} functions: {dict(kinds)}")
for name, (count, first) in sorted(per_fn.items(), key=lambda kv: kv[0]):
    print(f"0x{first:x} {dict(count)} {name}")
