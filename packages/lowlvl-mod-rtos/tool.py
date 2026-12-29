# SPDX-License-Identifier: Apache-2.0
"""Read instrumented RTOS snapshots or issue fixed debugger operations."""
import sys, subprocess
from pathlib import Path

op,*args=sys.argv[1:]
if op=="tasks":
    print("Kind     Name            State          Free stack (words) / owner")
    with Path(args[0]).open(encoding="utf8") as f:
        for line in f:
            row=line.strip().split(",")
            if len(row)!=4 or row[0] not in ("TASK","QUEUE","MUTEX"):
                continue
            alarm="  CHECK STACK" if row[0]=="TASK" and row[3].isdigit() and int(row[3])<=16 else ""
            print(f"{row[0]:8} {row[1]:15} {row[2]:14} {row[3]}{alarm}")
elif op=="qemu":
    subprocess.run(["qemu-system-arm","-M","lm3s6965evb","-nographic","-nic","none","-kernel",str(Path(args[0]).resolve())],check=True,timeout=10)
else:
    elf=str(Path(args[0]).resolve())
    port=int(args[1]) if len(args)>1 else 3333
    if not 1<=port<=65535:
        raise ValueError("Bad port")
    cmds={"threads":["info threads","thread apply all bt 6"],"halt":["monitor halt","info registers"],"resume":["monitor resume"],"stack":["info registers sp","bt","info locals"],"step":["stepi","x/i $pc"]}
    cmd=["arm-none-eabi-gdb","-nx","-batch","-iex","set auto-load off","--se",elf,"-ex",f"target remote 127.0.0.1:{port}"]
    for action in cmds[op]:
        cmd.extend(["-ex",action])
    subprocess.run(cmd,check=True,timeout=15)
