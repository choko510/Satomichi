#!/bin/sh
# 仮想メモリの空きが足りるまで待つ。使い方: tools/mem.sh 必要なGB [待つ秒数]
powershell -NoProfile -c "\$n=$1; \$end=(Get-Date).AddSeconds(${2:-45}); do { \$f=(Get-CimInstance Win32_OperatingSystem).FreeVirtualMemory/1MB; if (\$f -ge \$n) { exit 0 }; Start-Sleep 3 } while ((Get-Date) -lt \$end); Write-Output ('メモリの空き {0:n1}GB。{1}GB 必要' -f \$f,\$n); exit 1"
