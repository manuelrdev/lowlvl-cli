# SPDX-License-Identifier: Apache-2.0
import shutil,subprocess,sys
TARGETS={"F0":"stm32f0x","F1":"stm32f1x","F3":"stm32f3x","F4":"stm32f4x","F7":"stm32f7x","G0":"stm32g0x","G4":"stm32g4x","H7":"stm32h7x","L0":"stm32l0","L4":"stm32l4x","WB":"stm32wbx","WL":"stm32wlx"}
op,args=sys.argv[1],sys.argv[2:]
def run(cmd):
    if not shutil.which(cmd[0]):
        raise SystemExit(f"{cmd[0]} not found. Install stlink tools or OpenOCD.")
    subprocess.run(cmd,check=True)
if op=="probe":
    run(["st-info","--probe"])
elif op=="tools":
    for t in ("st-info","st-flash","openocd","STM32_Programmer_CLI","probe-rs"):
        print(f"{t:22} {shutil.which(t) or 'missing'}")
elif op=="targets":
    for k,v in TARGETS.items():
        print(f"STM32{k:3} openocd -f interface/stlink.cfg -f target/{v}.cfg")
elif op=="openocd":
    family=(args[0] if args else "F1").upper().removeprefix("STM32")
    if family not in TARGETS:
        raise SystemExit("family: "+" ".join(TARGETS))
    run(["openocd","-f","interface/stlink.cfg","-f",f"target/{TARGETS[family]}.cfg","-c","init","-c","targets","-c","shutdown"])
elif op=="reset":
    run(["st-flash","reset"])
else:
    raise SystemExit("Unknown operation")
