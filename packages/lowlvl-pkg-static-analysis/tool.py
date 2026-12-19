# SPDX-License-Identifier: Apache-2.0
from pathlib import Path
import subprocess,sys
op,path=sys.argv[1:]
file=str(Path(path).resolve())
if op=="stack":
    with open(file,encoding="utf8") as f:
        rows=[r.split("\t") for r in f if r.count("\t")>=2]
    for row in sorted(rows,key=lambda row:int(row[1]),reverse=True)[:60]:
        print(row[1]+" bytes  "+row[0])
else:
    cmd={"tidy":["clang-tidy",file,"--","-std=c++20"],"check":["cppcheck","--enable=warning,performance,portability",file],"symbols":["llvm-nm","--size-sort","--print-size","--demangle",file]}[op]
    subprocess.run(cmd,timeout=60,check=True)
