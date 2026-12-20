#!/usr/bin/env bash
set -euo pipefail
cd /mnt/c/Users/Admin/Documents/GitHub/Sono-Renderer
mkdir -p target/stack-abi-platform-parity-20261213/linux-package
 tar -xzf target/linux-stack-abi-20261213/sono-renderer-0.1.0-linux-x86_64.tar.gz -C target/stack-abi-platform-parity-20261213/linux-package
 target/stack-abi-platform-parity-20261213/linux-package/sono-renderer-0.1.0-linux-x86_64/renderer render-video \
  'TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip' \
  'target/arrow-investigation/next-sekai-arrow-resources.scp' \
  'TestingSuite/Next Sekai Engine/levels/larp 64x/larp 64x.json.gz' \
  'TestingSuite/Next Sekai Engine/levels/larp 64x/larp 64x.mp3' \
  'target/stack-abi-platform-parity-20261213/next-sekai-arrow-40-linux.mp4' \
  --mv 'TestingSuite/Next Sekai Engine/levels/larp 64x/larp 64x.mp4' \
  --mv-background 40 --skin-name coconut-next-sekai-1 \
  --start-time 5 --duration 1 --fps 12 --width 320 --height 180 \
  --backend cpu --no-ui --no-watermark --no-notifications --single-threaded \
  > target/stack-abi-platform-parity-20261213/linux-render.log 2>&1