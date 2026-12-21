# SPDX-License-Identifier: Apache-2.0
import shutil,struct,subprocess,sys
FAMILIES={0xE48BFF56:"RP2040",0xE48BFF57:"absolute",0xE48BFF58:"data",0xE48BFF59:"RP2350 ARM-S",0xE48BFF5A:"RP2350 RISC-V",0xE48BFF5B:"RP2350 ARM-NS",0x1C5F21B0:"ESP32",0xADA52840:"nRF52840",0x68ED2B88:"SAMD21",0x55114460:"SAMD51"}
op,args=sys.argv[1],sys.argv[2:]
def picotool(*a):
    if not shutil.which("picotool"):
        raise SystemExit("picotool not found (https://github.com/raspberrypi/picotool)")
    subprocess.run(["picotool",*a],check=True)
if op=="info":
    picotool("info","-a")
elif op=="reboot":
    picotool("reboot")
elif op=="bootsel":
    picotool("reboot","-u","-f")
elif op=="families":
    for k,v in FAMILIES.items():
        print(f"0x{k:08X} {v}")
elif op=="uf2-check":
    if len(args)!=1:
        raise SystemExit("usage: uf2-check FILE.uf2")
    data=open(args[0],"rb").read()
    if not data or len(data)%512:
        raise SystemExit("Not a UF2 file: size is not a multiple of 512 bytes")
    blocks,lo,hi,fams=len(data)//512,None,0,set()
    for i in range(blocks):
        b=data[i*512:(i+1)*512]
        m0,m1,flags,addr,size,no,total,fam=struct.unpack("<8I",b[:32])
        if m0!=0x0A324655 or m1!=0x9E5D5157 or struct.unpack("<I",b[508:])[0]!=0x0AB16F30:
            raise SystemExit(f"Block {i}: bad UF2 magic")
        if no!=i or total!=blocks:
            raise SystemExit(f"Block {i}: numbered {no}/{total}, expected {i}/{blocks}")
        lo=addr if lo is None else min(lo,addr); hi=max(hi,addr+size)
        if flags&0x2000: fams.add(FAMILIES.get(fam,f"0x{fam:08X}"))
    print(f"OK {blocks} blocks · 0x{lo:08X}-0x{hi:08X} · {hi-lo} bytes · family {', '.join(sorted(fams)) or 'none'}")
else:
    raise SystemExit("Unknown operation")
