# SPDX-License-Identifier: Apache-2.0
"""Decode UART, I2C and SPI from logic-analyzer CSV exports (time,ch0,ch1,...)."""
import csv,sys
def load(path):
    rows=[]
    with open(path,newline="") as f:
        for r in csv.reader(f):
            try: rows.append((float(r[0]),[int(float(v)>0.5) for v in r[1:]]))
            except (ValueError,IndexError): continue
    if len(rows)<2: raise SystemExit("Expected CSV rows: time_seconds,ch0,ch1,...")
    return rows
def level(rows,t,ch):
    lo,hi=0,len(rows)-1
    while lo<hi:
        mid=(lo+hi+1)//2
        if rows[mid][0]<=t: lo=mid
        else: hi=mid-1
    return rows[lo][1][ch]
def show(out): print(" ".join(f"{b:02X}" for b in out),"|","".join(chr(b) if 32<=b<127 else "." for b in out))
op,args=sys.argv[1],sys.argv[2:]
if op=="uart":
    rows,baud=load(args[0]),float(args[1]) if len(args)>1 else 115200.
    ch,bit,out,i=int(args[2]) if len(args)>2 else 0,1/baud,[],1
    while i<len(rows):
        if rows[i-1][1][ch]==1 and rows[i][1][ch]==0:
            t=rows[i][0]
            out.append(sum(level(rows,t+bit*(1.5+n),ch)<<n for n in range(8)))
            stop=t+bit*9.5
            while i<len(rows) and rows[i][0]<stop: i+=1
            continue
        i+=1
    show(out)
elif op=="i2c":
    rows=load(args[0]); scl,sda=(int(args[1]),int(args[2])) if len(args)>2 else (0,1)
    bits,frames=[],[]
    for (t0,a),(t1,b) in zip(rows,rows[1:]):
        if a[scl] and b[scl] and a[sda] and not b[sda]: bits=[]; frames.append("S")
        elif a[scl] and b[scl] and not a[sda] and b[sda]: frames.append("P"); bits=[]
        elif not a[scl] and b[scl]:
            bits.append(b[sda])
            if len(bits)==9:
                v=int("".join(map(str,bits[:8])),2)
                first=frames[-1]=="S" if frames else False
                frames.append((f"addr 0x{v>>1:02X} {'R' if v&1 else 'W'}" if first else f"0x{v:02X}")+(" NAK" if bits[8] else " ACK"))
                bits=[]
    print(" · ".join(frames))
elif op=="spi":
    rows=load(args[0]); clk,mosi,miso,cs=(list(map(int,args[1:5])) if len(args)>4 else [0,1,2,3])
    tx,rx,acc=[],[],[]
    for a,b in zip(rows,rows[1:]):
        if b[1][cs]: acc=[]; continue
        if not a[1][clk] and b[1][clk]:
            acc.append((b[1][mosi],b[1][miso]))
            if len(acc)==8:
                tx.append(int("".join(str(m) for m,_ in acc),2)); rx.append(int("".join(str(s) for _,s in acc),2)); acc=[]
    print("MOSI",end=" "); show(tx); print("MISO",end=" "); show(rx)
else:
    raise SystemExit("Unknown operation")
