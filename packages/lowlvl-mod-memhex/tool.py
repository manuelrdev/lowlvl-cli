# SPDX-License-Identifier: Apache-2.0
"""Offline inspection. Never write a device register."""
import sys
import operator
import xml.etree.ElementTree as ET
from pathlib import Path
import os, subprocess

def word(v):
    return int(v, 0) & 0xffffffff

def show(n):
    print(f"0x{n:08X}   {n:032b}   {n}")

def main(op, *args):
    if op in ("dump", "hexlify"):
        with Path(args[0]).open("rb") as stream:
            offset = word(args[1]) if len(args)>1 else 0
            stream.seek(offset)
            data = stream.read(512)
        if op == "hexlify":
            print(data.hex(" "))
            return
        for i in range(0,len(data),16):
            row=data[i:i+16]
            print(f"{offset+i:08X}   {row.hex(' '):48}  "+''.join(chr(b) if 32<=b<127 else '.' for b in row))
    elif op=="live":
        address=word(args[0])
        port=int(args[1]) if len(args)>1 else 3333
        if not 1<=port<=65535:
            raise ValueError("Bad port")
        subprocess.run(["arm-none-eabi-gdb","-nx","-batch","-iex","set auto-load off","-ex",f"target remote 127.0.0.1:{port}","-ex",f"python data=bytes(gdb.selected_inferior().read_memory({address},64)); [print(hex({address}+i),data[i:i+16].hex(' '),''.join(chr(b) if 32<=b<127 else '.' for b in data[i:i+16])) for i in range(0,64,16)]"],check=True,timeout=12)
    elif op == "svd":
        path=Path(os.getenv("LOWLVL_SVD","")) / args[0]
        if path.stat().st_size>32*1024*1024:
            raise ValueError("SVD exceeds 32 MiB")
        root=ET.parse(path).getroot()
        for e in root.iter():
            e.tag=e.tag.split("}")[-1]
        for per in root.findall("./peripherals/peripheral"):
            for reg in per.findall(".//register"):
                key=per.findtext("name")+"."+reg.findtext("name")
                if len(args)>1 and args[1].lower() not in key.lower():
                    continue
                print(key,per.findtext("baseAddress"),"+",reg.findtext("addressOffset"))
                for field in reg.findall("./fields/field"):
                    bits=field.findtext("bitRange")
                    lo=int(bits.strip("[]").split(":")[-1]) if bits else int(field.findtext("bitOffset",field.findtext("lsb","0")))
                    hi=int(bits.strip("[]").split(":")[0]) if bits else int(field.findtext("msb",str(lo+int(field.findtext("bitWidth","1"))-1)))
                    if not 0<=lo<=hi<64:
                        continue
                    value=(word(args[2])>>lo)&((1<<(hi-lo+1))-1) if len(args)>2 else ""
                    print(f"  [{hi}:{lo}] {field.findtext('name')} {value}")
    elif op=="fault":
        cfsr=word(args[0])
        for bit,name in {0:"Instruction access",1:"Data access",3:"Unstack",4:"Stack",7:"MMFAR valid",8:"Instruction bus",9:"Precise bus",10:"Imprecise bus",15:"BFAR valid",16:"Undefined instruction",17:"Invalid state",18:"Invalid PC",19:"No coprocessor",24:"Unaligned",25:"Division by zero"}.items():
            if cfsr>>bit&1:
                print("CFSR",bit,name)
        if len(args)>1 and word(args[1]) & (1<<30):
            print("HFSR FORCED")
    elif op=="esp":
        pcs=[hex(word(x.split(":")[0])) for x in args[1:]]
        if not pcs:
            raise ValueError("Pass an ELF and PC addresses")
        subprocess.run(["xtensa-esp32-elf-addr2line","-pfiaC","-e",str(Path(args[0]).resolve()),*pcs],check=True)
    else:
        x=word(args[0])
        if op=="flip":
            bit=int(args[1])
            if not 0<=bit<32:
                raise ValueError("Choose bit 0..31")
            x^=1<<bit
        elif op=="calc":
            x={"and":operator.and_,"or":operator.or_,"xor":operator.xor}[args[1]](x,word(args[2]))
        show(x)

if __name__=="__main__":
    main(*sys.argv[1:])
