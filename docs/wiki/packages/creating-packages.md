---
title: Create a local package
nav: Create a local package
description: Review the code before running it. A checksum verifies file contents. Packages run with your permissions.
---
```text
$LOWLVL_HOME/packages/hello-board/
  package.toml     UTF-8, ≤ 32 KiB
  tool.py          Python 3, ≤ 1 MiB
```

```sh
export LOWLVL_HOME="$HOME/Developer/lowlvl-cli"
mkdir -p "$LOWLVL_HOME/packages/hello-board"
cd "$LOWLVL_HOME/packages/hello-board"
cat >tool.py <<'END'
import sys
if sys.argv[1:] == ["hello"]:
    print("Hello, firmware!")
END
python3 -I tool.py hello
wc -c <tool.py
shasum -a 256 tool.py
```

## package.toml

```toml
id = "hello-board"            # folder name, 2–64 lowercase letters, digits or hyphens
name = "Hello Board"          # display label
category = "Inspect"          # filter group
version = "1.0.0"             # major.minor.patch
description = "Print a local greeting."
platforms = ["macos", "linux", "windows"]   # include the current OS
architectures = "Host"        # target family
dependencies = ["Python 3"]   # installed separately
entrypoint = "tool.py"        # fixed, launched via Python -I
commands = ["hello"]          # allowed argv[1] values
usage = "hello"               # syntax shown in the inspector
disk_bytes = 71              # exact tool.py byte count
ram_mb = 0                    # 0 means unmeasured
sha256 = "0aa53e7a344954db13b30c226a3508336267c32458947f420af0388469d4f276"
```

Select a command, type only its arguments and confirm twice. Use paths without spaces.

```text
Home → Packages → / → hello-board → Enter → Enter
hello → Enter → Enter → Hello, firmware!
Esc → Esc → edit tool.py → recompute size + SHA-256 → reopen Packages
Local packages → move the folder outside packages/ to unload
```

## Pull request

```python
# Optional Rust or C/C++ helper installed separately on PATH.
# Use a fixed executable and validated arguments. Never use shell=True.
import subprocess
subprocess.run(["board-info", "--version"], check=True, timeout=5)
```

```text
No telemetry. Request consent before network or hardware access.
Review source, licenses, supported hosts and dependencies.
Fork → packages/hello-board/ → add tests and usage → verify hashes
git switch -c hello-board
git add packages/hello-board
git commit -m "Add local hello-board example"
git push -u origin hello-board
gh pr create --repo manuelrdev/lowlvl-cli --base main
```
