# SPDX-License-Identifier: Apache-2.0
import os, sys, subprocess, re
op,*args=sys.argv[1:]
speed=str(int(os.getenv("LOWLVL_CLOCK_KHZ","1000")))
protocol=os.getenv("LOWLVL_INTERFACE","SWD")
if protocol not in ("SWD","JTAG") or not 1<=int(speed)<=50000:
    raise ValueError("Check probe settings")
if op=="list":
    cmd=["probe-rs","list"]
elif op=="jlink":
    cmd=["JLinkExe","-ShowEmuList"]
elif op=="openocd":
    if not re.fullmatch(r"[A-Za-z0-9_-]+",args[0]):
        raise ValueError("Use an OpenOCD target name")
    cmd=["openocd","-f","interface/cmsis-dap.cfg","-c","transport select "+protocol.lower(),"-f","target/"+args[0]+".cfg","-c","adapter speed "+speed,"-c","init; targets; shutdown"]
elif op=="swo":
    # ITM stimulus packets from a probe's saved SWO stream.
    with open(args[0],"rb") as f:
        for i in range(65536):
            b=f.read(1)
            if not b:
                break
            if b[0]&7 in (1,2,3):
                print(f"ITM {b[0]>>3}: "+f.read(1<<((b[0]&3)-1)).hex())
    sys.exit()
else:
    if not re.fullmatch(r"[A-Za-z0-9_.-]+",args[0]):
        raise ValueError("Use a chip name")
    cmd=["probe-rs","attach","--chip",args[0],"--protocol",protocol,"--speed",speed,os.path.abspath(args[1])]
try:
    subprocess.run(cmd,timeout=30,check=True)
except subprocess.TimeoutExpired:
    if op != "rtt":
        raise
    print("End of 30 s RTT capture")
