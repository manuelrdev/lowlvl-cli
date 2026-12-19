# SPDX-License-Identifier: Apache-2.0
import subprocess,sys
cores=['STMicroelectronics:stm32', 'arduino:mbed_rp2040', 'arduino:mbed_nano', 'esp32:esp32']
libs=[]
op=sys.argv[1]
if op=="list":
    subprocess.run(["arduino-cli","core","list"],check=True)
elif op=="compilers":
    for compiler in ("arm-none-eabi-gcc","riscv-none-elf-gcc"):
        try:
            subprocess.run([compiler,"--version"],check=True)
        except FileNotFoundError:
            print(compiler,"missing")
elif op=="libraries" and libs:
    subprocess.run(["arduino-cli","lib","install",*libs],check=True)
elif op in cores:
    subprocess.run(["arduino-cli","core","install",op],check=True)
else:
    raise ValueError("Unknown operation")
