# SPDX-License-Identifier: Apache-2.0
import shutil,subprocess,sys
CHIPS={"esp32":"Xtensa LX6 dual-core · Wi-Fi + BT Classic/BLE","esp32s2":"Xtensa LX7 · Wi-Fi · native USB","esp32s3":"Xtensa LX7 dual-core · Wi-Fi + BLE 5 · native USB · AI vector ops","esp32c3":"RISC-V · Wi-Fi + BLE 5 · USB-Serial/JTAG","esp32c6":"RISC-V · Wi-Fi 6 + BLE 5 + 802.15.4 (Thread/Zigbee)","esp32h2":"RISC-V · BLE 5 + 802.15.4 (no Wi-Fi)","esp32p4":"RISC-V dual-core · high-performance HMI (no radio)","esp8266":"Tensilica L106 · Wi-Fi"}
def esptool():
    exe=shutil.which("esptool") or shutil.which("esptool.py")
    return [exe] if exe else [sys.executable,"-m","esptool"]
op,args=sys.argv[1],sys.argv[2:]
if op=="chips":
    for k,v in CHIPS.items():
        print(f"{k:9} {v}")
elif op=="tools":
    for t in ("esptool","esptool.py","arduino-cli","xtensa-esp32-elf-gcc","riscv32-esp-elf-gcc"):
        print(f"{t:22} {shutil.which(t) or 'missing'}")
elif op in ("chip-id","flash-id","read-mac"):
    if len(args)!=1:
        raise SystemExit(f"usage: {op} PORT")
    subprocess.run(esptool()+["--port",args[0],op.replace("-","_")],check=True)
elif op=="boards":
    subprocess.run(["arduino-cli","board","listall","esp32:esp32"],check=True)
else:
    raise SystemExit("Unknown operation")
