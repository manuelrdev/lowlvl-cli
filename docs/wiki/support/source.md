---
title: Build From Source & Run Locally
description: Install stable Rust and fetch locked dependencies while online. Disconnect before building offline.
---

```text
git clone https://github.com/manuelrdev/lowlvl-cli.git
cd lowlvl-cli
cargo fetch --locked

cargo build --release --locked --offline
./target/release/lowlvl-cli --offline
```
